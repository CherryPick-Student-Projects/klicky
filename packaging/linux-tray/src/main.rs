#![cfg(target_os = "linux")]

mod client;
mod icon;
mod state;
mod update_terminal;

use anyhow::{bail, Context, Result};
use client::Client;
use ksni::{menu::*, Handle, MenuItem, ToolTip, TrayMethods};
use state::{label, Audio, Device, Outputs, Playback, Preference};
use std::{
    env,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::{mpsc, Notify};
use update_terminal::UpdateTerminal;

#[derive(Clone, Debug)]
enum Action {
    Pause,
    Resume,
    Volume(u8),
    Pack(String),
    Start,
    Stop,
    Autostart(bool),
    FollowDefault,
    Select(Device),
    RetryAudio,
    CheckUpdates,
    OpenUpdate,
}

impl Action {
    fn arguments(&self) -> Vec<String> {
        match self {
            Self::Pause => vec!["pause".into()],
            Self::Resume => vec!["resume".into()],
            Self::Volume(percent) => {
                vec!["volume".into(), (f64::from(*percent) / 100.0).to_string()]
            }
            Self::Pack(name) => vec!["switch".into(), "--".into(), name.clone()],
            Self::Start => vec!["service".into(), "start".into()],
            Self::Stop => vec!["stop".into()],
            Self::Autostart(enabled) => vec![
                "service".into(),
                "autostart".into(),
                if *enabled { "enable" } else { "disable" }.into(),
            ],
            Self::FollowDefault => vec!["audio".into(), "follow-default".into()],
            Self::Select(device) => vec![
                "audio".into(),
                "select".into(),
                "--backend".into(),
                device.backend.replace('_', "-"),
                format!("--id={}", device.id),
            ],
            Self::RetryAudio => vec!["audio".into(), "retry".into()],
            Self::CheckUpdates => vec!["update".into(), "--check".into()],
            Self::OpenUpdate => vec!["update".into()],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Snapshot {
    playback: Option<Playback>,
    status_error: String,
    audio: Option<Audio>,
    outputs: Vec<Device>,
    audio_error: String,
}

async fn read_snapshot(client: &Client) -> Snapshot {
    let mut snapshot = Snapshot::default();
    match client
        .invoke(&["status".into(), "--json".into()], Duration::from_secs(5))
        .await
        .and_then(|text| Playback::parse(&text))
    {
        Ok(playback) => snapshot.playback = Some(playback),
        Err(error) => {
            snapshot.status_error = error.to_string();
            return snapshot;
        }
    }
    if !snapshot.playback.as_ref().is_some_and(|p| p.running) {
        return snapshot;
    }
    // Older engines and default-only Linux backends retain all basic controls.
    match client
        .invoke(&["audio".into(), "status".into()], Duration::from_secs(5))
        .await
        .and_then(|text| Audio::parse(&text))
    {
        Ok(audio) if audio.supported() => {
            if audio.can_enumerate && audio.can_select {
                match client
                    .invoke(&["audio".into(), "outputs".into()], Duration::from_secs(5))
                    .await
                    .and_then(|text| Outputs::parse(&text))
                {
                    Ok(outputs) => snapshot.outputs = outputs.devices,
                    Err(error) => snapshot.audio_error = error.to_string(),
                }
            }
            snapshot.audio = Some(audio);
        }
        Ok(_) => {}
        Err(error) => snapshot.audio_error = error.to_string(),
    }
    snapshot
}

struct App {
    snapshot: Snapshot,
    busy: bool,
    action_error: String,
    update_text: Option<String>,
    checking_updates: bool,
    update_terminal_open: bool,
    icon: String,
    flat_menu: bool,
    actions: mpsc::Sender<Action>,
    refresh: Arc<Notify>,
    quit: Arc<Notify>,
}

impl App {
    fn can_submit(&self, action: &Action) -> bool {
        !self.busy && (!self.update_terminal_open || matches!(action, Action::CheckUpdates))
    }

    fn submit(&mut self, action: Action) {
        if !self.can_submit(&action) {
            return;
        }
        let checking_updates = matches!(action, Action::CheckUpdates);
        if self.actions.try_send(action).is_ok() {
            self.busy = true;
            self.action_error.clear();
            if checking_updates {
                self.checking_updates = true;
                self.update_text = None;
            }
        } else {
            self.action_error = "Another request is pending; refresh before retrying.".into();
        }
    }

    fn command(&self, title: &str, enabled: bool, action: Action) -> MenuItem<Self> {
        StandardItem {
            label: title.into(),
            enabled: enabled && self.can_submit(&action),
            activate: Box::new(move |app: &mut Self| app.submit(action.clone())),
            ..Default::default()
        }
        .into()
    }

    fn choice(
        &self,
        title: String,
        checked: bool,
        enabled: bool,
        action: Action,
    ) -> MenuItem<Self> {
        CheckmarkItem {
            label: title,
            checked,
            enabled: enabled && !checked && self.can_submit(&action),
            activate: Box::new(move |app: &mut Self| app.submit(action.clone())),
            ..Default::default()
        }
        .into()
    }

    fn audio_menu(&self, audio: &Audio) -> MenuItem<Self> {
        let confirmed = audio.requested.is_some();
        let mut items = vec![info(&format!("Output: {}", audio.availability))];
        if audio.can_select {
            items.push(self.choice(
                "Follow system default".into(),
                audio.requested == Some(Preference::SystemDefault),
                confirmed,
                Action::FollowDefault,
            ));
            let titles = output_labels(&self.snapshot.outputs);
            for (index, device) in self.snapshot.outputs.iter().enumerate() {
                let selected = audio.requested
                    == Some(Preference::Device {
                        backend: device.backend.clone(),
                        id: device.id.clone(),
                    });
                let title = titles[index].clone();
                items.push(self.choice(title, selected, confirmed, Action::Select(device.clone())));
            }
            if let Some(Preference::Device { backend, id }) = &audio.requested {
                if audio.can_enumerate
                    && self.snapshot.audio_error.is_empty()
                    && !self
                        .snapshot
                        .outputs
                        .iter()
                        .any(|device| device.backend == *backend && device.id == *id)
                {
                    items.push(info("Remembered output is not in the current list"));
                }
            }
        }
        if audio.can_retry {
            items.push(self.command("Retry audio (keep Pause)", true, Action::RetryAudio));
        }
        if !self.snapshot.audio_error.is_empty() {
            items.push(info(&self.snapshot.audio_error));
        }
        items.push(
            StandardItem {
                label: "Refresh outputs".into(),
                activate: Box::new(|app: &mut Self| app.refresh.notify_one()),
                ..Default::default()
            }
            .into(),
        );
        SubMenu {
            label: "Audio output".into(),
            submenu: items,
            ..Default::default()
        }
        .into()
    }
}

// Compare rendered labels, including fallback names and truncation. Reserve
// every plain name before suffixing, so a device named "Output (1)" cannot
// collide with an ordinal added to another device.
fn output_labels(devices: &[Device]) -> Vec<String> {
    let plain: Vec<String> = devices
        .iter()
        .map(|d| label(d.name.as_deref().unwrap_or("Unnamed output")))
        .collect();
    let mut used = plain.clone();
    plain
        .iter()
        .enumerate()
        .map(|(index, name)| {
            if plain.iter().filter(|other| *other == name).count() == 1 {
                return name.clone();
            }
            let mut ordinal = index + 1;
            loop {
                let candidate = format!("{name} ({ordinal})");
                if !used.contains(&candidate) {
                    used.push(candidate.clone());
                    break candidate;
                }
                ordinal += 1;
            }
        })
        .collect()
}

fn info<T>(text: &str) -> MenuItem<T> {
    StandardItem {
        label: label(text),
        enabled: false,
        ..Default::default()
    }
    .into()
}

// Some native importers size a submenu before its first asynchronous load.
// A root-only layout lets those hosts position all choices before showing it.
fn flatten_menu<T>(menu: Vec<MenuItem<T>>, enabled: bool) -> Vec<MenuItem<T>> {
    let mut flat = Vec::new();
    for item in menu {
        match item {
            MenuItem::SubMenu(group) => {
                if group.visible {
                    flat.push(info(&group.label));
                    flat.extend(flatten_menu(group.submenu, enabled && group.enabled));
                    flat.push(MenuItem::Separator);
                }
            }
            MenuItem::Standard(mut item) => {
                item.enabled &= enabled;
                flat.push(item.into());
            }
            MenuItem::Checkmark(mut item) => {
                item.enabled &= enabled;
                flat.push(item.into());
            }
            MenuItem::RadioGroup(mut group) => {
                for item in &mut group.options {
                    item.enabled &= enabled;
                }
                flat.push(group.into());
            }
            MenuItem::Separator => flat.push(MenuItem::Separator),
        }
    }
    flat
}

impl ksni::Tray for App {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "io.github.muneer320.klicky-tray".into()
    }
    fn title(&self) -> String {
        "Klicky controls".into()
    }
    fn icon_name(&self) -> String {
        self.icon.clone()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        icon::pixmaps()
    }
    fn tool_tip(&self) -> ToolTip {
        let state = self
            .snapshot
            .playback
            .as_ref()
            .map_or("Unavailable", Playback::title);
        ToolTip {
            title: format!("Klicky: {state}"),
            description: if self.action_error.is_empty() {
                &self.snapshot.status_error
            } else {
                &self.action_error
            }
            .chars()
            .filter(|c| !c.is_control())
            .take(512)
            .collect::<String>()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;"),
            ..Default::default()
        }
    }
    fn menu_about_to_show(&mut self) {
        self.refresh.notify_one();
    }
    fn watcher_online(&self) {
        self.refresh.notify_one();
    }
    fn watcher_offline(&self, reason: ksni::OfflineReason) -> bool {
        eprintln!(
            "Tray host unavailable ({reason:?}); waiting for it to return. Playback is unchanged."
        );
        true
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let playback = self.snapshot.playback.as_ref();
        let running = playback.is_some_and(|p| p.running);
        let paused = playback.is_some_and(|p| p.paused);
        let configurable = playback.is_some_and(Playback::can_configure);
        let state = playback.map_or("Unavailable", Playback::title);
        let mut menu = vec![
            info(&format!(
                "Klicky: {state}{}",
                if self.busy { " (working…)" } else { "" }
            )),
            self.command("Pause", running && !paused, Action::Pause),
            self.command("Resume", running && paused, Action::Resume),
            MenuItem::Separator,
        ];
        let mut volume = Vec::new();
        if let Some(state) = playback {
            volume.push(info(&format!("Current: {:.0}%", state.volume * 100.0)));
        }
        for percent in [0, 10, 25, 50, 75, 100] {
            let checked =
                playback.is_some_and(|p| (p.volume - f64::from(percent) / 100.0).abs() < 0.00001);
            volume.push(self.choice(
                format!("{percent}%"),
                checked,
                configurable,
                Action::Volume(percent),
            ));
        }
        menu.push(
            SubMenu {
                label: "Volume".into(),
                submenu: volume,
                ..Default::default()
            }
            .into(),
        );
        let mut packs = Vec::new();
        if let Some(state) = playback {
            for name in &state.packs {
                packs.push(self.choice(
                    label(name),
                    *name == state.sound_pack,
                    configurable,
                    Action::Pack(name.clone()),
                ));
            }
            if !state.packs.contains(&state.sound_pack) {
                packs.push(info(&format!("{} (Unavailable)", state.sound_pack)));
            }
        }
        menu.push(
            SubMenu {
                label: "Sound packs".into(),
                submenu: packs,
                enabled: configurable,
                ..Default::default()
            }
            .into(),
        );
        if let Some(audio) = &self.snapshot.audio {
            menu.push(self.audio_menu(audio));
        } else if !self.snapshot.audio_error.is_empty() {
            menu.push(info(&format!(
                "Audio output: {}",
                self.snapshot.audio_error
            )));
            menu.push(
                StandardItem {
                    label: "Refresh audio output".into(),
                    activate: Box::new(|app: &mut Self| app.refresh.notify_one()),
                    ..Default::default()
                }
                .into(),
            );
        }
        menu.extend([
            MenuItem::Separator,
            self.command(
                "Start playback",
                playback.is_some_and(|p| !p.running && !p.process_exists),
                Action::Start,
            ),
            self.command(
                "Stop playback",
                playback.is_some_and(|p| p.process_exists),
                Action::Stop,
            ),
            CheckmarkItem {
                label: "Start playback at login".into(),
                checked: playback.is_some_and(|p| p.autostart),
                enabled: playback.is_some() && !self.busy && !self.update_terminal_open,
                activate: Box::new(|app: &mut Self| {
                    if let Some(state) = &app.snapshot.playback {
                        app.submit(Action::Autostart(!state.autostart));
                    }
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            self.command(
                if self.checking_updates {
                    "Checking for updates…"
                } else {
                    "Check for updates"
                },
                true,
                Action::CheckUpdates,
            ),
        ]);
        if let Some(text) = &self.update_text {
            let lines = text
                .lines()
                .filter(|line| !line.trim().is_empty())
                .take(12)
                .map(info)
                .collect();
            menu.push(
                SubMenu {
                    label: "Update check result".into(),
                    submenu: lines,
                    ..Default::default()
                }
                .into(),
            );
        }
        menu.push(self.command(
            if self.update_terminal_open {
                "Update in progress…"
            } else {
                "Update…"
            },
            !self.update_terminal_open,
            Action::OpenUpdate,
        ));
        if !self.snapshot.status_error.is_empty() {
            menu.push(info(&self.snapshot.status_error));
        }
        if !self.action_error.is_empty() {
            menu.push(info(&self.action_error));
        }
        menu.extend([
            StandardItem {
                label: "Refresh status".into(),
                activate: Box::new(|app: &mut Self| app.refresh.notify_one()),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit tray helper (keep playback)".into(),
                activate: Box::new(|app: &mut Self| app.quit.notify_one()),
                ..Default::default()
            }
            .into(),
        ]);
        if self.flat_menu {
            flatten_menu(menu, true)
        } else {
            menu
        }
    }
}

async fn worker(
    client: Client,
    update_terminal: Option<&Path>,
    handle: &Handle<App>,
    mut actions: mpsc::Receiver<Action>,
    refresh: Arc<Notify>,
    seconds: u64,
) -> Result<()> {
    let mut timer = tokio::time::interval(Duration::from_secs(seconds));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut pending = None;
    let mut previous = None;
    loop {
        let action = if pending.is_some() {
            pending.take()
        } else {
            tokio::select! {
                biased;
                action = actions.recv() => Some(action.context("Tray service closed")?),
                _ = refresh.notified() => None,
                _ = timer.tick() => None,
            }
        };
        if let Some(action) = action {
            if matches!(action, Action::OpenUpdate) {
                let launched = (|| -> Result<_> {
                    let confirmation = UpdateTerminal::bind()?;
                    let executable =
                        env::current_exe().context("Cannot locate the Klicky tray helper")?;
                    let launcher = client.open_update_terminal(
                        update_terminal,
                        &executable,
                        confirmation.socket(),
                    )?;
                    Ok((confirmation, launcher))
                })();
                let failure = launched.as_ref().err().map(ToString::to_string);
                handle
                    .update(move |app| {
                        app.busy = false;
                        app.update_terminal_open = failure.is_none();
                        if let Some(failure) = failure {
                            app.action_error = failure;
                        }
                    })
                    .await
                    .context("Tray service closed")?;
                if let Ok((confirmation, launcher)) = launched {
                    let handle = handle.clone();
                    tokio::spawn(async move {
                        let result = confirmation.track(launcher).await;
                        let _ = handle
                            .update(move |app| {
                                app.update_terminal_open = false;
                                if let Err(error) = result {
                                    app.action_error = error.to_string();
                                }
                            })
                            .await;
                    });
                }
                continue;
            }
            let duration = if matches!(action, Action::CheckUpdates) {
                25
            } else {
                10
            };
            let result = client
                .invoke(&action.arguments(), Duration::from_secs(duration))
                .await
                .and_then(|output| {
                    if matches!(action, Action::CheckUpdates) && output.trim().is_empty() {
                        bail!("Update check returned no information; nothing was installed");
                    }
                    Ok(output)
                });
            let snapshot = read_snapshot(&client).await;
            previous = Some(snapshot.clone());
            handle
                .update(move |app| {
                    app.snapshot = snapshot;
                    app.busy = false;
                    app.checking_updates = false;
                    match result {
                        Ok(output) => {
                            app.action_error.clear();
                            if matches!(action, Action::CheckUpdates) {
                                app.update_text = Some(output);
                            }
                        }
                        Err(error) => {
                            app.action_error = error.to_string();
                            if matches!(action, Action::CheckUpdates) {
                                app.update_text = None;
                            }
                        }
                    }
                })
                .await
                .context("Tray service closed")?;
        } else {
            // An explicit action cancels a background refresh rather than
            // waiting behind a slow or unresponsive CLI.
            let snapshot = tokio::select! {
                biased;
                action = actions.recv() => { pending = Some(action.context("Tray service closed")?); None },
                snapshot = read_snapshot(&client) => Some(snapshot),
            };
            if let Some(snapshot) = snapshot {
                if previous.as_ref() != Some(&snapshot) {
                    previous = Some(snapshot.clone());
                    handle
                        .update(move |app| app.snapshot = snapshot)
                        .await
                        .context("Tray service closed")?;
                }
            }
        }
    }
}

struct Options {
    cli: PathBuf,
    update_terminal: Option<PathBuf>,
    icon: String,
    seconds: u64,
    wait: bool,
    flat_menu: bool,
}

fn options() -> Result<Option<Options>> {
    let source_cli = env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".local/bin/klicky"));
    let mut cli = env::var_os("KLICKY_TRAY_CLI")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            source_cli
                .filter(|path| path.is_file())
                .unwrap_or_else(|| "klicky".into())
        });
    let mut icon = String::new();
    let mut update_terminal = env::var_os("KLICKY_TRAY_UPDATE_TERMINAL")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let mut seconds = 10;
    let mut wait = false;
    let mut flat_menu = false;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--cli") => {
                cli = args
                    .next()
                    .context("--cli requires an executable path")?
                    .into()
            }
            Some("--icon") => {
                icon = args
                    .next()
                    .context("--icon requires an icon name or path")?
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("Icon path must be UTF-8"))?
            }
            Some("--update-terminal") => {
                update_terminal = Some(
                    args.next()
                        .context("--update-terminal requires an executable path")?
                        .into(),
                );
            }
            Some("--refresh-seconds") => {
                seconds = args
                    .next()
                    .context("--refresh-seconds requires a number")?
                    .to_string_lossy()
                    .parse()?;
                if !(2..=60).contains(&seconds) {
                    bail!("Refresh interval must be 2-60 seconds");
                }
            }
            Some("--wait-for-tray") => wait = true,
            Some("--flat-menu") => flat_menu = true,
            Some("--version") => {
                println!("klicky-tray {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            Some("--help") | Some("-h") => {
                println!("Klicky Linux tray controls\n\nUsage: klicky-tray [--cli PATH] [--icon NAME_OR_PATH] [--refresh-seconds 2..60] [--wait-for-tray] [--flat-menu] [--update-terminal PROGRAM]\n\nDefault refresh: 10 seconds. --wait-for-tray waits for desktop tray support at login.\n--flat-menu puts all choices in one menu for hosts with clipped submenus.\n--update-terminal sets the executable that opens the update command in a terminal.\nRequires a graphical session with StatusNotifierItem/D-BusMenu support.\nQuit closes only this helper. Playback and login startup are separate menu controls.");
                return Ok(None);
            }
            _ => bail!("Unknown argument: {} (use --help)", arg.to_string_lossy()),
        }
    }
    Ok(Some(Options {
        cli,
        update_terminal,
        icon,
        seconds,
        wait,
        flat_menu,
    }))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    if args
        .next()
        .is_some_and(|arg| arg == update_terminal::CONFIRM_ARG)
    {
        let socket = args.next().context("Missing update terminal socket")?;
        let cli = args.next().context("Missing Klicky executable")?;
        if args.next().is_some() {
            bail!("Unexpected update terminal arguments");
        }
        return update_terminal::confirm(Path::new(&socket), Path::new(&cli));
    }
    let Some(options) = options()? else {
        return Ok(());
    };
    // Owning a session-bus name prevents duplicate icons without PID files,
    // daemon ownership changes or writes to the user's Klicky configuration.
    let instance = zbus::Connection::session()
        .await
        .context("Cannot start tray helper: session bus unavailable")?;
    let ownership = instance
        .request_name_with_flags(
            "io.github.muneer320.KlickyTray",
            zbus::fdo::RequestNameFlags::DoNotQueue.into(),
        )
        .await
        .context("Cannot claim the tray helper session name")?;
    if ownership != zbus::fdo::RequestNameReply::PrimaryOwner {
        bail!("Another Klicky tray helper is already running in this session");
    }
    let (sender, receiver) = mpsc::channel(1);
    let refresh = Arc::new(Notify::new());
    let quit = Arc::new(Notify::new());
    let app = App {
        snapshot: Snapshot::default(),
        busy: false,
        action_error: String::new(),
        update_text: None,
        checking_updates: false,
        update_terminal_open: false,
        icon: options.icon,
        flat_menu: options.flat_menu,
        actions: sender,
        refresh: refresh.clone(),
        quit: quit.clone(),
    };
    let handle = app.assume_sni_available(options.wait).spawn().await
        .context("No compatible tray host: enable StatusNotifierItem support (GNOME needs an extension), or use --wait-for-tray at login")?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let result = tokio::select! {
        result = worker(Client { binary: options.cli }, options.update_terminal.as_deref(), &handle, receiver, refresh, options.seconds) => result,
        _ = quit.notified() => Ok(()),
        _ = tokio::signal::ctrl_c() => Ok(()),
        _ = terminate.recv() => Ok(()),
    };
    handle.shutdown().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendered_output_names_are_distinct_without_changing_identity() {
        let names = [
            None,
            Some("Unnamed output".into()),
            Some("Unnamed output (1)".into()),
            Some("x".repeat(161)),
            Some(format!("{}y", "x".repeat(160))),
        ];
        let devices: Vec<Device> = names
            .into_iter()
            .enumerate()
            .map(|(i, name)| Device {
                backend: "pulse_audio".into(),
                id: format!("opaque:{i}"),
                name,
            })
            .collect();
        let titles = output_labels(&devices);
        assert_eq!(
            titles
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            devices.len()
        );
        for (i, device) in devices.iter().enumerate() {
            assert_eq!(
                Action::Select(device.clone()).arguments().last().unwrap(),
                &format!("--id=opaque:{i}")
            );
        }
    }

    #[tokio::test]
    async fn audio_status_failure_keeps_playback_and_a_refreshable_error() {
        // /bin/sh is only a stand-in CLI; no daemon or audio engine is started.
        let root = std::env::temp_dir().join(format!("klicky-tray-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let cli = root.join("cli");
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&cli, "#!/bin/sh\nif [ \"$1\" = status ]; then\nprintf '%s' '{\"schema_version\":1,\"running\":true,\"process_exists\":true,\"paused\":false,\"sound_pack\":\"oreo\",\"volume\":0.5,\"packs\":[\"oreo\"],\"autostart\":false}'\nelse\necho audio-query-failed >&2\nexit 1\nfi\n").unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o700)).unwrap();
        let snapshot = read_snapshot(&Client { binary: cli }).await;
        assert!(snapshot.playback.unwrap().running);
        assert!(snapshot.audio.is_none());
        assert!(snapshot.audio_error.contains("audio-query-failed"));
        std::fs::remove_dir_all(root).unwrap();
    }
}

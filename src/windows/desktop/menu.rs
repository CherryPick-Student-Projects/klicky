//! Build menus from one immutable view; retain command identities across the native loop.
use super::*;
use crate::windows::paths::same_name;
const PACK_BASE: u32 = 1000;
const VOLUME_BASE: u32 = 100;
const PAUSE: u32 = 1;
const RESUME: u32 = 2;
const RETRY: u32 = 3;
const QUIT: u32 = 4;
const REFRESH: u32 = 5;
const LOGIN_ENABLE: u32 = 6;
const LOGIN_DISABLE: u32 = 7;
const LOGIN_CHECK: u32 = 8;
const LOGIN_SETTINGS: u32 = 9;
const CHECK_UPDATES: u32 = 10;
const OPEN_UPDATE: u32 = 11;
const REFRESH_OUTPUTS: u32 = 12;
const FOLLOW_DEFAULT: u32 = 13;
const OUTPUT_BASE: u32 = 2000;

struct Snapshot {
    view: View,
    packs: Vec<String>,
    error: Option<String>,
    busy: bool,
    menu_open: bool,
    refreshing: bool,
    login_status: Option<StartupStatus>,
    login_busy: bool,
    outputs: Option<crate::audio::OutputList>,
    outputs_loading: bool,
    outputs_error: Option<String>,
    checking: bool,
    update_error: Option<String>,
    update_check: Option<Release>,
}
struct Release {
    latest: String,
    newer: bool,
    route: crate::update::Route,
}
impl Snapshot {
    fn capture(hwnd: HWND) -> Self {
        let state = state_ref(hwnd).borrow();
        Self {
            view: state.view.clone(),
            packs: state.packs.clone(),
            error: state
                .operation_error
                .clone()
                .or(state.view.last_error.clone())
                .or(state.startup_error.clone())
                .or(state.packs_error.clone()),
            busy: state.pending.iter().any(|pending| pending.kind.mutation()) || state.view.busy,
            menu_open: state.menu_open,
            refreshing: state.refreshing,
            login_status: state.startup_status,
            login_busy: state.startup.busy(),
            outputs: state.outputs.clone(),
            outputs_loading: state.outputs_loading,
            outputs_error: state.outputs_error.clone(),
            checking: state.checking_updates,
            update_error: state.update_error.clone(),
            update_check: state.update_check.as_ref().map(|check| Release {
                latest: check.latest.to_string(),
                newer: check.newer,
                route: check.route,
            }),
        }
    }
}
struct Built {
    menu: Menu,
    commands: std::collections::HashMap<u32, Command>,
}
fn build(snapshot: Snapshot) -> Result<Built> {
    let Snapshot {
        view,
        packs,
        error,
        busy,
        refreshing,
        login_status,
        login_busy,
        outputs,
        outputs_loading,
        outputs_error,
        checking,
        update_error,
        update_check,
        ..
    } = snapshot;
    let menu = Menu::new()?;
    let mut commands = std::collections::HashMap::new();
    commands.insert(PAUSE, Command::Pause { paused: true });
    commands.insert(RESUME, Command::Pause { paused: false });
    commands.insert(RETRY, Command::RetryAudio {});
    commands.insert(
        FOLLOW_DEFAULT,
        Command::Audio {
            command: crate::audio::AudioCommand::FollowDefault,
        },
    );
    menu.item(
        0,
        &format!("Klicky: {}", label(view.snapshot.state)),
        MF_GRAYED,
    )?;
    if view.finished {
        menu.item(0, "Finishing startup work before closing", MF_GRAYED)?;
    }
    if let Some(error) = error {
        menu.item(0, &menu_text(&error), MF_GRAYED)?;
    }
    let disabled = if busy || view.snapshot.state == EngineState::Stopping {
        MF_GRAYED
    } else {
        MF_ENABLED
    };
    let output_menu = Menu::new()?;
    output_menu.item(
        FOLLOW_DEFAULT,
        "Follow system default",
        if matches!(
            view.audio.requested,
            Some(crate::audio::OutputPreference::SystemDefault)
        ) {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        },
    )?;
    let devices = outputs
        .as_ref()
        .map_or(&[][..], |list| list.devices.as_slice());
    for (index, device) in devices.iter().enumerate() {
        commands.insert(
            OUTPUT_BASE + index as u32,
            Command::Audio {
                command: crate::audio::AudioCommand::Select {
                    backend: device.backend,
                    id: device.id.clone(),
                },
            },
        );
        let name = device.name.as_deref().unwrap_or("Audio output");
        let duplicates = devices
            .iter()
            .filter(|other| other.name == device.name)
            .count()
            > 1;
        let mut text = menu_text(name).replace('&', "&&");
        if duplicates {
            text.push_str(&format!(" ({})", index + 1));
        }
        if outputs
            .as_ref()
            .and_then(|list| list.suggested_speakers_id.as_ref())
            == Some(&device.id)
        {
            text.push_str(" (suggested speakers)");
        }
        let checked = matches!(&view.audio.requested, Some(crate::audio::OutputPreference::Device { backend: crate::audio::Backend::Wasapi, id }) if *id == device.id);
        output_menu.item(
            OUTPUT_BASE + index as u32,
            &text,
            if checked { MF_CHECKED } else { MF_UNCHECKED },
        )?;
    }
    if matches!(&view.audio.requested, Some(crate::audio::OutputPreference::Device { id, .. }) if !devices.iter().any(|device| device.id == *id))
    {
        output_menu.item(0, "Selected device is unavailable", MF_GRAYED | MF_CHECKED)?;
    }
    if let Some(active) = &view.audio.active {
        output_menu.item(
            0,
            &format!(
                "Output: {}",
                menu_text(active.name.as_deref().unwrap_or(&active.id)).replace('&', "&&")
            ),
            MF_GRAYED,
        )?;
    } else {
        output_menu.item(0, "No confirmed active output", MF_GRAYED)?;
    }
    if let Some(error) = outputs_error {
        output_menu.item(0, &menu_text(&error).replace('&', "&&"), MF_GRAYED)?;
    }
    output_menu.item(
        REFRESH_OUTPUTS,
        if outputs_loading {
            "Checking outputs..."
        } else {
            "Refresh outputs"
        },
        if outputs_loading {
            MF_GRAYED
        } else {
            MF_ENABLED
        },
    )?;
    menu.submenu("Audio output", output_menu, disabled)?;
    let pack_menu = Menu::new()?;
    for (index, name) in packs.iter().enumerate() {
        commands.insert(
            PACK_BASE + index as u32,
            Command::Switch { pack: name.clone() },
        );
        let checked = if same_name(name, &view.snapshot.sound_pack)? {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        pack_menu.item(PACK_BASE + index as u32, name, checked)?;
    }
    if packs.is_empty() {
        pack_menu.item(0, "No packs loaded", MF_GRAYED)?;
    }
    menu.submenu("Sound pack", pack_menu, disabled)?;
    let volume = Menu::new()?;
    for step in 0..=10 {
        commands.insert(
            VOLUME_BASE + step,
            Command::Volume {
                level: step as f32 / 10.0,
            },
        );
        let checked = if (view.snapshot.volume * 10.0 - step as f32).abs() < 0.01 {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        volume.item(VOLUME_BASE + step, &format!("{}%", step * 10), checked)?;
    }
    menu.submenu("Volume", volume, disabled)?;
    let live_controls = if view.snapshot.state == EngineState::Stopping {
        MF_GRAYED
    } else {
        MF_ENABLED
    };
    menu.item(
        PAUSE,
        "Pause",
        if view.paused {
            MF_GRAYED
        } else {
            live_controls
        },
    )?;
    menu.item(
        RESUME,
        "Resume",
        if view.paused {
            live_controls
        } else {
            MF_GRAYED
        },
    )?;
    menu.item(RETRY, "Retry audio", live_controls)?;
    menu.item(
        REFRESH,
        "Refresh sound packs",
        if refreshing { MF_GRAYED } else { MF_ENABLED },
    )?;
    let login = Menu::new()?;
    let login_label = if login_busy {
        "Checking or updating startup..."
    } else {
        match login_status {
            Some(StartupStatus::Absent) => "Not added to startup",
            Some(StartupStatus::Registered) => "Added; Windows controls startup approval",
            Some(StartupStatus::Foreign) => "Different or edited startup entry; preserved",
            Some(StartupStatus::DisabledByUser) => "Disabled in Windows Startup settings",
            Some(StartupStatus::DisabledByPolicy) => "Disabled by Windows policy",
            Some(StartupStatus::EnabledByPolicy) => "Enabled by Windows policy",
            None => "Startup status unavailable",
        }
    };
    login.item(0, login_label, MF_GRAYED)?;
    let login_disabled =
        login_busy || view.snapshot.state == EngineState::Stopping || view.finished;
    let conflict = matches!(
        login_status,
        Some(
            StartupStatus::Foreign
                | StartupStatus::DisabledByUser
                | StartupStatus::DisabledByPolicy
                | StartupStatus::EnabledByPolicy
        )
    );
    login.item(
        LOGIN_ENABLE,
        "Add Klicky to startup",
        if login_disabled || conflict || login_status == Some(StartupStatus::Registered) {
            MF_GRAYED
        } else {
            MF_ENABLED
        },
    )?;
    login.item(
        LOGIN_DISABLE,
        "Remove Klicky from startup",
        if login_disabled || conflict || login_status == Some(StartupStatus::Absent) {
            MF_GRAYED
        } else {
            MF_ENABLED
        },
    )?;
    login.item(
        LOGIN_CHECK,
        "Refresh startup status",
        if login_disabled {
            MF_GRAYED
        } else {
            MF_ENABLED
        },
    )?;
    login.item(
        LOGIN_SETTINGS,
        "Windows startup settings",
        if login_disabled {
            MF_GRAYED
        } else {
            MF_ENABLED
        },
    )?;
    menu.submenu("Start with Windows", login, MF_ENABLED)?;
    menu.item(
        CHECK_UPDATES,
        if checking {
            "Checking for updates..."
        } else {
            "Check for updates"
        },
        if checking || view.finished {
            MF_GRAYED
        } else {
            MF_ENABLED
        },
    )?;
    {
        if let Some(error) = &update_error {
            menu.item(0, &menu_text(error), MF_GRAYED)?;
        }
        if let Some(check) = &update_check {
            menu.item(
                0,
                &format!(
                    "Installed {}; latest {}",
                    env!("CARGO_PKG_VERSION"),
                    check.latest
                ),
                MF_GRAYED,
            )?;
            if check.newer {
                if check.route == crate::update::Route::Manual {
                    menu.item(0, "Manual update: see the installation guide", MF_GRAYED)?;
                } else {
                    menu.item(
                        OPEN_UPDATE,
                        &format!("Update using {}...", check.route.description()),
                        if checking || view.finished {
                            MF_GRAYED
                        } else {
                            MF_ENABLED
                        },
                    )?;
                }
            }
        }
    }
    menu.item(QUIT, "Quit Klicky", MF_ENABLED)?;
    Ok(Built { menu, commands })
}

struct Menu(HMENU);
impl Menu {
    fn new() -> Result<Self> {
        Ok(Self(unsafe { CreatePopupMenu()? }))
    }
    fn item(&self, id: u32, text: &str, flags: MENU_ITEM_FLAGS) -> Result<()> {
        let text = wide(&text.replace('&', "&&"));
        unsafe {
            AppendMenuW(
                self.0,
                flags | MF_STRING,
                id as usize,
                PCWSTR(text.as_ptr()),
            )?;
        }
        Ok(())
    }
    fn submenu(&self, text: &str, menu: Self, flags: MENU_ITEM_FLAGS) -> Result<()> {
        let text = wide(text);
        unsafe {
            AppendMenuW(
                self.0,
                MF_POPUP | flags,
                menu.0 .0 as usize,
                PCWSTR(text.as_ptr()),
            )?;
        }
        std::mem::forget(menu); // DestroyMenu(parent) owns successfully attached submenus.
        Ok(())
    }
}
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}

pub(super) fn show_menu(hwnd: HWND) -> Result<()> {
    update_view(hwnd)?;
    refresh_outputs(hwnd);
    let snapshot = Snapshot::capture(hwnd);
    if snapshot.menu_open {
        return Ok(());
    }
    let update_route = snapshot.update_check.as_ref().map(|check| check.route);
    let Built { menu, mut commands } = build(snapshot)?;
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point)?;
    }
    state_ref(hwnd).borrow_mut().menu_open = true;
    // Only while the native menu owns a nested loop: ensure remote Stop closes it.
    if unsafe { SetTimer(Some(hwnd), MENU_TIMER, 100, None) } == 0 {
        state_ref(hwnd).borrow_mut().menu_open = false;
        bail!("Cannot supervise the tray menu");
    }
    let selected = unsafe {
        let _ = SetForegroundWindow(hwnd);
        TrackPopupMenuEx(
            menu.0,
            (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON).0,
            point.x,
            point.y,
            hwnd,
            None,
        )
        .0 as u32
    };
    unsafe {
        let _ = KillTimer(Some(hwnd), MENU_TIMER);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    }
    state_ref(hwnd).borrow_mut().menu_open = false;
    if selected == REFRESH_OUTPUTS {
        refresh_outputs(hwnd);
        return Ok(());
    }
    if selected == CHECK_UPDATES {
        let mut state = state_ref(hwnd).borrow_mut();
        state.worker.work.try_send(Work::CheckRelease)?;
        state.checking_updates = true;
        return Ok(());
    }
    if selected == OPEN_UPDATE {
        let mut state = state_ref(hwnd).borrow_mut();
        if let Some(route) = update_route {
            state.worker.work.try_send(Work::Handoff(route))?;
            state.checking_updates = true;
        }
        return Ok(());
    }
    let login_request = match selected {
        LOGIN_ENABLE => Some(StartupRequest::Set(true)),
        LOGIN_DISABLE => Some(StartupRequest::Set(false)),
        LOGIN_CHECK => Some(StartupRequest::Check),
        LOGIN_SETTINGS => Some(StartupRequest::Settings),
        _ => None,
    };
    if let Some(request) = login_request {
        let mut state = state_ref(hwnd).borrow_mut();
        state.startup.submit(request)?;
        state.startup_error = None;
        return Ok(());
    }
    if selected == REFRESH {
        let mut state = state_ref(hwnd).borrow_mut();
        if !state.refreshing {
            state
                .worker
                .work
                .try_send(Work::Packs)
                .map_err(|_| anyhow::anyhow!("Tray metadata worker is unavailable"))?;
            state.refreshing = true;
        }
        return Ok(());
    }
    if selected == QUIT {
        state_ref(hwnd).borrow().controller.request_stop();
    } else if let Some(command) = commands.remove(&selected) {
        submit(hwnd, command)?;
    }
    Ok(())
}

pub(super) fn label(state: EngineState) -> &'static str {
    match state {
        EngineState::Starting => "Starting",
        EngineState::Ready => "Ready",
        EngineState::Paused => "Paused",
        EngineState::WaitingForAudio => "Waiting for audio",
        EngineState::Recovering => "Recovering audio",
        EngineState::Failed => "Failed",
        EngineState::Stopping => "Stopping",
    }
}
fn menu_text(text: &str) -> String {
    text.chars()
        .take(180)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

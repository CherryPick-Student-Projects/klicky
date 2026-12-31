//! Transaction completion and activation stay on the coordinator owner.
use std::sync::atomic::Ordering;
use std::time::Instant;

use super::{failure, Active, State};
use crate::windows::audio;
use crate::windows::control::PendingCommand;
use crate::windows::protocol::{Command, ErrorCode, Outcome};
use crate::windows::transactions::{
    Change, Completion, Phase, PlaybackChange, Prepared, Target, Worker,
};
use crate::SoundPack;
use anyhow::{bail, Context, Result};

impl State {
    pub(super) fn complete(&mut self, completion: Completion) {
        self.dirty = true;
        let Some(active) = self.active.take() else {
            return;
        };
        let activate = self.stopping.is_none()
            && !active.ticket.is_cancelled()
            && Instant::now() < active.deadline;
        match completion {
            Completion::Ready(Prepared::Outputs(outputs)) => {
                if let Some(pending) = active.pending {
                    pending.respond(if activate {
                        Outcome::Outputs { outputs }
                    } else {
                        failure(ErrorCode::Timeout, "Output query expired")
                    });
                }
            }
            Completion::Ready(Prepared::Playback(change)) if activate => {
                let result = self.activate_playback(change);
                if let Some(pending) = active.pending {
                    let outcome = match result {
                        Err(message) => failure(ErrorCode::Unavailable, &message),
                        Ok(()) if matches!(pending.request.command, Command::Audio { .. }) => {
                            self.audio_reply()
                        }
                        Ok(()) => self.success(),
                    };
                    pending.respond(outcome);
                }
            }
            Completion::Ready(Prepared::Playback(change)) => {
                if let Some(pack) = change.into_pack() {
                    self.retire_pack(pack);
                }
                self.deferred(active.pending);
            }
            Completion::Cancelled(Target::Settings) => self.deferred(active.pending),
            Completion::Cancelled(Target::Outputs) => {
                if let Some(pending) = active.pending {
                    pending.respond(failure(ErrorCode::Timeout, "Output query expired"));
                }
            }
            Completion::Failed {
                target,
                phase,
                error,
            } => {
                let message = format!("{error:#}");
                if matches!(target, Target::Settings) {
                    self.last_error = Some(message.clone());
                    if self.pack.is_none() && self.stopping.is_none() {
                        self.startup_error = Some(message.clone());
                    }
                }
                if let Some(pending) = active.pending {
                    let code = if !activate {
                        ErrorCode::Timeout
                    } else if phase == Phase::Persisting {
                        ErrorCode::PersistenceFailure
                    } else if matches!(pending.request.command, Command::Audio { .. }) {
                        ErrorCode::Unavailable
                    } else {
                        ErrorCode::InvalidPack
                    };
                    pending.respond(failure(code, &message));
                }
            }
        }
    }

    fn deferred(&mut self, pending: Option<PendingCommand>) {
        let message = "Change persisted for next start; cancellation, Stop or expiry prevented active playback";
        self.last_error = Some(message.into());
        if self.pack.is_none() && self.stopping.is_none() {
            self.startup_error = Some(message.into());
        }
        if let Some(pending) = pending {
            pending.respond(failure(ErrorCode::Timeout, message));
        }
    }

    fn activate_playback(&mut self, change: PlaybackChange) -> std::result::Result<(), String> {
        self.config_loaded = true;
        if let Err(error) = audio::devices::validate_preference(&change.config().audio_output) {
            self.config = change.config().clone();
            self.clear_output();
            if let Some(pack) = self.pack.take() {
                self.retire_pack(pack);
            }
            if let Some(pack) = change.into_pack() {
                self.retire_pack(pack);
            }
            self.startup_error = Some(format!("{error:#}"));
            return Err(error.to_string());
        }
        match change {
            PlaybackChange::Pack { config, pack } => {
                if let Some(output) = &self.output {
                    output.discard_voices();
                }
                if let Some(old) = self.pack.take() {
                    self.retire_pack(old);
                }
                self.config = config;
                self.pack = Some(pack);
                self.startup_error = None;
                if let Some(input) = &self.input {
                    if let Err(error) = input.discard_pending() {
                        self.fault = Some(format!("{error:#}"));
                    }
                }
            }
            PlaybackChange::Output(config) => {
                self.config.audio_output = config.audio_output;
                if self.pack.is_none() {
                    if let Err(error) = self.retry() {
                        let message = format!(
                            "Output preference saved, but recovery could not start: {error:#}"
                        );
                        self.last_error = Some(message.clone());
                        return Err(message);
                    }
                }
            }
            PlaybackChange::Volume(config) => {
                self.config.volume = config.volume;
                // Apply the mute boundary before acknowledging the volume change.
                self.sync_capture();
                if let Some(error) = &self.fault {
                    return Err(format!(
                        "Volume saved, but playback is unavailable: {error}"
                    ));
                }
            }
        }
        if let Err(error) = self.apply_output_preference() {
            self.clear_output();
            self.fault = Some(format!("{error:#}"));
            return Err(format!(
                "Preference saved but audio activation failed: {error:#}"
            ));
        }
        self.last_error = None;
        Ok(())
    }
    pub(super) fn submit(
        &mut self,
        change: Change,
        pending: Option<PendingCommand>,
        deadline: Instant,
    ) -> Result<()> {
        if self.active.is_some() || self.packs.as_ref().is_none_or(Worker::is_busy) {
            if let Some(pending) = pending {
                pending.respond(failure(
                    ErrorCode::Busy,
                    "Another configuration change is in progress",
                ));
            }
            bail!("another configuration change is in progress");
        }
        match self
            .packs
            .as_mut()
            .expect("available pack worker")
            .submit(change, deadline)
        {
            Ok(ticket) => {
                self.dirty = true;
                self.active = Some(Active {
                    ticket,
                    deadline,
                    pending,
                });
                Ok(())
            }
            Err(error) => {
                if let Some(pending) = pending {
                    pending.respond(failure(ErrorCode::Unavailable, &format!("{error:#}")));
                }
                Err(error)
            }
        }
    }

    pub(super) fn apply_output_preference(&mut self) -> Result<()> {
        let changed = {
            let audio = self.audio.as_ref().context("audio owner unavailable")?;
            let changed = audio.set_preference(&self.config.audio_output)?;
            audio.set_active(
                self.config_loaded && self.shared.desktop_active.load(Ordering::Acquire),
            );
            changed
        };
        if changed {
            self.clear_output();
            self.recovering = true;
            if let Some(input) = &self.input {
                input.discard_pending()?;
            }
        }
        Ok(())
    }

    pub(super) fn retire_pack(&mut self, pack: SoundPack) {
        if self.stopping.is_some() && self.input.is_none() && self.audio.is_none() {
            // Dispatch and every renderer are confirmed closed. A completion
            // racing worker shutdown needs no retirement or false cleanup fault.
            drop(pack);
            return;
        }
        let result = match &self.packs {
            Some(worker) => worker.retire(pack),
            None => Err(pack),
        };
        if let Err(pack) = result {
            // One transaction is outstanding. A failed retirement closes further
            // mutations, bounding this quarantine until supervised shutdown.
            self.retired.push(pack);
            self.fault = Some("pack cleanup is unavailable; quit and restart Klicky".into());
        }
    }
}

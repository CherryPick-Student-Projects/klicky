//! Bounded admission, settlement and derived state for native tray receipts.
use super::{Command, Instant, Outcome, Receiver};
use crate::audio::{AudioCommand, OutputList};
use anyhow::{bail, Result};
use crossbeam_channel::TryRecvError;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Control,
    Settings,
    Audio,
    AudioSettings,
    Outputs,
}
impl Kind {
    fn from_command(command: &Command) -> Self {
        match command {
            Command::Switch { .. } | Command::Volume { .. } => Self::Settings,
            Command::Audio {
                command: AudioCommand::Outputs,
            } => Self::Outputs,
            Command::Audio {
                command: AudioCommand::Select { .. } | AudioCommand::FollowDefault,
            } => Self::AudioSettings,
            Command::Audio { .. } => Self::Audio,
            _ => Self::Control,
        }
    }
    fn mutation(self) -> bool {
        matches!(self, Self::Settings | Self::AudioSettings)
    }
    fn success(self) -> bool {
        matches!(self, Self::Control | Self::Settings)
    }
    fn audio(self) -> bool {
        matches!(self, Self::Audio | Self::AudioSettings)
    }
    fn outputs(self) -> bool {
        self == Self::Outputs
    }
}
struct Receipt {
    reply: Receiver<Outcome>,
    deadline: Instant,
    kind: Kind,
}

#[derive(Default)]
pub(super) struct Pending {
    receipts: Vec<Receipt>,
}
#[derive(Default)]
pub(super) struct Settled {
    pub(super) outputs: Option<OutputList>,
    pub(super) output_error: Option<String>,
    pub(super) error: Option<String>,
}
impl Pending {
    /// Returns whether this admission starts an output-list request.
    pub(super) fn submit(
        &mut self,
        command: Command,
        now: Instant,
        send: impl FnOnce(Command, Instant) -> Result<Receiver<Outcome>>,
    ) -> Result<bool> {
        if self.receipts.len() == 4 {
            bail!("Tray command queue is busy");
        }
        let kind = Kind::from_command(&command);
        let deadline = now + Duration::from_secs(3);
        let reply = send(command, deadline)?;
        self.receipts.push(Receipt {
            reply,
            deadline,
            kind,
        });
        Ok(kind.outputs())
    }
    pub(super) fn poll(&mut self, now: Instant) -> Settled {
        let mut settled = Settled::default();
        self.receipts.retain(|pending| {
            let failure = match pending.reply.try_recv() {
                Ok(Outcome::Success { .. }) if pending.kind.success() => return false,
                Ok(Outcome::Audio { .. }) if pending.kind.audio() => return false,
                Ok(Outcome::Outputs { outputs }) if pending.kind.outputs() => {
                    settled.outputs = Some(outputs);
                    return false;
                }
                Ok(Outcome::Failure { message, .. }) => message,
                Ok(_) => "Unexpected command response".into(),
                Err(TryRecvError::Empty) if now < pending.deadline => return true,
                Err(TryRecvError::Empty) => {
                    "Command confirmation timed out; outcome is unknown".into()
                }
                Err(TryRecvError::Disconnected) => {
                    "Command receipt disconnected; outcome is unknown".into()
                }
            };
            if pending.kind.outputs() {
                settled.output_error = Some(failure);
            } else {
                settled.error = Some(failure);
            }
            false
        });
        settled
    }
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
    pub(super) fn outputs_loading(&self) -> bool {
        self.receipts.iter().any(|pending| pending.kind.outputs())
    }
    pub(super) fn mutation_busy(&self) -> bool {
        self.receipts.iter().any(|pending| pending.kind.mutation())
    }
}

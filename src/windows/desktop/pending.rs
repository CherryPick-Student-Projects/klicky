//! One command-derived receipt kind determines busy state and accepted replies.
use super::{Command, Instant, Outcome, Receiver};
use crate::audio::AudioCommand;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Control,
    Settings,
    Audio,
    AudioSettings,
    Outputs,
}
impl Kind {
    pub(super) fn from_command(command: &Command) -> Self {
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
    pub(super) fn mutation(self) -> bool {
        matches!(self, Self::Settings | Self::AudioSettings)
    }
    pub(super) fn success(self) -> bool {
        matches!(self, Self::Control | Self::Settings)
    }
    pub(super) fn audio(self) -> bool {
        matches!(self, Self::Audio | Self::AudioSettings)
    }
    pub(super) fn outputs(self) -> bool {
        self == Self::Outputs
    }
}
pub(super) struct Pending {
    pub(super) reply: Receiver<Outcome>,
    pub(super) deadline: Instant,
    pub(super) kind: Kind,
}

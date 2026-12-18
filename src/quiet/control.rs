//! New typed quiet commands/status; legacy playback response shapes stay intact.
use super::{QuietReasons, QuietState, SnoozeDuration, SnoozeError};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Status {},
    TogglePause {},
    Snooze { minutes: u64 },
    CancelSnooze {},
}

impl Command {
    pub fn validate(&self) -> Result<(), SnoozeError> {
        if let Self::Snooze { minutes } = self {
            SnoozeDuration::from_minutes(*minutes)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub schema_version: u32,
    pub reasons: QuietReasons,
    pub snooze_remaining_ms: Option<u64>,
}

impl Status {
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.schema_version == 1, "unsupported quiet schema");
        anyhow::ensure!(
            self.reasons.snoozed == self.snooze_remaining_ms.is_some()
                && self
                    .snooze_remaining_ms
                    .is_none_or(|value| value <= 86_400_000),
            "invalid quiet snooze state"
        );
        Ok(())
    }
}

impl QuietState {
    /// The engine owner processes expiry and applies its voice/input fences.
    /// Validation/addition failure leaves all quiet reasons unchanged.
    pub fn apply(&mut self, command: &Command, now: Duration) -> Result<bool, SnoozeError> {
        // Return whether the owner must fence input/voices. Cancelling an absent
        // snooze is a no-op; replacing a deadline remains a transition.
        let changed = match command {
            Command::Status {} => false,
            Command::TogglePause {} => {
                self.toggle_manual_pause();
                true
            }
            Command::Snooze { minutes } => {
                self.snooze(now, SnoozeDuration::from_minutes(*minutes)?)?;
                true
            }
            Command::CancelSnooze {} => {
                let changed = self.reasons().snoozed;
                self.cancel_snooze();
                changed
            }
        };
        Ok(changed)
    }

    pub fn status(&self, now: Duration) -> Status {
        Status {
            schema_version: 1,
            reasons: self.reasons(),
            snooze_remaining_ms: self
                .snooze_remaining(now)
                .map(|remaining| remaining.as_millis().min(86_400_000) as u64),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redundant_cancellation_does_not_request_a_playback_fence() {
        let mut quiet = QuietState::default();
        assert!(!quiet
            .apply(&Command::CancelSnooze {}, Duration::ZERO)
            .unwrap());
        assert!(quiet
            .apply(&Command::Snooze { minutes: 1 }, Duration::ZERO)
            .unwrap());
        assert!(quiet
            .apply(&Command::CancelSnooze {}, Duration::ZERO)
            .unwrap());
        assert!(!quiet
            .apply(&Command::CancelSnooze {}, Duration::ZERO)
            .unwrap());
    }

    #[test]
    fn wire_commands_reject_unknown_and_invalid_durations() {
        for text in [
            r#"{"action":"status","extra":true}"#,
            r#"{"action":"snooze","minutes":-1}"#,
            r#"{"action":"snooze","minutes":1.5}"#,
            r#"{"action":"snooze","minutes":18446744073709551616}"#,
        ] {
            assert!(serde_json::from_str::<Command>(text).is_err(), "{text}");
        }
        for minutes in [0, 1441, u64::MAX] {
            assert!(Command::Snooze { minutes }.validate().is_err());
        }
        for minutes in [1, 1440] {
            assert!(Command::Snooze { minutes }.validate().is_ok());
        }
    }

    #[test]
    fn new_controls_do_not_clear_other_reasons_or_persist_session_state() {
        let mut quiet = QuietState::new(true);
        quiet.set_microphone_quiet(true);
        quiet
            .apply(&Command::Snooze { minutes: 1 }, Duration::ZERO)
            .unwrap();
        quiet
            .apply(&Command::TogglePause {}, Duration::ZERO)
            .unwrap();
        assert!(!quiet.reasons().manual_paused);
        assert!(quiet.reasons().microphone && quiet.reasons().snoozed);
        quiet
            .apply(&Command::CancelSnooze {}, Duration::ZERO)
            .unwrap();
        let status = quiet.status(Duration::ZERO);
        status.validate().unwrap();
        assert!(status.reasons.microphone);
        assert_eq!(status.snooze_remaining_ms, None);
        let encoded = serde_json::to_vec(&status).unwrap();
        assert_eq!(serde_json::from_slice::<Status>(&encoded).unwrap(), status);
    }
}

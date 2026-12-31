//! New typed quiet commands/status; legacy playback response shapes stay intact.
use super::{QuietReasons, QuietState, SnoozeDuration, SnoozeError};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, clap::Subcommand)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    /// Show confirmed quiet reasons and remaining snooze time
    Status {},
    /// Toggle manual Pause once, leaving other reasons unchanged
    TogglePause {},
    /// Start or replace Snooze for 1 to 1440 whole minutes
    Snooze {
        #[arg(value_parser = clap::value_parser!(u64).range(1..=1440))]
        minutes: u64,
    },
    /// Clear only Snooze, even if already inactive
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
    // v1 requires an explicit null when no snooze is active.
    #[serde(deserialize_with = "Option::deserialize")]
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

pub(crate) fn run_cli(
    command: Command,
    send: impl FnOnce(Command) -> anyhow::Result<Status>,
) -> anyhow::Result<()> {
    use anyhow::Context;
    command.validate()?;
    let advice = match command {
        Command::Status {} => "Quiet status unavailable. Check that a compatible engine is running",
        _ => "Quiet change not confirmed. Check 'klicky quiet status' before retrying",
    };
    let status = send(command.clone())
        .and_then(|status| {
            status.validate()?;
            match command {
                Command::Snooze { minutes } => anyhow::ensure!(
                    status
                        .snooze_remaining_ms
                        .is_some_and(|ms| ms > 0 && ms <= minutes * 60_000),
                    "reply does not confirm the requested snooze"
                ),
                Command::CancelSnooze {} => anyhow::ensure!(
                    !status.reasons.snoozed,
                    "reply still reports an active snooze"
                ),
                Command::Status {} | Command::TogglePause {} => {}
            }
            Ok(status)
        })
        .context(advice)?;
    println!("{}", serde_json::to_string(&status)?);
    Ok(())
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
    fn cli_rejects_unconfirmed_or_invalid_status() {
        let mut status = QuietState::default().status(Duration::ZERO);
        let mut missing = serde_json::to_value(&status).unwrap();
        missing
            .as_object_mut()
            .unwrap()
            .remove("snooze_remaining_ms");
        assert!(serde_json::from_value::<Status>(missing).is_err());
        status.schema_version = 2;
        assert!(run_cli(Command::Status {}, |_| Ok(status.clone())).is_err());
        status.schema_version = 1;
        status.snooze_remaining_ms = Some(1);
        assert!(run_cli(Command::Status {}, |_| Ok(status)).is_err());
        let err = run_cli(Command::TogglePause {}, |_| anyhow::bail!("timeout")).unwrap_err();
        assert!(err.to_string().contains("quiet status"));
        assert!(run_cli(Command::Snooze { minutes: 0 }, |_| panic!(
            "sent invalid command"
        ))
        .is_err());
    }

    #[test]
    fn cli_rejects_contradictory_snooze_confirmations_without_retrying() {
        for (action, remaining) in [
            (Command::Snooze { minutes: 1 }, None),
            (Command::Snooze { minutes: 1 }, Some(0)),
            (Command::Snooze { minutes: 1 }, Some(60_001)),
            (Command::CancelSnooze {}, Some(1)),
        ] {
            let mut reply = QuietState::default().status(Duration::ZERO);
            reply.reasons.snoozed = remaining.is_some();
            reply.snooze_remaining_ms = remaining;
            reply.validate().unwrap();
            let err = run_cli(action, |_| Ok(reply)).unwrap_err();
            assert!(err.to_string().contains("quiet status"));
        }
    }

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

//! Session-only quiet reasons. This policy does not own playback or a clock.
//!
//! The engine must expire snooze before status/input dispatch, clear voices and
//! fence old input around quiet transitions, then combine these reasons with its
//! existing lifecycle, session and audio gates.
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub(crate) mod clock;
pub mod control;
use std::fmt;
use std::time::Duration;

/// Validated whole minutes, shared by future CLI and engine admission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnoozeDuration(Duration);

impl SnoozeDuration {
    pub fn from_minutes(minutes: u64) -> Result<Self, SnoozeError> {
        if !(1..=1440).contains(&minutes) {
            return Err(SnoozeError::InvalidMinutes);
        }
        Ok(Self(Duration::from_secs(minutes * 60)))
    }

    pub fn duration(self) -> Duration {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnoozeError {
    InvalidMinutes,
    DeadlineOverflow,
}

impl fmt::Display for SnoozeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidMinutes => "snooze must be from 1 through 1440 whole minutes",
            Self::DeadlineOverflow => "snooze deadline exceeds the clock range",
        })
    }
}

impl std::error::Error for SnoozeError {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuietReasons {
    pub manual_paused: bool,
    pub snoozed: bool,
    pub microphone: bool,
}

impl QuietReasons {
    /// False only removes the quiet gate; it does not authorize playback.
    pub fn is_quiet(self) -> bool {
        self.manual_paused || self.snoozed || self.microphone
    }
}

/// Owned by one engine. Never serialize temporary reasons or deadlines.
#[derive(Debug, Default)]
pub struct QuietState {
    manual_paused: bool,
    microphone: bool,
    snooze_deadline: Option<Duration>,
}

impl QuietState {
    /// Preserve an explicit initial manual Pause, including installer handoffs.
    pub fn new(manual_paused: bool) -> Self {
        Self {
            manual_paused,
            ..Self::default()
        }
    }

    pub fn reasons(&self) -> QuietReasons {
        QuietReasons {
            manual_paused: self.manual_paused,
            snoozed: self.snooze_deadline.is_some(),
            microphone: self.microphone,
        }
    }

    /// Resume clears manual Pause only.
    pub fn set_manual_paused(&mut self, paused: bool) {
        self.manual_paused = paused;
    }

    /// Call at the engine owner, never as a status-then-mutation sequence.
    pub fn toggle_manual_pause(&mut self) {
        self.manual_paused = !self.manual_paused;
    }

    /// The detector policy owns observation validity and feature enablement.
    pub fn set_microphone_quiet(&mut self, quiet: bool) {
        self.microphone = quiet;
    }

    /// Replace the previous deadline, even when shorter.
    ///
    /// Every time supplied to this state must use the same suspend-inclusive
    /// monotonic origin. Do not substitute wall time or assume Instant counts
    /// sleep on every platform. Native clock adapters belong to the engine.
    pub fn snooze(&mut self, now: Duration, duration: SnoozeDuration) -> Result<(), SnoozeError> {
        let deadline = now
            .checked_add(duration.duration())
            .ok_or(SnoozeError::DeadlineOverflow)?;
        self.snooze_deadline = Some(deadline);
        Ok(())
    }

    pub fn cancel_snooze(&mut self) {
        self.snooze_deadline = None;
    }

    /// Clear only snooze, at or beyond its deadline. Reports reason removal.
    pub fn expire_snooze(&mut self, now: Duration) -> bool {
        if self.snooze_deadline.is_some_and(|deadline| now >= deadline) {
            self.snooze_deadline = None;
            true
        } else {
            false
        }
    }

    /// Descriptive only; callers must process expiry before publishing status.
    pub fn snooze_remaining(&self, now: Duration) -> Option<Duration> {
        self.snooze_deadline
            .map(|deadline| deadline.saturating_sub(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(value: u64) -> SnoozeDuration {
        SnoozeDuration::from_minutes(value).unwrap()
    }

    #[test]
    fn each_reason_is_independent_in_every_combination() {
        for manual in [false, true] {
            for snoozed in [false, true] {
                for microphone in [false, true] {
                    let make_state = || {
                        let mut state = QuietState::new(manual);
                        state.set_microphone_quiet(microphone);
                        if snoozed {
                            state.snooze(Duration::ZERO, minutes(1)).unwrap();
                        }
                        state
                    };
                    let state = make_state();
                    assert_eq!(state.reasons().is_quiet(), manual || snoozed || microphone);

                    let mut resumed = make_state();
                    resumed.set_manual_paused(false);
                    assert_eq!(
                        resumed.reasons(),
                        QuietReasons {
                            manual_paused: false,
                            snoozed,
                            microphone,
                        }
                    );
                    let mut cancelled = make_state();
                    cancelled.cancel_snooze();
                    assert_eq!(
                        cancelled.reasons(),
                        QuietReasons {
                            manual_paused: manual,
                            snoozed: false,
                            microphone,
                        }
                    );
                    let mut inactive = make_state();
                    inactive.set_microphone_quiet(false);
                    assert_eq!(
                        inactive.reasons(),
                        QuietReasons {
                            manual_paused: manual,
                            snoozed,
                            microphone: false,
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn expiry_preserves_later_manual_pause_and_microphone_quiet() {
        let mut state = QuietState::default();
        state.snooze(Duration::ZERO, minutes(1)).unwrap();
        state.set_manual_paused(true);
        state.set_microphone_quiet(true);
        assert!(!state.expire_snooze(Duration::from_secs(59)));
        assert!(state.expire_snooze(Duration::from_secs(60)));
        assert!(!state.expire_snooze(Duration::from_secs(61)));
        assert_eq!(
            state.reasons(),
            QuietReasons {
                manual_paused: true,
                snoozed: false,
                microphone: true,
            }
        );
    }

    #[test]
    fn repeated_snooze_replaces_with_shorter_or_longer_deadline() {
        let mut state = QuietState::default();
        state.snooze(Duration::ZERO, minutes(60)).unwrap();
        state.snooze(Duration::from_secs(10), minutes(1)).unwrap();
        assert_eq!(
            state.snooze_remaining(Duration::from_secs(20)),
            Some(Duration::from_secs(50))
        );
        assert!(state.expire_snooze(Duration::from_secs(70)));
        state.snooze(Duration::from_secs(80), minutes(1)).unwrap();
        state.snooze(Duration::from_secs(90), minutes(60)).unwrap();
        assert!(!state.expire_snooze(Duration::from_secs(140)));
        assert!(state.expire_snooze(Duration::from_secs(3690)));
    }

    #[test]
    fn elapsed_sleep_jump_expires_snooze_without_clearing_other_reasons() {
        let mut state = QuietState::new(true);
        state.snooze(Duration::from_secs(100), minutes(15)).unwrap();
        // The future native adapter must include sleep in this injected reading.
        assert!(state.expire_snooze(Duration::from_secs(7200)));
        assert!(state.reasons().manual_paused);
        assert_eq!(state.snooze_remaining(Duration::from_secs(7200)), None);
    }

    #[test]
    fn toggle_changes_manual_intent_even_while_temporarily_quiet() {
        let mut state = QuietState::default();
        state.snooze(Duration::ZERO, minutes(1)).unwrap();
        state.set_microphone_quiet(true);
        state.toggle_manual_pause();
        assert!(state.reasons().manual_paused);
        state.toggle_manual_pause();
        assert!(!state.reasons().manual_paused);
        assert!(state.reasons().snoozed && state.reasons().microphone);
    }

    #[test]
    fn durations_are_bounded_and_overflow_does_not_replace_existing_snooze() {
        for invalid in [0, 1441, u64::MAX] {
            assert_eq!(
                SnoozeDuration::from_minutes(invalid),
                Err(SnoozeError::InvalidMinutes)
            );
        }
        assert_eq!(minutes(1).duration(), Duration::from_secs(60));
        assert_eq!(minutes(1440).duration(), Duration::from_secs(86400));
        let mut state = QuietState::default();
        state.snooze(Duration::ZERO, minutes(1)).unwrap();
        assert_eq!(
            state.snooze(Duration::MAX, minutes(1)),
            Err(SnoozeError::DeadlineOverflow)
        );
        assert_eq!(
            state.snooze_remaining(Duration::ZERO),
            Some(Duration::from_secs(60))
        );
    }

    #[test]
    fn a_new_session_has_no_temporary_reasons() {
        let mut old = QuietState::new(true);
        old.snooze(Duration::ZERO, minutes(1440)).unwrap();
        old.set_microphone_quiet(true);
        let fresh = QuietState::default();
        assert!(!fresh.reasons().is_quiet());
        assert!(QuietState::new(true).reasons().manual_paused);
    }
}

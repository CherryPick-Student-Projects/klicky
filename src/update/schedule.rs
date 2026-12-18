//! Pure discovery cadence; no runtime caller, network, installation or persistence.
//!
//! All readings use one suspend-inclusive monotonic origin. The future cache
//! owner must translate validated persisted history into this session's clock,
//! recheck eligibility under interprocess exclusion, and own request shutdown.
use std::fmt;
use std::time::Duration;

const STARTUP_DELAY: Duration = Duration::from_secs(15);
const HOUR: Duration = Duration::from_secs(3600);
pub(super) const DAY: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Automatic,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Start,
    /// Share the existing request's result; do not submit another request.
    Coalesced,
    Disabled,
    Wait(Duration),
}

/// Controlled outcome from the existing release checker, not another parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckResult {
    /// Both current and newer published releases establish the normal cadence.
    Success,
    Failure {
        /// Validated server guidance, measured from completion. This lower bound
        /// also applies to manual refresh and may exceed the normal retry cap.
        retry_after: Option<Duration>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleError {
    NoRequest,
    ClockOverflow,
}

/// Relative projection of validated cache history into one session's clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct History {
    pub automatic_in: Duration,
    pub rate_limit_in: Duration,
    pub failures: u8,
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoRequest => "no update check is in flight",
            Self::ClockOverflow => "update deadline exceeds the clock range",
        })
    }
}

impl std::error::Error for ScheduleError {}

/// One local scheduling owner. Callers serialize admission and complete exactly
/// once per Start, including failure/cancellation. This is not an OS lock or a
/// notification-delivery guarantee. Automatic preference is supplied per request.
#[derive(Debug)]
pub struct Schedule {
    startup_not_before: Duration,
    next_automatic: Duration,
    rate_limit_until: Duration,
    failures: u8,
    in_flight: bool,
}

impl Schedule {
    /// Restores cadence only. The live helper separately owns its startup gate.
    pub fn from_history(now: Duration, history: History) -> Result<Self, ScheduleError> {
        Ok(Self {
            startup_not_before: now,
            next_automatic: deadline(now, history.automatic_in)?,
            rate_limit_until: deadline(now, history.rate_limit_in)?,
            failures: history.failures.min(6),
            in_flight: false,
        })
    }

    pub fn history(&self, now: Duration) -> History {
        History {
            automatic_in: self.next_automatic.saturating_sub(now),
            rate_limit_in: self.rate_limit_until.saturating_sub(now),
            failures: self.failures,
        }
    }

    pub fn new(now: Duration) -> Result<Self, ScheduleError> {
        Ok(Self {
            startup_not_before: deadline(now, STARTUP_DELAY)?,
            next_automatic: now,
            rate_limit_until: now,
            failures: 0,
            in_flight: false,
        })
    }

    /// Manual refresh bypasses normal cadence, startup delay and automatic opt-out.
    /// Neither trigger bypasses a server cooldown or creates a second local flight.
    pub fn request(
        &mut self,
        now: Duration,
        trigger: Trigger,
        automatic_enabled: bool,
    ) -> Decision {
        if trigger == Trigger::Automatic && !automatic_enabled {
            return Decision::Disabled;
        }
        if self.in_flight {
            return Decision::Coalesced;
        }
        let eligible = if trigger == Trigger::Automatic {
            self.next_automatic
                .max(self.startup_not_before)
                .max(self.rate_limit_until)
        } else {
            self.rate_limit_until
        };
        if now < eligible {
            return Decision::Wait(eligible - now);
        }
        self.in_flight = true;
        Decision::Start
    }

    /// Anchor intervals at completion, not request start. A checked-arithmetic
    /// failure leaves state untouched; the owner must stop/resynchronize its clock.
    pub fn complete(&mut self, now: Duration, result: CheckResult) -> Result<(), ScheduleError> {
        if !self.in_flight {
            return Err(ScheduleError::NoRequest);
        }
        let (failures, delay, retry_after) = match result {
            CheckResult::Success => (0, DAY, Duration::ZERO),
            CheckResult::Failure { retry_after } => {
                // Six failures reach the cap; avoid unbounded counters/shifts.
                let failures = (self.failures + 1).min(6);
                let retry = (HOUR * (1 << (failures - 1))).min(DAY);
                (failures, retry, retry_after.unwrap_or(Duration::ZERO))
            }
        };
        let next_automatic = deadline(now, delay.max(retry_after))?;
        let rate_limit_until = deadline(now, retry_after)?;
        self.failures = failures;
        self.next_automatic = next_automatic;
        self.rate_limit_until = rate_limit_until;
        self.in_flight = false;
        Ok(())
    }
}

fn deadline(now: Duration, delay: Duration) -> Result<Duration, ScheduleError> {
    now.checked_add(delay).ok_or(ScheduleError::ClockOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_history_retains_retry_and_server_floor_without_restarting_startup_gate() {
        let mut schedule = Schedule::from_history(
            Duration::from_secs(100),
            History {
                automatic_in: HOUR,
                rate_limit_in: HOUR * 2,
                failures: 6,
            },
        )
        .unwrap();
        assert_eq!(
            schedule.request(Duration::from_secs(100), Trigger::Manual, false),
            Decision::Wait(HOUR * 2)
        );
        let now = Duration::from_secs(100) + HOUR * 2;
        assert_eq!(
            schedule.request(now, Trigger::Automatic, true),
            Decision::Start
        );
        schedule
            .complete(now, CheckResult::Failure { retry_after: None })
            .unwrap();
        let history = schedule.history(now + HOUR);
        assert_eq!(history.automatic_in, DAY - HOUR);
        assert_eq!(history.failures, 6);
        assert!(Schedule::from_history(Duration::MAX, history).is_err());
        assert_eq!(
            Schedule::from_history(Duration::ZERO, History::default())
                .unwrap()
                .request(Duration::ZERO, Trigger::Automatic, true),
            Decision::Start
        );
    }

    #[derive(Default)]
    struct Clock(Duration);

    impl Clock {
        fn advance(&mut self, elapsed: Duration) {
            self.0 += elapsed;
        }
    }

    fn automatic(schedule: &mut Schedule, clock: &Clock) -> Decision {
        schedule.request(clock.0, Trigger::Automatic, true)
    }

    #[test]
    fn startup_and_success_use_exact_deadlines_from_completion() {
        let mut clock = Clock::default();
        let mut schedule = Schedule::new(clock.0).unwrap();
        assert_eq!(
            automatic(&mut schedule, &clock),
            Decision::Wait(STARTUP_DELAY)
        );
        clock.advance(STARTUP_DELAY - Duration::from_nanos(1));
        assert_eq!(
            automatic(&mut schedule, &clock),
            Decision::Wait(Duration::from_nanos(1))
        );
        clock.advance(Duration::from_nanos(1));
        assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
        clock.advance(Duration::from_secs(12));
        schedule.complete(clock.0, CheckResult::Success).unwrap();
        clock.advance(DAY - Duration::from_secs(1));
        assert_eq!(
            automatic(&mut schedule, &clock),
            Decision::Wait(Duration::from_secs(1))
        );
        clock.advance(Duration::from_secs(1));
        assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
    }

    #[test]
    fn controlled_failures_back_off_to_cap_and_success_resets() {
        let mut clock = Clock(STARTUP_DELAY);
        let mut schedule = Schedule::new(Duration::ZERO).unwrap();
        for hours in [1, 2, 4, 8, 16, 24, 24, 24] {
            assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
            schedule
                .complete(clock.0, CheckResult::Failure { retry_after: None })
                .unwrap();
            assert_eq!(
                automatic(&mut schedule, &clock),
                Decision::Wait(HOUR * hours)
            );
            clock.advance(HOUR * hours);
        }
        assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
        schedule.complete(clock.0, CheckResult::Success).unwrap();
        clock.advance(DAY);
        assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
        schedule
            .complete(clock.0, CheckResult::Failure { retry_after: None })
            .unwrap();
        assert_eq!(automatic(&mut schedule, &clock), Decision::Wait(HOUR));
    }

    #[test]
    fn manual_refresh_bypasses_startup_cadence_and_automatic_opt_out() {
        let mut clock = Clock::default();
        let mut schedule = Schedule::new(clock.0).unwrap();
        assert_eq!(
            schedule.request(clock.0, Trigger::Automatic, false),
            Decision::Disabled
        );
        assert_eq!(
            schedule.request(clock.0, Trigger::Manual, false),
            Decision::Start
        );
        schedule.complete(clock.0, CheckResult::Success).unwrap();
        clock.advance(Duration::from_secs(1));
        assert_eq!(
            schedule.request(clock.0, Trigger::Manual, false),
            Decision::Start
        );
        schedule
            .complete(clock.0, CheckResult::Failure { retry_after: None })
            .unwrap();
        assert_eq!(
            schedule.request(clock.0, Trigger::Manual, false),
            Decision::Start
        );
    }

    #[test]
    fn either_trigger_coalesces_with_the_existing_flight() {
        for first in [Trigger::Automatic, Trigger::Manual] {
            let mut schedule = Schedule::new(Duration::ZERO).unwrap();
            assert_eq!(
                schedule.request(STARTUP_DELAY, first, true),
                Decision::Start
            );
            for trigger in [Trigger::Manual, Trigger::Automatic] {
                assert_eq!(schedule.request(DAY, trigger, true), Decision::Coalesced);
            }
            // Turning off automatic checks suppresses new automatic interest;
            // it cannot start another request or cancel an explicit manual check.
            assert_eq!(
                schedule.request(DAY, Trigger::Automatic, false),
                Decision::Disabled
            );
            assert_eq!(
                schedule.request(DAY, Trigger::Manual, false),
                Decision::Coalesced
            );
            schedule.complete(DAY, CheckResult::Success).unwrap();
            assert_eq!(
                schedule.complete(DAY, CheckResult::Success),
                Err(ScheduleError::NoRequest)
            );
        }
    }

    #[test]
    fn server_cooldown_is_a_lower_bound_for_both_triggers() {
        for guidance in [Duration::ZERO, HOUR / 2, HOUR * 3, DAY * 2] {
            let mut clock = Clock(STARTUP_DELAY);
            let mut schedule = Schedule::new(Duration::ZERO).unwrap();
            assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
            schedule
                .complete(
                    clock.0,
                    CheckResult::Failure {
                        retry_after: Some(guidance),
                    },
                )
                .unwrap();
            assert_eq!(
                automatic(&mut schedule, &clock),
                Decision::Wait(HOUR.max(guidance))
            );
            if !guidance.is_zero() {
                assert_eq!(
                    schedule.request(clock.0, Trigger::Manual, false),
                    Decision::Wait(guidance)
                );
            }
            clock.advance(HOUR.max(guidance));
            assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
        }
    }

    #[test]
    fn polls_do_not_extend_deadlines_and_sleep_time_counts() {
        let mut clock = Clock::default();
        let mut schedule = Schedule::new(clock.0).unwrap();
        for second in 0..15 {
            clock.0 = Duration::from_secs(second);
            assert_eq!(
                automatic(&mut schedule, &clock),
                Decision::Wait(Duration::from_secs(15 - second))
            );
        }
        // Model a suspend-inclusive clock jump; no OS sleep or wall-clock reads.
        clock.advance(DAY * 3);
        assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
        schedule.complete(clock.0, CheckResult::Success).unwrap();
        assert_eq!(automatic(&mut schedule, &clock), Decision::Wait(DAY));
    }

    #[test]
    fn reenabled_automatic_checks_keep_their_existing_cadence() {
        let mut clock = Clock(STARTUP_DELAY);
        let mut schedule = Schedule::new(Duration::ZERO).unwrap();
        assert_eq!(automatic(&mut schedule, &clock), Decision::Start);
        schedule.complete(clock.0, CheckResult::Success).unwrap();
        clock.advance(HOUR);
        assert_eq!(
            schedule.request(clock.0, Trigger::Automatic, false),
            Decision::Disabled
        );
        assert_eq!(automatic(&mut schedule, &clock), Decision::Wait(DAY - HOUR));
    }

    #[test]
    fn completion_requires_admission_and_overflow_does_not_partially_commit() {
        assert!(matches!(
            Schedule::new(Duration::MAX),
            Err(ScheduleError::ClockOverflow)
        ));
        let mut schedule = Schedule::new(Duration::ZERO).unwrap();
        assert_eq!(
            schedule.complete(STARTUP_DELAY, CheckResult::Success),
            Err(ScheduleError::NoRequest)
        );
        assert_eq!(
            schedule.request(STARTUP_DELAY, Trigger::Manual, true),
            Decision::Start
        );
        assert_eq!(
            schedule.complete(Duration::MAX, CheckResult::Success),
            Err(ScheduleError::ClockOverflow)
        );
        assert_eq!(
            schedule.request(STARTUP_DELAY, Trigger::Manual, true),
            Decision::Coalesced
        );
        assert_eq!(schedule.failures, 0);
        assert_eq!(schedule.next_automatic, Duration::ZERO);
        assert_eq!(
            schedule.complete(
                STARTUP_DELAY,
                CheckResult::Failure {
                    retry_after: Some(Duration::MAX),
                }
            ),
            Err(ScheduleError::ClockOverflow)
        );
        assert_eq!(schedule.failures, 0);
        schedule
            .complete(STARTUP_DELAY, CheckResult::Failure { retry_after: None })
            .unwrap();
        assert_eq!(
            schedule.request(STARTUP_DELAY, Trigger::Automatic, true),
            Decision::Wait(HOUR)
        );
    }
}

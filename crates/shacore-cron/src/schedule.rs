//! When a job fires.

use std::time::Duration;

use chrono::{DateTime, Utc};
use croner::parser::CronParser;
use croner::Cron;

/// A cron expression that could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleError(String);

impl std::fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid schedule: {}", self.0)
    }
}
impl std::error::Error for ScheduleError {}

/// When a job runs. See [`Schedule::every`] and [`Schedule::cron`].
#[derive(Debug, Clone)]
pub struct Schedule {
    kind: Kind,
    immediate: bool,
}

#[derive(Debug, Clone)]
enum Kind {
    Every(Duration),
    Cron(Box<Cron>),
}

impl Schedule {
    /// Fire every `period`, aligned to the Unix epoch (so a 5-minute
    /// period fires on :00, :05, :10…). A zero period is clamped to one
    /// millisecond.
    #[must_use]
    pub fn every(period: Duration) -> Self {
        Self {
            kind: Kind::Every(period.max(Duration::from_millis(1))),
            immediate: false,
        }
    }

    /// Fire on a cron expression, evaluated in UTC. Five fields
    /// (`min hour day month weekday`) or six with leading seconds;
    /// supports ranges, steps, lists, names and `@hourly`/`@daily` style
    /// aliases.
    ///
    /// # Errors
    /// [`ScheduleError`] if the expression is not valid.
    pub fn cron(expr: &str) -> Result<Self, ScheduleError> {
        let cron = CronParser::new()
            .parse(expr)
            .map_err(|e| ScheduleError(format!("{expr:?}: {e}")))?;
        Ok(Self {
            kind: Kind::Cron(Box::new(cron)),
            immediate: false,
        })
    }

    /// Also run once as soon as the scheduler starts, in addition to the
    /// normal ticks.
    #[must_use]
    pub fn run_on_start(mut self) -> Self {
        self.immediate = true;
        self
    }

    pub(crate) fn immediate(&self) -> bool {
        self.immediate
    }

    /// The first tick strictly after `after`.
    pub(crate) fn next_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match &self.kind {
            Kind::Every(period) => {
                let p = i64::try_from(period.as_millis()).unwrap_or(i64::MAX).max(1);
                let ms = after.timestamp_millis();
                let next = (ms.div_euclid(p) + 1).checked_mul(p)?;
                DateTime::from_timestamp_millis(next)
            }
            Kind::Cron(c) => c.find_next_occurrence(&after, false).ok(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(h: u32, m: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 11, h, m, s).unwrap()
    }

    #[test]
    fn every_aligns_to_the_epoch_grid_not_to_start_time() {
        let s = Schedule::every(Duration::from_secs(300));
        assert_eq!(s.next_after(t(10, 2, 17)), Some(t(10, 5, 0)));
        assert_eq!(
            s.next_after(t(10, 5, 0)),
            Some(t(10, 10, 0)),
            "strictly after"
        );
    }

    #[test]
    fn cron_five_field_and_six_field() {
        let daily = Schedule::cron("30 2 * * *").unwrap();
        assert_eq!(
            daily.next_after(t(2, 30, 0)),
            Some(Utc.with_ymd_and_hms(2026, 12, 12, 2, 30, 0).unwrap())
        );
        assert_eq!(daily.next_after(t(1, 0, 0)), Some(t(2, 30, 0)));
        let secs = Schedule::cron("*/15 * * * * *").unwrap();
        assert_eq!(secs.next_after(t(10, 0, 1)), Some(t(10, 0, 15)));
    }

    #[test]
    fn cron_weekday_and_alias() {
        // 2026-12-11 is a Friday; next Monday 09:00 is 2026-12-14.
        let mon = Schedule::cron("0 9 * * MON").unwrap();
        assert_eq!(
            mon.next_after(t(12, 0, 0)),
            Some(Utc.with_ymd_and_hms(2026, 12, 14, 9, 0, 0).unwrap())
        );
        let hourly = Schedule::cron("@hourly").unwrap();
        assert_eq!(hourly.next_after(t(10, 20, 0)), Some(t(11, 0, 0)));
    }

    #[test]
    fn bad_expressions_are_errors_not_panics() {
        for bad in ["", "not a cron", "61 * * * *", "* * * * * * * *"] {
            assert!(Schedule::cron(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn zero_period_is_clamped() {
        let s = Schedule::every(Duration::ZERO);
        assert!(s.next_after(t(1, 0, 0)).is_some());
    }
}

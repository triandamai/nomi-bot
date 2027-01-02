//! Works out when a workflow starts next, on the clock of this computer.

use chrono::{Datelike, TimeDelta, TimeZone};
use nomibot_core::{WorkflowEvery, WorkflowSchedule};

/// More days than any month has, so the next first day is always among them.
const DAYS_AHEAD: usize = 40;

/// The first time after `after_ms`, or nothing while the schedule is off.
pub fn next_due<Tz: TimeZone>(schedule: &WorkflowSchedule, after_ms: u64, tz: &Tz) -> Option<u64> {
    if !schedule.enabled {
        return None;
    }
    let today = tz.timestamp_millis_opt(after_ms as i64).single()?.date_naive();
    let days = today.iter_days().take(DAYS_AHEAD).filter(|day| match schedule.every {
        WorkflowEvery::Day => true,
        WorkflowEvery::Week { weekday } => {
            day.weekday().num_days_from_monday() == u32::from(weekday)
        }
        WorkflowEvery::Month => day.day() == 1,
    });
    let times = days.filter_map(|day| {
        let local = day.and_hms_opt(schedule.minute / 60, schedule.minute % 60, 0)?;
        // When clocks go forward, one hour does not exist. The same time an hour later does.
        let at = tz.from_local_datetime(&local).earliest().or_else(|| {
            let later = local + TimeDelta::hours(1);
            tz.from_local_datetime(&later).earliest()
        })?;
        u64::try_from(at.timestamp_millis()).ok()
    });
    times.into_iter().find(|at| *at > after_ms)
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;

use super::*;
use chrono::{DateTime, FixedOffset, MappedLocalTime, NaiveDate, NaiveDateTime, Offset};
use nomibot_core::WorkflowEvery::{self, Day, Month, Week};

const JAKARTA: i32 = 7 * 3600;

fn ms(text: &str) -> u64 {
    DateTime::parse_from_rfc3339(text).unwrap().timestamp_millis() as u64
}

fn next(every: WorkflowEvery, minute: u32, after: &str) -> Option<u64> {
    let schedule = WorkflowSchedule { every, minute, enabled: true };
    next_due(&schedule, ms(after), &FixedOffset::east_opt(JAKARTA).unwrap())
}

#[test]
fn a_schedule_follows_the_local_clock() {
    // 08:00 in Jakarta is 01:00 in London.
    let eight = 8 * 60;
    assert_eq!(next(Day, eight, "2027-01-02T00:59:00Z"), Some(ms("2027-01-02T01:00:00Z")));
    assert_eq!(next(Day, eight, "2027-01-02T01:00:00Z"), Some(ms("2027-01-03T01:00:00Z")));
    // 2 January 2027 is a Saturday. Monday 07:00 local is still Sunday in London.
    let monday = Week { weekday: 0 };
    assert_eq!(next(monday, 7 * 60 - 1, "2027-01-02T12:00:00Z"), Some(ms("2027-01-03T23:59:00Z")));
    assert_eq!(next(monday, eight, "2027-01-04T01:00:00Z"), Some(ms("2027-01-11T01:00:00Z")));
    assert_eq!(next(Month, eight, "2027-01-02T12:00:00Z"), Some(ms("2027-02-01T01:00:00Z")));
}

#[test]
fn a_schedule_that_is_off_has_no_next_time() {
    let off = WorkflowSchedule { every: Day, minute: 0, enabled: false };
    assert_eq!(next_due(&off, 0, &chrono::Utc), None);
}

/// Clocks go from 02:00 to 03:00 on 28 March 2027.
#[derive(Clone)]
struct Spring;

fn change() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2027, 3, 28).unwrap().and_hms_opt(1, 0, 0).unwrap()
}

impl TimeZone for Spring {
    type Offset = FixedOffset;
    fn from_offset(_: &FixedOffset) -> Self {
        Self
    }
    fn offset_from_local_date(&self, _: &NaiveDate) -> MappedLocalTime<FixedOffset> {
        unreachable!()
    }
    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> MappedLocalTime<FixedOffset> {
        let hour = chrono::TimeDelta::hours(1);
        if *local < change() + hour {
            MappedLocalTime::Single(FixedOffset::east_opt(3600).unwrap())
        } else if *local < change() + hour * 2 {
            MappedLocalTime::None
        } else {
            MappedLocalTime::Single(FixedOffset::east_opt(7200).unwrap())
        }
    }
    fn offset_from_utc_date(&self, _: &NaiveDate) -> FixedOffset {
        unreachable!()
    }
    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
        FixedOffset::east_opt(if *utc < change() { 3600 } else { 7200 }).unwrap().fix()
    }
}

#[test]
fn a_time_skipped_by_the_clock_change_still_runs_that_day() {
    let schedule = WorkflowSchedule { every: Day, minute: 150, enabled: true };
    let at = next_due(&schedule, ms("2027-03-27T12:00:00Z"), &Spring);
    assert_eq!(at, Some(ms("2027-03-28T01:30:00Z")));
}

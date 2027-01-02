use super::*;
use chrono::{DateTime, FixedOffset};

fn ms(text: &str) -> u64 {
    DateTime::parse_from_rfc3339(text).unwrap().timestamp_millis() as u64
}

fn jakarta() -> FixedOffset {
    FixedOffset::east_opt(7 * 3600).unwrap()
}

fn request(agent: &str, flavor: Option<AcpFlavor>, at: &str) -> Request {
    Request {
        agent_id: agent.into(),
        name: agent.to_uppercase(),
        acp_flavor: flavor,
        provider_id: "ollama".into(),
        at_ms: ms(at),
    }
}

fn counts(report: &UsageReport) -> Vec<(&str, u32)> {
    report.bars.iter().map(|b| (b.label.as_str(), b.count)).collect()
}

#[test]
fn a_period_begins_at_local_midnight() {
    // Monday 4 January 2027, 06:00 in Jakarta, is still Sunday in London.
    let now = ms("2027-01-03T23:00:00Z");
    let start = |period| start_of(period, now, &jakarta()).unwrap();
    assert_eq!(start(UsagePeriod::Week), ms("2027-01-03T17:00:00Z"));
    assert_eq!(start(UsagePeriod::Month), ms("2026-12-31T17:00:00Z"));
    let sunday = ms("2027-01-10T16:59:00Z");
    assert_eq!(start_of(UsagePeriod::Week, sunday, &jakarta()), Some(ms("2027-01-03T17:00:00Z")));
}

#[test]
fn a_week_has_a_bar_for_every_day() {
    let claude = Some(AcpFlavor::ClaudeCode);
    let report = report(
        UsagePeriod::Week,
        ms("2027-01-06T05:00:00Z"),
        &jakarta(),
        vec![
            request("b", claude, "2027-01-03T17:00:00Z"),
            request("a", None, "2027-01-04T16:59:00Z"),
            request("b", claude, "2027-01-04T17:00:00Z"),
        ],
    );
    assert_eq!(report.total, 3);
    assert_eq!(
        counts(&report),
        [("Mon", 2), ("Tue", 1), ("Wed", 0), ("Thu", 0), ("Fri", 0), ("Sat", 0), ("Sun", 0)]
    );
    let crew: Vec<_> = report.crew.iter().map(|m| (m.name.as_str(), m.count)).collect();
    assert_eq!(crew, [("B", 2), ("A", 1)]);
    let sources: Vec<_> = report.sources.iter().map(|s| (s.acp_flavor, s.count)).collect();
    // What an app runs does not depend on the provider kept for later.
    assert_eq!(sources, [(claude, 2), (None, 1)]);
}

#[test]
fn a_month_has_a_bar_for_every_seven_days() {
    let february = |now: &str| {
        let used = vec![request("a", None, "2027-02-07T01:00:00Z"), request("a", None, "2027-02-08T01:00:00Z")];
        report(UsagePeriod::Month, ms(now), &jakarta(), used)
    };
    // February 2027 has 28 days, so nothing is left for a fifth bar.
    assert_eq!(
        counts(&february("2027-02-10T05:00:00Z")),
        [("1–7", 1), ("8–14", 1), ("15–21", 0), ("22–28", 0)]
    );
    let january = report(UsagePeriod::Month, ms("2027-01-10T05:00:00Z"), &jakarta(), vec![]);
    assert_eq!(january.bars.last().unwrap().label, "29–31");
    let leap = report(UsagePeriod::Month, ms("2028-02-10T05:00:00Z"), &jakarta(), vec![]);
    assert_eq!(leap.bars.last().unwrap().label, "29");
}

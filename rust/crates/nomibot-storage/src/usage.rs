//! Counts how often the crew was put to work. Keeps who, what ran them, and when. Never what was
//! asked or answered.

use crate::repo::{enum_to_str, str_to_enum};
use crate::Storage;
use chrono::{Datelike, Days, Local, NaiveDate, NaiveTime, TimeDelta, TimeZone};
use nomibot_core::{
    AcpFlavor, AgentProfile, AgentRuntimeKind, CoreError, UsageBar, UsageMember, UsagePeriod,
    UsageReport, UsageSource,
};
use rusqlite::params;

struct Request {
    agent_id: String,
    name: String,
    acp_flavor: Option<AcpFlavor>,
    provider_id: String,
    at_ms: u64,
}

fn first_day(period: UsagePeriod, today: NaiveDate) -> NaiveDate {
    let passed = match period {
        UsagePeriod::Week => today.weekday().num_days_from_monday(),
        UsagePeriod::Month => today.day0(),
    };
    today - Days::new(u64::from(passed))
}

/// When a period began, on the clock of `tz`.
fn start_of<Tz: TimeZone>(period: UsagePeriod, now_ms: u64, tz: &Tz) -> Option<u64> {
    let today = tz.timestamp_millis_opt(now_ms as i64).single()?.date_naive();
    let midnight = first_day(period, today).and_time(NaiveTime::MIN);
    // Some clocks skip midnight when they go forward.
    let start = tz.from_local_datetime(&midnight).earliest().or_else(|| {
        let later = midnight + TimeDelta::hours(1);
        tz.from_local_datetime(&later).earliest()
    })?;
    u64::try_from(start.timestamp_millis()).ok()
}

fn empty_bars(period: UsagePeriod, first: NaiveDate) -> Vec<UsageBar> {
    let labels: Vec<String> = match period {
        UsagePeriod::Week => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
            .map(str::to_owned)
            .into(),
        UsagePeriod::Month => {
            let days = first.iter_days().take_while(|d| d.month() == first.month());
            let last = days.count();
            (1..=last)
                .step_by(7)
                .map(|from| match last.min(from + 6) {
                    to if to == from => from.to_string(),
                    to => format!("{from}–{to}"),
                })
                .collect()
        }
    };
    let bar = |label| UsageBar { label, count: 0 };
    labels.into_iter().map(bar).collect()
}

fn report<Tz: TimeZone>(
    period: UsagePeriod,
    now_ms: u64,
    tz: &Tz,
    requests: Vec<Request>,
) -> UsageReport {
    let day = |ms: u64| Some(tz.timestamp_millis_opt(ms as i64).single()?.date_naive());
    let Some(today) = day(now_ms) else {
        return UsageReport::default();
    };
    let first = first_day(period, today);
    let mut report = UsageReport {
        total: requests.len() as u32,
        bars: empty_bars(period, first),
        ..UsageReport::default()
    };
    for request in requests {
        let passed = day(request.at_ms).map_or(0, |day| (day - first).num_days().max(0) as usize);
        let bar = match period {
            UsagePeriod::Week => passed,
            UsagePeriod::Month => passed / 7,
        };
        if let Some(bar) = report.bars.get_mut(bar) {
            bar.count += 1;
        }
        match report.crew.iter_mut().find(|m| m.agent_id == request.agent_id) {
            Some(member) => member.count += 1,
            None => report.crew.push(UsageMember {
                agent_id: request.agent_id,
                name: request.name,
                count: 1,
            }),
        }
        let same = |s: &&mut UsageSource| match request.acp_flavor {
            None => s.acp_flavor.is_none() && s.provider_id == request.provider_id,
            flavor => s.acp_flavor == flavor,
        };
        match report.sources.iter_mut().find(same) {
            Some(source) => source.count += 1,
            None => report.sources.push(UsageSource {
                acp_flavor: request.acp_flavor,
                provider_id: request.provider_id,
                count: 1,
            }),
        }
    }
    report.crew.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    report.sources.sort_by_key(|source| std::cmp::Reverse(source.count));
    report
}

fn failed(error: rusqlite::Error) -> CoreError {
    CoreError::runtime(format!("Could not count usage: {error}"), false)
}

impl Storage {
    /// Notes that a crew member was put to work.
    pub fn record_request(&self, agent: &AgentProfile, at_ms: u64) -> Result<(), CoreError> {
        let flavor = (agent.runtime_kind == AgentRuntimeKind::AcpCli)
            .then(|| enum_to_str(&agent.acp_flavor.unwrap_or_default()));
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO usage_requests (agent_id, agent_name, acp_flavor, provider_id, at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![agent.id, agent.name, flavor, agent.provider_id, at_ms as i64],
            )
            .map_err(failed)?;
            Ok(())
        })
    }

    /// What was used since the period began, on the clock of this computer.
    pub fn usage(&self, period: UsagePeriod, now_ms: u64) -> Result<UsageReport, CoreError> {
        let from = start_of(period, now_ms, &Local).unwrap_or(now_ms);
        let requests = self.with_conn(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT u.agent_id, COALESCE(a.name, u.agent_name), u.acp_flavor,
                            u.provider_id, u.at_ms
                     FROM usage_requests u LEFT JOIN agents a ON a.id = u.agent_id
                     WHERE u.at_ms >= ?1 ORDER BY u.at_ms DESC, u.id DESC",
                )
                .map_err(failed)?;
            let rows = statement
                .query_map(params![from as i64], |row| {
                    Ok(Request {
                        agent_id: row.get(0)?,
                        name: row.get(1)?,
                        acp_flavor: row.get::<_, Option<String>>(2)?.map(|s| str_to_enum(&s)),
                        provider_id: row.get(3)?,
                        at_ms: row.get::<_, i64>(4)? as u64,
                    })
                })
                .map_err(failed)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(failed)
        })?;
        Ok(report(period, now_ms, &Local, requests))
    }
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;

//! How much the crew worked, by day, by member, and by what ran them.

use crate::profile::current_time_ms;
use crate::state::{DesktopAppState, ModelPickerProvider, NavPage};
use nomibot_core::{ProviderKind, UsagePeriod, UsageReport};

#[derive(Default)]
pub struct UsageState {
    pub period: UsagePeriod,
    pub report: UsageReport,
    /// Why the page could not load.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRow {
    pub name: &'static str,
    pub about: &'static str,
    pub count: u32,
}

/// "1 request" or "2 requests".
pub fn requests(count: u32) -> String {
    match count {
        1 => "1 request".into(),
        _ => format!("{count} requests"),
    }
}

impl DesktopAppState {
    /// Reloads the counts. Does nothing while another page is open.
    pub fn refresh_usage(&mut self) {
        if self.active_page != NavPage::Usage {
            return;
        }
        match self.engine.storage.usage(self.usage.period, current_time_ms()) {
            Ok(report) => {
                self.usage.report = report;
                self.usage.error = None;
            }
            Err(error) => self.usage.error = Some(error.user_message().to_owned()),
        }
    }

    pub fn show_usage(&mut self, period: UsagePeriod) {
        self.usage.period = period;
        self.refresh_usage();
    }

    pub fn usage_sources(&self) -> Vec<SourceRow> {
        let sources = self.usage.report.sources.iter();
        sources
            .map(|source| {
                let provider = match source.acp_flavor {
                    Some(flavor) => ModelPickerProvider::Cli(flavor),
                    None => ModelPickerProvider::of_account(&source.provider_id),
                };
                let (name, about) = match provider {
                    ModelPickerProvider::Api(ProviderKind::Ollama) => {
                        ("On this computer", "Ollama. Free, with no limit.")
                    }
                    ModelPickerProvider::Cli(_) => (provider.label(), "Your own plan"),
                    ModelPickerProvider::Api(_) => (provider.label(), "Your own API key"),
                };
                SourceRow {
                    name,
                    about,
                    count: source.count,
                }
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;

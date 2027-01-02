//! How often the crew was put to work.

use crate::AcpFlavor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsagePeriod {
    /// From Monday.
    #[default]
    Week,
    /// From the first day of the month.
    Month,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageBar {
    pub label: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageMember {
    pub agent_id: String,
    pub name: String,
    pub count: u32,
}

/// An app someone is signed in to, or a model provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageSource {
    pub acp_flavor: Option<AcpFlavor>,
    pub provider_id: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UsageReport {
    pub total: u32,
    pub bars: Vec<UsageBar>,
    /// Who worked most comes first.
    pub crew: Vec<UsageMember>,
    /// What was used most comes first.
    pub sources: Vec<UsageSource>,
}

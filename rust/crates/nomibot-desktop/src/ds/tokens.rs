use gpui::{rgba, rgb, App, Hsla, Window};
use gpui_component::{Theme, ThemeMode};
use nomibot_core::{
    AcpFlavor, AgentPhase, AgentRuntimeKind, ApprovalStatus, CustomToolKind, McpGrantPreset,
    MemoryBackendKind, PermissionLevel, ProviderKind, SubagentStatus,
};

pub const R_XS: f32 = 6.0;
pub const R_SM: f32 = 8.0;
pub const R_MD: f32 = 10.0;
pub const R_LG: f32 = 14.0;
pub const R_XL: f32 = 18.0;
pub const R_PILL: f32 = 999.0;

pub const TEXT_KPI: f32 = 24.0;
pub const TEXT_TITLE: f32 = 15.0;
/// For code and console text. A name that is not installed falls back to an ordinary font.
pub const FONT_CODE: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(target_os = "windows") {
    "Consolas"
} else {
    "monospace"
};

pub const TEXT_BODY: f32 = 14.0;
pub const TEXT_CONTROL: f32 = 13.0;
pub const TEXT_META: f32 = 12.0;

pub const SHELL_INSET: f32 = 8.0;
pub const SPINE_WIDTH: f32 = 68.0;
pub const RAIL_WIDTH: f32 = 256.0;
pub const TOPBAR_HEIGHT: f32 = 52.0;

fn linear_to_srgb(c: f32) -> f32 {
    let clamped = c.clamp(0.0, 1.0);
    if clamped <= 0.003_130_8 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    }
}

pub fn oklch(l: f32, c: f32, h_deg: f32, alpha: f32) -> Hsla {
    let h_rad = h_deg.to_radians();
    let a = c * h_rad.cos();
    let b = c * h_rad.sin();

    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_35 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;

    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;

    let r = linear_to_srgb(4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3);
    let g = linear_to_srgb(-1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_4 * s3);
    let bl = linear_to_srgb(-0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3);

    gpui::Rgba {
        r,
        g,
        b: bl,
        a: alpha.clamp(0.0, 1.0),
    }
    .into()
}

#[derive(Debug, Clone, Copy)]
pub struct NomiTokens {
    pub dark: bool,
    pub bg: Hsla,
    pub rail: Hsla,
    pub surface: Hsla,
    pub surface_2: Hsla,
    pub surface_hover: Hsla,
    pub elevated: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub input_border: Hsla,
    pub text: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    pub accent: Hsla,
    pub accent_ink: Hsla,
    pub accent_soft: Hsla,
    pub accent_text: Hsla,
    pub warn: Hsla,
    pub warn_soft: Hsla,
    pub warn_badge_bg: Hsla,
    pub warn_badge_ink: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub info: Hsla,
    pub info_soft: Hsla,
    pub violet: Hsla,
    pub violet_soft: Hsla,
    pub aura_1: Hsla,
    #[allow(dead_code)]
    pub aura_2: Hsla,
    pub aura_3: Hsla,
    pub aura_4: Hsla,
    #[allow(dead_code)]
    pub aura_5: Hsla,
    pub aura_wash: Hsla,
    #[allow(dead_code)]
    pub eye_color: Hsla,
}

impl NomiTokens {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self::dark()
        } else {
            Self::light()
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            bg: oklch(0.142, 0.006, 260.0, 1.0),
            rail: oklch(0.168, 0.007, 260.0, 1.0),
            surface: oklch(0.195, 0.008, 260.0, 1.0),
            surface_2: oklch(0.228, 0.009, 260.0, 1.0),
            surface_hover: oklch(0.252, 0.010, 260.0, 1.0),
            elevated: oklch(0.215, 0.009, 260.0, 1.0),
            border: rgba(0xFFFFFF14).into(),
            border_strong: rgba(0xFFFFFF24).into(),
            input_border: rgba(0xFFFFFF47).into(),
            text: oklch(0.955, 0.004, 260.0, 1.0),
            text_2: oklch(0.74, 0.008, 260.0, 1.0),
            text_3: oklch(0.64, 0.008, 260.0, 1.0),
            accent: oklch(0.765, 0.148, 162.0, 1.0),
            accent_ink: oklch(0.15, 0.03, 162.0, 1.0),
            accent_soft: oklch(0.765, 0.148, 162.0, 0.14),
            accent_text: oklch(0.82, 0.13, 162.0, 1.0),
            warn: oklch(0.81, 0.14, 78.0, 1.0),
            warn_soft: oklch(0.81, 0.14, 78.0, 0.14),
            warn_badge_bg: oklch(0.82, 0.155, 78.0, 1.0),
            warn_badge_ink: oklch(0.18, 0.03, 70.0, 1.0),
            danger: oklch(0.69, 0.19, 24.0, 1.0),
            danger_soft: oklch(0.69, 0.19, 24.0, 0.14),
            info: oklch(0.76, 0.12, 248.0, 1.0),
            info_soft: oklch(0.76, 0.12, 248.0, 0.14),
            violet: oklch(0.76, 0.13, 295.0, 1.0),
            violet_soft: oklch(0.76, 0.13, 295.0, 0.15),
            aura_1: oklch(0.54, 0.12, 254.0, 0.44),
            aura_2: oklch(0.58, 0.11, 206.0, 0.38),
            aura_3: oklch(0.56, 0.12, 322.0, 0.40),
            aura_4: oklch(0.60, 0.12, 154.0, 0.40),
            aura_5: oklch(0.58, 0.12, 86.0, 0.36),
            aura_wash: oklch(0.65, 0.14, 162.0, 0.11),
            eye_color: rgb(0x161616).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            bg: oklch(0.985, 0.002, 95.0, 1.0),
            rail: oklch(0.97, 0.002, 95.0, 1.0),
            surface: rgb(0xFFFFFF).into(),
            surface_2: oklch(0.954, 0.003, 95.0, 1.0),
            surface_hover: oklch(0.936, 0.004, 95.0, 1.0),
            elevated: rgb(0xFFFFFF).into(),
            border: rgba(0x00000013).into(),
            border_strong: rgba(0x00000024).into(),
            input_border: rgba(0x00000042).into(),
            text: oklch(0.175, 0.008, 260.0, 1.0),
            text_2: oklch(0.41, 0.01, 260.0, 1.0),
            text_3: oklch(0.50, 0.008, 260.0, 1.0),
            accent: oklch(0.56, 0.15, 162.0, 1.0),
            accent_ink: oklch(0.99, 0.004, 162.0, 1.0),
            accent_soft: oklch(0.56, 0.15, 162.0, 0.11),
            accent_text: oklch(0.44, 0.14, 162.0, 1.0),
            warn: oklch(0.54, 0.16, 55.0, 1.0),
            warn_soft: oklch(0.76, 0.15, 72.0, 0.18),
            warn_badge_bg: oklch(0.64, 0.185, 48.0, 1.0),
            warn_badge_ink: oklch(0.99, 0.004, 70.0, 1.0),
            danger: oklch(0.56, 0.20, 25.0, 1.0),
            danger_soft: oklch(0.58, 0.20, 25.0, 0.11),
            info: oklch(0.54, 0.15, 250.0, 1.0),
            info_soft: oklch(0.58, 0.15, 250.0, 0.11),
            violet: oklch(0.54, 0.16, 292.0, 1.0),
            violet_soft: oklch(0.58, 0.16, 292.0, 0.11),
            aura_1: oklch(0.81, 0.10, 254.0, 0.62),
            aura_2: oklch(0.87, 0.095, 206.0, 0.58),
            aura_3: oklch(0.85, 0.10, 322.0, 0.60),
            aura_4: oklch(0.89, 0.10, 150.0, 0.60),
            aura_5: oklch(0.87, 0.11, 86.0, 0.56),
            aura_wash: oklch(0.84, 0.10, 162.0, 0.16),
            eye_color: rgb(0x161616).into(),
        }
    }
}

pub fn apply_nomi_theme(dark: bool, window: Option<&mut Window>, cx: &mut App) {
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, window, cx);

    let t = NomiTokens::for_mode(dark);
    let colors = &mut Theme::global_mut(cx).colors;
    colors.background = t.bg;
    colors.foreground = t.text;
    colors.sidebar = t.rail;
    colors.sidebar_border = t.border;
    colors.sidebar_foreground = t.text;
    colors.sidebar_accent = t.surface;
    colors.sidebar_accent_foreground = t.text;
    colors.title_bar = t.rail;
    colors.title_bar_border = t.border;
    colors.border = t.border_strong;
    colors.input = t.input_border;
    colors.muted = t.surface_2;
    colors.muted_foreground = t.text_3;
    colors.primary = t.accent;
    colors.primary_hover = Hsla {
        l: (t.accent.l + if dark { 0.04 } else { -0.04 }).clamp(0.0, 1.0),
        ..t.accent
    };
    colors.primary_active = t.accent;
    colors.primary_foreground = t.accent_ink;
    colors.secondary = t.surface;
    colors.secondary_hover = t.surface_hover;
    colors.secondary_active = t.surface_2;
    colors.secondary_foreground = t.text;
    colors.list = t.bg;
    colors.list_hover = t.surface_hover;
    colors.list_active = t.surface;
    colors.list_active_border = t.border_strong;
    colors.popover = t.elevated;
    colors.popover_foreground = t.text;
    colors.ring = t.accent;
    colors.accent = t.accent_soft;
    colors.accent_foreground = t.text;
    colors.danger = t.danger;
    colors.danger_foreground = rgb(0xFFFFFF).into();
    colors.success = t.accent;
    colors.warning = t.warn;
    colors.info = t.info;
    colors.scrollbar = rgba(0x00000000).into();
    colors.scrollbar_thumb = t.border_strong;
    colors.scrollbar_thumb_hover = t.text_3;
    colors.switch = t.surface_2;
    colors.switch_thumb = if dark {
        rgb(0xF5F5F7).into()
    } else {
        rgb(0xFFFFFF).into()
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CrewId {
    Nomi,
    Koda,
    Dana,
    Kala,
    Rena,
    Tara,
    Maya,
    Raga,
    Personality,
    Supervisor,
    Iris,
    Sora,
}

impl CrewId {
    pub const ALL: &'static [CrewId] = &[
        CrewId::Nomi,
        CrewId::Koda,
        CrewId::Dana,
        CrewId::Kala,
        CrewId::Rena,
        CrewId::Tara,
        CrewId::Maya,
        CrewId::Raga,
        CrewId::Personality,
        CrewId::Supervisor,
        CrewId::Iris,
        CrewId::Sora,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            CrewId::Nomi => "nomi",
            CrewId::Koda => "koda",
            CrewId::Dana => "dana",
            CrewId::Kala => "kala",
            CrewId::Rena => "rena",
            CrewId::Tara => "tara",
            CrewId::Maya => "maya",
            CrewId::Raga => "raga",
            CrewId::Personality => "personality",
            CrewId::Supervisor => "supervisor",
            CrewId::Iris => "iris",
            CrewId::Sora => "sora",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            CrewId::Nomi => "Nomi",
            CrewId::Koda => "Koda",
            CrewId::Dana => "Dana",
            CrewId::Kala => "Kala",
            CrewId::Rena => "Rena",
            CrewId::Tara => "Tara",
            CrewId::Maya => "Maya",
            CrewId::Raga => "Raga",
            CrewId::Personality => "Personality",
            CrewId::Supervisor => "Supervisor",
            CrewId::Iris => "Iris",
            CrewId::Sora => "Sora",
        }
    }

    pub fn role_hint(self) -> &'static str {
        match self {
            CrewId::Nomi => "Team lead",
            CrewId::Koda => "Builder",
            CrewId::Dana => "Finance",
            CrewId::Kala => "Schedule",
            CrewId::Rena => "Research",
            CrewId::Tara => "Support",
            CrewId::Maya => "Writer",
            CrewId::Raga => "Ops",
            CrewId::Personality => "Voice",
            CrewId::Supervisor => "Reviewer",
            CrewId::Iris => "Vision",
            CrewId::Sora => "Design",
        }
    }

    pub fn hex_color(self) -> &'static str {
        crate::ds::shapes::crew_look(self).tone.body_hex()
    }

    pub fn color(self) -> Hsla {
        crate::ds::shapes::crew_look(self).tone.body_color()
    }

    pub fn from_agent(id: &str, seed: &str) -> Self {
        let hay = format!("{} {}", id.to_lowercase(), seed.to_lowercase());
        if hay.contains("nomi") || hay.contains("atlas") || hay.contains("lead") {
            CrewId::Nomi
        } else if hay.contains("koda") || hay.contains("coder") || hay.contains("build") || hay.contains("claude") || hay.contains("codex") {
            CrewId::Koda
        } else if hay.contains("dana") || hay.contains("finance") {
            CrewId::Dana
        } else if hay.contains("kala") || hay.contains("scout") || hay.contains("schedule") {
            CrewId::Kala
        } else if hay.contains("rena") || hay.contains("research") {
            CrewId::Rena
        } else if hay.contains("sora") || hay.contains("design") {
            CrewId::Sora
        } else if hay.contains("tara") {
            CrewId::Tara
        } else if hay.contains("maya") || hay.contains("write") {
            CrewId::Maya
        } else if hay.contains("raga") || hay.contains("ops") {
            CrewId::Raga
        } else if hay.contains("iris") {
            CrewId::Iris
        } else if hay.contains("supervisor") || hay.contains("review") {
            CrewId::Supervisor
        } else if hay.contains("personality") {
            CrewId::Personality
        } else {
            let hash = id
                .bytes()
                .chain(seed.bytes())
                .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
            Self::ALL[hash % Self::ALL.len()]
        }
    }
}

#[allow(dead_code)]
pub fn phase_color(phase: AgentPhase, t: &NomiTokens) -> Hsla {
    match phase {
        AgentPhase::Idle => t.accent,
        AgentPhase::Thinking | AgentPhase::WritingReply | AgentPhase::Compacting => t.info,
        AgentPhase::CallingTool | AgentPhase::Retrying => t.warn,
        AgentPhase::WaitingApproval | AgentPhase::WaitingAnswer => t.warn_badge_bg,
        AgentPhase::Stopped => t.text_3,
        AgentPhase::Failed => t.danger,
    }
}

pub fn phase_label(phase: AgentPhase) -> &'static str {
    match phase {
        AgentPhase::Idle => "Ready",
        AgentPhase::Thinking => "Thinking",
        AgentPhase::CallingTool => "Using tool",
        AgentPhase::WritingReply => "Replying",
        AgentPhase::WaitingApproval => "Needs you",
        AgentPhase::WaitingAnswer => "Needs input",
        AgentPhase::Retrying => "Retrying",
        AgentPhase::Compacting => "Compacting",
        AgentPhase::Stopped => "Paused",
        AgentPhase::Failed => "Needs attention",
    }
}

pub fn runtime_label(kind: AgentRuntimeKind, flavor: Option<AcpFlavor>) -> &'static str {
    match kind {
        AgentRuntimeKind::Native => "Native",
        AgentRuntimeKind::AcpCli => match flavor.unwrap_or(AcpFlavor::Generic) {
            AcpFlavor::ClaudeCode => "Claude Code",
            AcpFlavor::Codex => "Codex CLI",
            AcpFlavor::GeminiCli => "Gemini CLI",
            AcpFlavor::OpenCode => "OpenCode",
            AcpFlavor::Cursor => "Cursor CLI",
            AcpFlavor::Cline => "Cline CLI",
            AcpFlavor::Grok => "Grok Build",
            AcpFlavor::Antigravity => "Antigravity",
            AcpFlavor::Muse => "Muse",
            AcpFlavor::Pi => "Pi",
            AcpFlavor::Generic => "External ACP",
        },
    }
}

pub fn permission_label(level: PermissionLevel) -> &'static str {
    match level {
        PermissionLevel::FullAccess => "Full access",
        PermissionLevel::Confined => "Workspace only",
        PermissionLevel::Ask => "Ask before acting",
    }
}

pub fn tool_kind_label(kind: CustomToolKind) -> &'static str {
    match kind {
        CustomToolKind::Http => "HTTP",
        CustomToolKind::Wasm => "WASM",
        CustomToolKind::Script => "Script",
    }
}

pub fn provider_kind_label(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenAiCompatible => "OpenAI Compatible",
        ProviderKind::Anthropic => "Anthropic",
        ProviderKind::Gemini => "Gemini",
        ProviderKind::Ollama => "Ollama Local",
        ProviderKind::DeepSeek => "DeepSeek",
        ProviderKind::OpenRouter => "OpenRouter",
        ProviderKind::Fake => "Built-in Test",
    }
}

pub fn approval_status_label(status: ApprovalStatus) -> &'static str {
    match status {
        ApprovalStatus::Pending => "Waiting for your OK",
        ApprovalStatus::Accepted => "Approved",
        ApprovalStatus::Declined => "Declined",
        ApprovalStatus::Expired => "Expired",
    }
}

pub fn subagent_status_label(status: SubagentStatus) -> &'static str {
    match status {
        SubagentStatus::Running => "Working",
        SubagentStatus::Completed => "Done",
        SubagentStatus::Failed => "Needs attention",
        SubagentStatus::Cancelled => "Cancelled",
    }
}

pub fn grant_preset_label(preset: McpGrantPreset) -> &'static str {
    match preset {
        McpGrantPreset::ReadOnly => "Read only",
        McpGrantPreset::RequestWork => "Can request work",
        McpGrantPreset::ManageSelected => "Manage selected",
    }
}

pub fn memory_backend_label(kind: MemoryBackendKind) -> &'static str {
    match kind {
        MemoryBackendKind::LocalSqlite => "Local SQLite",
        MemoryBackendKind::MarkdownVault => "Markdown Vault",
        MemoryBackendKind::McpAdapter => "MCP Adapter",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklch_converts_neutrals_and_emerald_accurately() {
        let dark_bg = oklch(0.142, 0.006, 260.0, 1.0);
        let light_bg = oklch(0.985, 0.002, 95.0, 1.0);
        let emerald = oklch(0.765, 0.148, 162.0, 1.0);

        assert!(dark_bg.l < 0.15);
        assert!(light_bg.l > 0.94);
        assert!(emerald.s > 0.4);
        assert!((emerald.h - 0.42).abs() < 0.08);
    }

    #[test]
    fn dark_and_light_tokens_have_distinct_surfaces_and_strong_contrast() {
        let d = NomiTokens::dark();
        let l = NomiTokens::light();
        assert_ne!(d.bg, l.bg);
        assert_ne!(d.bg, d.rail);
        assert_ne!(d.surface, d.bg);
        assert!((d.text.l - d.bg.l).abs() > 0.75);
        assert!((l.bg.l - l.text.l).abs() > 0.75);
    }

    #[test]
    fn crew_ids_have_unique_slugs_valid_hex_and_mappings() {
        assert_eq!(CrewId::ALL.len(), 12);
        for crew in CrewId::ALL {
            assert!(crew.hex_color().starts_with('#'));
            assert_eq!(crew.hex_color().len(), 7);
        }
        assert_eq!(CrewId::from_agent("atlas", "atlas"), CrewId::Nomi);
        assert_eq!(CrewId::from_agent("scout", "scout"), CrewId::Kala);
        assert_eq!(CrewId::from_agent("coder", "koda"), CrewId::Koda);
        assert_eq!(CrewId::from_agent("claude-acp", "claude"), CrewId::Koda);
    }

    #[test]
    fn human_formatters_never_leak_raw_enum_names() {
        assert_eq!(phase_label(AgentPhase::WaitingApproval), "Needs you");
        assert_eq!(phase_label(AgentPhase::Stopped), "Paused");
        assert_eq!(runtime_label(AgentRuntimeKind::AcpCli, Some(AcpFlavor::ClaudeCode)), "Claude Code");
        assert_eq!(permission_label(PermissionLevel::Confined), "Workspace only");
        assert_eq!(approval_status_label(ApprovalStatus::Pending), "Waiting for your OK");
        assert_eq!(grant_preset_label(McpGrantPreset::RequestWork), "Can request work");
        assert_eq!(memory_backend_label(MemoryBackendKind::LocalSqlite), "Local SQLite");
    }

    fn luminance(color: Hsla) -> f32 {
        let c = gpui::Rgba::from(color);
        let linear = |v: f32| {
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    #[test]
    fn every_text_color_is_readable_on_every_surface() {
        for t in [NomiTokens::dark(), NomiTokens::light()] {
            for text in [t.text, t.text_2, t.text_3] {
                for surface in [t.bg, t.rail, t.surface, t.surface_2, t.surface_hover, t.elevated] {
                    let (a, b) = (luminance(text), luminance(surface));
                    let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                    assert!(ratio >= 4.5, "{ratio:.2} in dark={}", t.dark);
                }
            }
        }
    }
}

use crate::error::CoreError;
use crate::model::{McpServerConfig, RoutineSpec};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

pub const MAX_NAME_CHARS: usize = 64;
pub const MIN_SKILL_DESC_CHARS: usize = 10;
pub const MAX_SKILL_DESC_CHARS: usize = 1024;
pub const MAX_SKILL_BYTES: usize = 32_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CustomToolKind {
    #[default]
    Http,
    Wasm,
    Script,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomToolManifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: CustomToolKind,
    pub input_schema: Value,
    #[serde(default = "default_true")]
    pub read_only: bool,
    #[serde(default)]
    pub destructive: bool,
    // Tier 1: HTTP
    pub method: Option<String>,
    pub url_template: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    pub body_template: Option<String>,
    pub output_pointer: Option<String>,
    // Tier 2: WASM
    pub wasm_path: Option<String>,
    pub wasm_export: Option<String>,
    // Tier 3: Script (desktop only)
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRef {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginBundleManifest {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default)]
    pub tools: Vec<CustomToolManifest>,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerConfig>,
    #[serde(default)]
    pub skills: Vec<SkillBundleEntry>,
    #[serde(default)]
    pub routines: Vec<RoutineSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillBundleEntry {
    pub slug: String,
    pub skill_md: String,
    #[serde(default)]
    pub references: Vec<SkillRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTemplate {
    pub id: String,
    pub name: String,
    pub title: String,
    pub avatar_seed: String,
    pub accent_color: String,
    pub system_soul: String,
    #[serde(default)]
    pub skills: Vec<SkillBundleEntry>,
    #[serde(default)]
    pub routine_names: Vec<String>,
}

pub fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.chars().count() <= MAX_NAME_CHARS
        && slug.starts_with(|c: char| c.is_ascii_lowercase())
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub fn validate_custom_tool(manifest: &CustomToolManifest) -> Result<(), CoreError> {
    if !is_valid_slug(&manifest.name) {
        return Err(CoreError::validation(
            Some("name"),
            "Tool name must be 1-64 lowercase letters, digits, '-' or '_', starting with a letter.",
        ));
    }
    if manifest.description.trim().is_empty() {
        return Err(CoreError::validation(
            Some("description"),
            "Tool description is required.",
        ));
    }
    match manifest.kind {
        CustomToolKind::Http => {
            let url = manifest.url_template.as_deref().unwrap_or("").trim();
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err(CoreError::validation(
                    Some("url_template"),
                    "HTTP tool requires an http:// or https:// URL template.",
                ));
            }
        }
        CustomToolKind::Wasm => {
            if manifest
                .wasm_path
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty()
            {
                return Err(CoreError::validation(
                    Some("wasm_path"),
                    "WASM tool requires a module path.",
                ));
            }
        }
        CustomToolKind::Script => {
            if manifest.command.as_deref().unwrap_or("").trim().is_empty() {
                return Err(CoreError::validation(
                    Some("command"),
                    "Script tool requires an executable command.",
                ));
            }
        }
    }
    Ok(())
}

pub fn validate_plugin_bundle(bundle: &PluginBundleManifest) -> Result<(), CoreError> {
    if !is_valid_slug(&bundle.slug) {
        return Err(CoreError::validation(
            Some("slug"),
            "Plugin slug must be 1-64 lowercase letters, digits, '-' or '_'.",
        ));
    }
    if bundle.name.trim().is_empty() || bundle.version.trim().is_empty() {
        return Err(CoreError::validation(
            Some("name"),
            "Plugin name and version are required.",
        ));
    }
    for tool in &bundle.tools {
        validate_custom_tool(tool)?;
    }
    for skill in &bundle.skills {
        if !is_valid_slug(&skill.slug) {
            return Err(CoreError::validation(
                Some("skills.slug"),
                format!("Invalid skill slug '{}'.", skill.slug),
            ));
        }
        if skill.skill_md.len() > MAX_SKILL_BYTES {
            return Err(CoreError::validation(
                Some("skills.skill_md"),
                format!("Skill '{}' exceeds {} bytes.", skill.slug, MAX_SKILL_BYTES),
            ));
        }
    }
    Ok(())
}

/// Scans text for common accidental secret patterns before publishing templates or skills.
pub fn contains_probable_secret(text: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "sk-",
        "sk-ant-",
        "ghp_",
        "gho_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "AIza",
        "AKIA",
    ];
    for token in
        text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '=' | ',' | ';' | ')'))
    {
        if PREFIXES
            .iter()
            .any(|p| token.starts_with(p) && token.len() >= p.len() + 16)
        {
            return true;
        }
    }
    false
}

pub fn mask_secrets_in_text(text: &str) -> String {
    let mut out = text.to_owned();
    for needle in [
        "sk-ant-",
        "sk-",
        "ghp_",
        "gho_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "AIza",
        "AKIA",
    ] {
        let mut search_from = 0;
        while let Some(rel) = out[search_from..].find(needle) {
            let start = search_from + rel;
            let end = out[start..]
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | '&' | ',' | ';' | ')')
                })
                .map(|off| start + off)
                .unwrap_or(out.len());
            if end - start >= needle.len() + 12 {
                out.replace_range(start..end, "[REDACTED]");
                search_from = start + "[REDACTED]".len();
            } else {
                search_from = end;
            }
        }
    }
    out
}

pub fn parse_deep_link(uri: &str) -> Option<DeepLink> {
    let rest = uri.trim().strip_prefix("nomibot://")?;
    let (kind, target) = rest.split_once('/')?;
    let slug = target.split(['?', '#']).next()?.trim();
    if slug.is_empty() {
        return None;
    }
    match kind {
        "plugins" if is_valid_slug(slug) => Some(DeepLink::Plugin {
            slug: slug.to_owned(),
        }),
        "agents" => Some(DeepLink::AgentTemplate {
            id: slug.to_owned(),
        }),
        "join" => Some(DeepLink::PairHost {
            token: slug.to_owned(),
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeepLink {
    Plugin { slug: String },
    AgentTemplate { id: String },
    PairHost { token: String },
}

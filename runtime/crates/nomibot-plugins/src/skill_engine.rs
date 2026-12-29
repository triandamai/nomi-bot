use nomibot_core::{
    contains_probable_secret, is_valid_slug, plugin_manifest::MAX_SKILL_BYTES, CoreError, SkillRef,
    SkillView,
};
use nomibot_storage::Storage;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillFrontmatter {
    pub name: String,
    pub description: String,
    pub version: Option<String>,
}

/// Parses YAML-like frontmatter from a `SKILL.md` file, auto-quoting plain colons if needed.
pub fn parse_skill_frontmatter(raw: &str) -> Option<(SkillFrontmatter, String)> {
    let cleaned = raw.strip_prefix('\u{feff}').unwrap_or(raw).replace("\r\n", "\n");
    let rest = cleaned.strip_prefix("---\n")?;
    let end = rest.find("\n---\n")?;
    let block = &rest[..end];
    let body = rest[end + 5..].trim().to_owned();
    let mut fm = SkillFrontmatter::default();
    for line in block.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        let val = v.trim();
        let unquoted = val
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .map(str::to_owned)
            .or_else(|| val.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')).map(str::to_owned))
            .unwrap_or_else(|| val.to_owned());
        match k.trim() {
            "name" => fm.name = unquoted,
            "description" => fm.description = unquoted,
            "version" => fm.version = Some(unquoted),
            _ => {}
        }
    }
    Some((fm, body))
}

pub struct SkillEngine {
    storage: Storage,
    global_roots: Vec<PathBuf>,
}

impl SkillEngine {
    pub fn new(storage: Storage, global_roots: Vec<PathBuf>) -> Self {
        Self { storage, global_roots }
    }

    pub fn default_with_home(storage: Storage) -> Self {
        let mut roots = Vec::new();
        if let Ok(home) = std::env::var("HOME") {
            let hp = PathBuf::from(home);
            roots.push(hp.join(".agents/skills"));
            roots.push(hp.join(".nomibot/skills"));
        }
        Self::new(storage, roots)
    }

    pub fn install_local_skill(
        &self,
        slug: &str,
        skill_md: &str,
        references: &[SkillRef],
        agent_id: Option<&str>,
    ) -> Result<(), CoreError> {
        if !is_valid_slug(slug) {
            return Err(CoreError::validation(Some("slug"), "Invalid skill slug."));
        }
        if skill_md.len() > MAX_SKILL_BYTES {
            return Err(CoreError::validation(Some("skill_md"), "SKILL.md exceeds size limit."));
        }
        if contains_probable_secret(skill_md) {
            return Err(CoreError::validation(
                Some("skill_md"),
                "Skill appears to contain a secret key. Remove it before saving.",
            ));
        }
        let source = if agent_id.is_some() { "local:agent" } else { "local:library" };
        self.storage.upsert_skill(slug, agent_id, source, skill_md, references, true)
    }

    pub fn list_skills(&self, agent_id: Option<&str>, workspace_dir: Option<&Path>) -> Vec<SkillView> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();

        // 1. SQLite library / installed plugin skills
        if let Ok(stored) = self.storage.list_stored_skills() {
            for (slug, row_agent, source_root, md, refs, enabled) in stored {
                if let Some(target_agent) = agent_id {
                    if row_agent.is_some() && row_agent.as_deref() != Some(target_agent) {
                        continue;
                    }
                }
                let fm = parse_skill_frontmatter(&md).map(|(f, _)| f);
                let name = fm.as_ref().map(|f| f.name.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| slug.clone());
                let desc = fm.as_ref().map(|f| f.description.clone()).unwrap_or_default();
                let problem = if fm.is_none() {
                    Some("Missing --- frontmatter block.".to_owned())
                } else {
                    None
                };
                seen.insert(slug.clone());
                out.push(SkillView {
                    slug,
                    name,
                    description: desc,
                    source_root,
                    enabled,
                    version: fm.and_then(|f| f.version),
                    agent_id: row_agent,
                    references_count: refs.len() as u32,
                    problem,
                });
            }
        }

        // 2. Workspace folders (.agents/skills, .claude/skills)
        if let Some(ws) = workspace_dir {
            for sub in [".agents/skills", ".claude/skills"] {
                self.scan_dir(&ws.join(sub), sub, &mut seen, &mut out);
            }
        }

        // 3. Global user roots (~/.agents/skills, ~/.nomibot/skills)
        for root in &self.global_roots {
            let label = root.to_string_lossy().to_string();
            self.scan_dir(root, &label, &mut seen, &mut out);
        }

        out
    }

    fn scan_dir(&self, dir: &Path, source_label: &str, seen: &mut HashSet<String>, out: &mut Vec<SkillView>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let slug = entry.file_name().to_string_lossy().to_string();
            if seen.contains(&slug) {
                continue;
            }
            let skill_file = path.join("SKILL.md");
            let Ok(md) = std::fs::read_to_string(&skill_file) else { continue };
            let fm = parse_skill_frontmatter(&md).map(|(f, _)| f);
            let name = fm.as_ref().map(|f| f.name.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| slug.clone());
            let description = fm.as_ref().map(|f| f.description.clone()).unwrap_or_default();
            let problem = if fm.is_none() {
                Some("SKILL.md is missing frontmatter.".to_owned())
            } else {
                None
            };
            seen.insert(slug.clone());
            out.push(SkillView {
                slug,
                name,
                description,
                source_root: source_label.to_owned(),
                enabled: true,
                version: fm.and_then(|f| f.version),
                agent_id: None,
                references_count: 0,
                problem,
            });
        }
    }

    pub fn read_skill(&self, slug: &str, agent_id: Option<&str>, workspace_dir: Option<&Path>) -> Option<String> {
        if let Ok(stored) = self.storage.list_stored_skills() {
            if let Some((_, _, _, md, _, enabled)) = stored
                .iter()
                .find(|(s, a, _, _, _, _)| s == slug && (a.as_deref() == agent_id || a.is_none()))
            {
                if *enabled {
                    return Some(md.clone());
                }
            }
        }
        if let Some(ws) = workspace_dir {
            for sub in [".agents/skills", ".claude/skills"] {
                let p = ws.join(sub).join(slug).join("SKILL.md");
                if let Ok(md) = std::fs::read_to_string(p) {
                    return Some(md);
                }
            }
        }
        for root in &self.global_roots {
            let p = root.join(slug).join("SKILL.md");
            if let Ok(md) = std::fs::read_to_string(p) {
                return Some(md);
            }
        }
        None
    }

    pub fn build_index_block(&self, agent_id: Option<&str>, workspace_dir: Option<&Path>) -> Option<String> {
        let lines: Vec<String> = self
            .list_skills(agent_id, workspace_dir)
            .into_iter()
            .filter(|s| s.enabled && s.problem.is_none())
            .take(50)
            .map(|s| {
                let desc: String = s.description.chars().take(150).collect();
                format!("- {}: {desc}", s.slug)
            })
            .collect();
        if lines.is_empty() {
            None
        } else {
            Some(format!(
                "Available skills (call `read_skill` with the slug to load full instructions):\n{}",
                lines.join("\n")
            ))
        }
    }
}

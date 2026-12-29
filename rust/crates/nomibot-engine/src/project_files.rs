//! Looking at the files in a project's folder.

use crate::NomiBotEngine;
use nomibot_core::*;
use nomibot_plugins::resolve_safe_path;
use std::io::Read;
use std::path::Path;

/// Downloaded or generated, and far too many to read.
const SKIPPED: [&str; 4] = ["node_modules", "target", "__pycache__", "venv"];
const MAX_DEPTH: usize = 12;

/// Hidden files can hold passwords and settings.
fn is_shown(name: &str) -> bool {
    !name.starts_with('.') && !SKIPPED.contains(&name)
}

/// Lists folders before files, by name. Links are left out, because they can lead elsewhere.
fn walk(folder: &Path, prefix: &str, depth: usize, found: &mut ProjectFilesSnapshot) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut entries: Vec<(bool, String)> = entries
        .flatten()
        .take(MAX_PROJECT_FILES * 2)
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            let name = entry.file_name().into_string().ok()?;
            (is_shown(&name) && (kind.is_dir() || kind.is_file())).then(|| (kind.is_file(), name))
        })
        .collect();
    entries.sort();
    for (is_file, name) in entries {
        if found.files.len() >= MAX_PROJECT_FILES {
            found.truncated = true;
            return;
        }
        if is_file {
            found.files.push(format!("{prefix}{name}"));
        } else if depth < MAX_DEPTH {
            walk(
                &folder.join(&name),
                &format!("{prefix}{name}/"),
                depth + 1,
                found,
            );
        } else {
            found.truncated = true;
        }
    }
}

impl NomiBotEngine {
    pub(crate) fn project_files(
        &self,
        project_id: &str,
    ) -> Result<ProjectFilesSnapshot, CoreError> {
        let mut found = ProjectFilesSnapshot::default();
        if let Some(folder) = self.project_folder(project_id)? {
            walk(&folder, "", 0, &mut found);
        }
        Ok(found)
    }

    pub(crate) fn project_file(
        &self,
        project_id: &str,
        path: &str,
    ) -> Result<ProjectFileSnapshot, CoreError> {
        let missing = || CoreError::not_found("file", path, "That file could not be opened.");
        let folder = self.project_folder(project_id)?.ok_or_else(missing)?;
        let shown = Path::new(path)
            .components()
            .all(|part| is_shown(&part.as_os_str().to_string_lossy()));
        if !shown {
            return Err(missing());
        }
        let full = resolve_safe_path(&folder, path, true).map_err(|_| missing())?;
        // Only regular files: reading a pipe or a device could wait forever.
        if !full.is_file() {
            return Err(missing());
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&full)
            .and_then(|file| {
                file.take(MAX_PROJECT_FILE_CHARS as u64 + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(|_| missing())?;
        let truncated = bytes.len() > MAX_PROJECT_FILE_CHARS;
        bytes.truncate(MAX_PROJECT_FILE_CHARS);
        let text = match std::str::from_utf8(&bytes) {
            Ok(text) => Some(text.to_owned()),
            // The cut may have split the last character.
            Err(error) if truncated && error.valid_up_to() + 4 > bytes.len() => {
                Some(String::from_utf8_lossy(&bytes[..error.valid_up_to()]).into_owned())
            }
            Err(_) => None,
        };
        Ok(ProjectFileSnapshot {
            path: path.to_owned(),
            text: text.filter(|text| !text.contains('\0')),
            truncated,
        })
    }
}

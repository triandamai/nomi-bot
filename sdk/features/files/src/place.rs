//! Where a file is on this device: `<workspace>/<file>/file/<its name>`, with `preview.jpg` beside it.

use std::fs;
use std::path::{Path, PathBuf};

use foundation_engine::{Context, Result, SdkError};
use foundation_proto::files::StoredFile;

use crate::names::on_disk;

pub struct Place {
    folder: PathBuf,
    name: String,
}

/// Ids become names of folders, so they must not lead anywhere else.
fn is_id(text: &str) -> bool {
    text.len() == 36 && text.bytes().all(|letter| letter.is_ascii_hexdigit() || letter == b'-')
}

impl Place {
    pub fn of(ctx: &Context, file: &StoredFile) -> Result<Self> {
        if !is_id(&file.id) || !is_id(&file.workspace_id) {
            return Err(SdkError::new("invalid_request"));
        }
        Ok(Self {
            folder: ctx.files(&file.workspace_id).join(&file.id),
            name: on_disk(&file.name),
        })
    }

    pub fn file(&self) -> PathBuf {
        self.folder.join("file").join(&self.name)
    }

    pub fn preview(&self) -> PathBuf {
        self.folder.join("preview.jpg")
    }

    pub fn prepare(&self) -> Result<()> {
        Ok(fs::create_dir_all(self.folder.join("file"))?)
    }

    /// Copies a file here, or moves it.
    pub fn put(&self, from: &Path, take: bool) -> Result<()> {
        self.prepare()?;
        let to = self.file();
        if take && fs::rename(from, &to).is_ok() {
            return Ok(());
        }
        fs::copy(from, &to)?;
        if take {
            let _ = fs::remove_file(from);
        }
        Ok(())
    }

    /// The preview stays: it's small, and lists need it.
    pub fn drop_file(&self) {
        remove(&self.folder.join("file"));
    }

    pub fn drop_all(&self) {
        remove(&self.folder);
    }
}

pub fn remove(folder: &Path) {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!(%error, "a file couldn't be erased");
        }
        _ => {}
    }
}

/// The folders of files on this device, with the ids they belong to.
pub fn all(ctx: &Context) -> Vec<(String, PathBuf)> {
    let inside = |folder: &Path| -> Vec<PathBuf> {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).collect()
    };
    let files = inside(ctx.all_files())
        .into_iter()
        .flat_map(|workspace| inside(&workspace));
    files
        .filter_map(|folder| Some((folder.file_name()?.to_str()?.to_owned(), folder)))
        .collect()
}

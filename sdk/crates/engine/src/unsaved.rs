use std::sync::Arc;

use crate::Result;
use crate::store::{self, Store};

/// What someone is still working on, such as the text of an open note. It's never sent, survives a
/// crash, and is erased with its workspace. What the bytes mean is up to the service.
pub struct Unsaved<'a> {
    pub(crate) store: &'a Arc<Store>,
    pub(crate) service: &'static str,
}

impl Unsaved<'_> {
    pub fn read(&self, id: &str) -> Result<Option<Vec<u8>>> {
        self.store.read(|db| store::unsaved(db, self.service, id))
    }

    pub fn write(&self, id: &str, workspace_id: &str, data: &[u8]) -> Result<()> {
        self.store
            .write(|tx| store::set_unsaved(tx, self.service, id, workspace_id, data))
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        self.store.write(|tx| store::remove_unsaved(tx, self.service, id))
    }

    pub fn ids(&self) -> Result<Vec<String>> {
        self.store.read(|db| store::unsaved_ids(db, self.service))
    }
}

use std::marker::PhantomData;

use prost::Message;

use crate::feature::Context;
use crate::{Result, SdkError, store};

/// Says which message a feature stores on the device, and where its id and version are.
pub trait Stored {
    type Record: Message + Default;

    /// The feature's name.
    const FEATURE: &'static str;

    fn id(record: &Self::Record) -> &str;
    fn workspace_id(record: &Self::Record) -> &str;
    fn version(record: &Self::Record) -> i64;
    fn set_version(record: &mut Self::Record, version: i64);
}

/// Reads and changes one feature's records. Each change is shown at once and sent when possible.
pub struct Records<'a, S> {
    ctx: &'a Context,
    record: PhantomData<fn() -> S>,
}

impl<'a, S: Stored> Records<'a, S> {
    pub(crate) fn new(ctx: &'a Context) -> Self {
        Self {
            ctx,
            record: PhantomData,
        }
    }

    fn read(version: i64, data: &[u8]) -> Result<S::Record> {
        let mut record = S::Record::decode(data)?;
        S::set_version(&mut record, version);
        Ok(record)
    }

    /// In the order they were made.
    pub fn list(&self, workspace_id: &str) -> Result<Vec<S::Record>> {
        let rows = self.ctx.store.read(|db| store::list(db, S::FEATURE, workspace_id))?;
        rows.iter().map(|(version, data)| Self::read(*version, data)).collect()
    }

    pub fn find(&self, id: &str) -> Result<Option<S::Record>> {
        let row = self.ctx.store.read(|db| store::find(db, S::FEATURE, id))?;
        let Some((version, data)) = row.and_then(|row| Some((row.version, row.local?))) else {
            return Ok(None);
        };
        Self::read(version, &data).map(Some)
    }

    /// `request` is what the server gets.
    pub fn create(&self, record: S::Record, method: &str, request: &impl Message) -> Result<S::Record> {
        self.ctx.store.write(|tx| {
            if store::find(tx, S::FEATURE, S::id(&record))?.is_some() {
                return Err(SdkError::new("id_taken"));
            }
            let (id, workspace) = (S::id(&record), S::workspace_id(&record));
            store::set_local(tx, S::FEATURE, id, workspace, Some(&record.encode_to_vec()))?;
            store::queue(
                tx,
                self.ctx.command_id,
                S::FEATURE,
                method,
                workspace,
                id,
                &request.encode_to_vec(),
            )
        })?;
        self.ctx.inner.wrote(S::FEATURE);
        Ok(record)
    }

    /// `base_version` is the version the person was looking at. `request` gets the one to send.
    pub fn update<Request: Message>(
        &self,
        id: &str,
        base_version: i64,
        method: &str,
        edit: impl FnOnce(&mut S::Record),
        request: impl FnOnce(i64) -> Request,
    ) -> Result<S::Record> {
        let record = self.ctx.store.write(|tx| {
            let row = store::find(tx, S::FEATURE, id)?.ok_or_else(|| SdkError::new("not_found"))?;
            let local = row.local.ok_or_else(|| SdkError::new("deleted"))?;
            // With unsent edits, this one belongs to them and shares their fate.
            if base_version < row.foreign_version && !store::has_unsent(tx, S::FEATURE, id)? {
                return Err(SdkError::new("version_conflict"));
            }
            let mut record = Self::read(row.version, &local)?;
            edit(&mut record);
            store::set_local(tx, S::FEATURE, id, &row.workspace_id, Some(&record.encode_to_vec()))?;
            let payload = request(row.version).encode_to_vec();
            store::queue(
                tx,
                self.ctx.command_id,
                S::FEATURE,
                method,
                &row.workspace_id,
                id,
                &payload,
            )?;
            Ok(record)
        })?;
        self.ctx.inner.wrote(S::FEATURE);
        Ok(record)
    }

    /// Deleting twice is fine. Gives the version the device knew.
    pub fn delete(&self, id: &str, method: &str, request: &impl Message) -> Result<i64> {
        let (dropped, version) = self.ctx.store.write(|tx| {
            let row = store::find(tx, S::FEATURE, id)?.ok_or_else(|| SdkError::new("not_found"))?;
            let Some(local) = &row.local else {
                return Ok((vec![], row.version));
            };
            // Edits that were never sent don't matter any more.
            let dropped = store::prepare_deletion(tx, S::FEATURE, id, &row.workspace_id, local)?;
            if row.version == 0 && !store::was_attempted(tx, S::FEATURE, id)? {
                store::forget(tx, S::FEATURE, id)?;
            } else {
                store::set_local(tx, S::FEATURE, id, &row.workspace_id, None)?;
                store::queue(
                    tx,
                    self.ctx.command_id,
                    S::FEATURE,
                    method,
                    &row.workspace_id,
                    id,
                    &request.encode_to_vec(),
                )?;
            }
            Ok((dropped, row.version))
        })?;
        self.ctx.inner.unnecessary(dropped);
        self.ctx.inner.wrote(S::FEATURE);
        Ok(version)
    }

    /// Undoes a deletion made on this device in the last 30 days. `None` if there was none.
    pub fn restore(&self, id: &str, method: &str, request: &impl Message) -> Result<Option<S::Record>> {
        let undone = self.ctx.store.write(|tx| {
            // The deletion itself, if it was never tried.
            let before = store::waiting(tx)?;
            if store::find(tx, S::FEATURE, id)?.is_some_and(|row| row.local.is_some()) {
                // Someone else was faster.
                store::forget_deletion(tx, S::FEATURE, id)?;
            }
            let payload = request.encode_to_vec();
            store::undo_deletion(tx, S::FEATURE, id, self.ctx.command_id, (method, &payload))?;
            let after = store::waiting(tx)?;
            Ok(before.into_iter().filter(|id| !after.contains(id)).collect())
        })?;
        self.ctx.inner.unnecessary(undone);
        self.ctx.inner.wrote(S::FEATURE);
        self.find(id)
    }

    /// Whether the record was here, and isn't any more.
    pub fn was_deleted(&self, id: &str) -> Result<bool> {
        self.ctx.store.read(|db| {
            let gone = store::find(db, S::FEATURE, id)?.is_some_and(|row| row.local.is_none());
            Ok(gone || (store::deleted(db, S::FEATURE, id)?.is_some() && store::find(db, S::FEATURE, id)?.is_none()))
        })
    }

    /// Whether someone else changed the record after this version.
    pub fn changed_since(&self, id: &str, version: i64) -> Result<bool> {
        self.ctx.store.read(|db| {
            let newer = store::find(db, S::FEATURE, id)?.is_some_and(|row| version < row.foreign_version);
            Ok(newer && !store::has_unsent(db, S::FEATURE, id)?)
        })
    }

    /// For text that can't be saved where it belongs. The person finds it among the problems.
    pub fn keep_as_problem(&self, record: &S::Record, key: &str) -> Result<()> {
        let (id, workspace) = (S::id(record), S::workspace_id(record));
        self.ctx
            .store
            .write(|tx| store::add_problem(tx, S::FEATURE, workspace, id, key, &record.encode_to_vec()))?;
        self.ctx.inner.tell_status();
        Ok(())
    }
}

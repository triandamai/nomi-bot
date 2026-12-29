//! Sends what is waiting, then fetches what others changed. One task does both, so nothing here
//! happens at the same time as something else.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use foundation_proto::realtime::{Change, ChangeList, ChangesRequest, Operation};
use foundation_proto::workspaces::{ListRequest, WorkspaceList};
use prost::Message;
use uuid::Uuid;

use crate::account::{self, LIST};
use crate::engine::{Inner, Needs, lock};
use crate::feature::Feature;
use crate::store::{self, Store};
use crate::{Result, SdkError};

/// The most ids the server takes in one `Get`.
const AT_ONCE: usize = 200;
/// After this many server errors, a command would never work and only blocks the others.
const MOST_ATTEMPTS: i64 = 10;
const SHORTEST_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

pub(crate) async fn run(inner: Arc<Inner>, store: Arc<Store>) {
    let mut pause = SHORTEST_PAUSE;
    loop {
        let result = sync(&inner, &store).await;
        inner.tell_status();
        match result {
            Ok(()) => {
                pause = SHORTEST_PAUSE;
                // Without live updates, look every minute.
                let online = inner.online.load(Ordering::Relaxed);
                let look_again = if online {
                    Duration::from_secs(600)
                } else {
                    LONGEST_PAUSE
                };
                if tokio::time::timeout(look_again, inner.wake.notified()).await.is_err() {
                    let mut needs = lock(&inner.needs);
                    needs.workspaces = true;
                    needs.every_workspace = true;
                }
            }
            Err(error) if error.key == "signed_out" => return inner.signed_out(),
            Err(error) => {
                tracing::info!(%error, "syncing again later");
                tokio::time::sleep(SHORTEST_PAUSE).await;
                let _ = tokio::time::timeout(pause, inner.wake.notified()).await;
                pause = LONGEST_PAUSE.min(pause * 2);
            }
        }
        let mut active = inner.active.subscribe();
        let _ = active.wait_for(|active| *active).await;
    }
}

async fn sync(inner: &Arc<Inner>, store: &Store) -> Result<()> {
    push(inner, store).await?;
    let needs = std::mem::take(&mut *lock(&inner.needs));
    let result = pull(inner, store, &needs).await;
    if result.is_err() {
        let mut waiting = lock(&inner.needs);
        waiting.workspaces |= needs.workspaces;
        waiting.every_workspace |= needs.every_workspace;
        waiting.some.extend(needs.some);
    }
    result
}

async fn push(inner: &Arc<Inner>, store: &Store) -> Result<()> {
    while let Some(command) = store.write(store::take_next)? {
        let feature = inner.features.get(command.feature.as_str());
        // An older version of the app can't have queued something newer, but don't get stuck on it.
        if feature.is_none() && !account::queues(&command.feature, &command.method) {
            let gone = store.write(|tx| store::refuse(tx, &command, "not_found"))?;
            inner.refused(gone, &SdkError::new("not_found"));
            continue;
        }
        let path = format!("{}/{}", command.feature, command.method);
        let id = Uuid::parse_str(&command.command_id).map_err(|_| SdkError::new("storage"))?;
        let answer = inner.server.call(&path, id, command.payload.clone()).await;
        match answer {
            Ok(answer) => {
                match feature {
                    Some(feature) => {
                        let read = feature.read_answer(&command.method, &answer)?;
                        store.write(|tx| store::accept(tx, &command, read, feature.as_ref()))?;
                    }
                    None => {
                        store.write(|tx| account::accept(tx, &command, &answer))?;
                        inner.ask_again(Some(&command.feature));
                    }
                }
                inner.done(&command.command_id, answer);
            }
            Err(error) if error.key == "signed_out" => return Err(error),
            Err(error) if error.is_temporary() && (error.key != "internal" || command.attempts < MOST_ATTEMPTS) => {
                return Err(error);
            }
            Err(error) => {
                let gone = store.write(|tx| store::refuse(tx, &command, &error.key))?;
                if let (Some(feature), Some(ctx)) = (feature, inner.context(Uuid::now_v7()))
                    && feature.refused(&ctx, &command.method, &command.payload, &error.key)?
                {
                    store.write(|tx| store::drop_problem(tx, &command.feature, &command.entity_id))?;
                }
                inner.refused(gone, &error);
                // The server's copy is newer than ours.
                lock(&inner.needs).some.insert(command.workspace_id.clone());
            }
        }
        inner.changed(&command.feature);
        inner.tell_status();
    }
    Ok(())
}

async fn call<Answer: Message + Default>(inner: &Arc<Inner>, path: &str, request: &impl Message) -> Result<Answer> {
    let answer = inner.server.call(path, Uuid::now_v7(), request.encode_to_vec()).await?;
    Ok(Answer::decode(answer.as_slice())?)
}

async fn pull(inner: &Arc<Inner>, store: &Store, needs: &Needs) -> Result<()> {
    let kept = store.read(|db| store::answer(db, LIST))?;
    let list = if needs.workspaces || kept.is_none() {
        let list: WorkspaceList = call(inner, LIST, &ListRequest {}).await?;
        let bytes = list.encode_to_vec();
        let (gone, dropped) = store.write(|tx| account::take_list(tx, &list))?;
        inner.refused(dropped, &SdkError::new("not_found"));
        if !gone.is_empty() {
            store.scrub()?;
            if let Some(ctx) = inner.context(Uuid::nil()) {
                gone.iter().for_each(|id| store::remove_files(&ctx.files(id)));
            }
            inner.features.keys().for_each(|feature| inner.changed(feature));
            inner.ask_again(Some("workspaces"));
        }
        if kept.as_ref() != Some(&bytes) {
            inner.changed("workspaces");
        }
        list
    } else {
        WorkspaceList::decode(kept.unwrap_or_default().as_slice())?
    };
    for workspace in list.items {
        let place = store.read(|db| store::place(db, &workspace.id))?;
        if place.is_none() || needs.every_workspace || needs.some.contains(&workspace.id) {
            match catch_up(inner, store, &workspace.id, place).await {
                // Taken out of it a moment ago. The next list won't have it.
                Err(error) if error.key == "not_found" => lock(&inner.needs).workspaces = true,
                result => result?,
            }
        }
    }
    Ok(())
}

async fn catch_up(inner: &Arc<Inner>, store: &Store, workspace_id: &str, mut place: Option<i64>) -> Result<()> {
    loop {
        let request = ChangesRequest {
            workspace_id: workspace_id.into(),
            after_seq: place.unwrap_or(-1),
        };
        let log: ChangeList = call(inner, "realtime/Changes", &request).await?;
        if log.reload {
            reload(inner, store, workspace_id, log.latest_seq).await?;
            place = Some(log.latest_seq);
            continue;
        }
        let seq = log.items.last().map_or(log.latest_seq, |change| change.seq);
        apply(inner, store, workspace_id, log.items, seq).await?;
        if !log.more {
            return Ok(());
        }
        place = Some(seq);
    }
}

async fn apply(inner: &Arc<Inner>, store: &Store, workspace_id: &str, items: Vec<Change>, seq: i64) -> Result<()> {
    // Only what happened last to a record matters.
    let mut newest: BTreeMap<(String, String), Change> = BTreeMap::new();
    for change in items {
        newest.insert((change.feature.clone(), change.entity_id.clone()), change);
    }
    let mut deleted = Vec::new();
    let mut wanted: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for change in newest.values() {
        // From a newer server than this app was made for.
        let Some(feature) = inner.features.get(change.feature.as_str()) else {
            continue;
        };
        if change.version <= store.read(|db| store::version_of(db, feature.name(), &change.entity_id))? {
            continue;
        }
        match change.operation() {
            Operation::Deleted => deleted.push((feature.name(), change)),
            _ => wanted.entry(feature.name()).or_default().push(change.entity_id.clone()),
        }
    }
    let mut records = Vec::new();
    for (name, ids) in &wanted {
        let feature = &inner.features[name];
        for ids in ids.chunks(AT_ONCE) {
            let request = feature.get(workspace_id, ids.to_vec());
            let answer = inner
                .server
                .call(&format!("{name}/Get"), Uuid::now_v7(), request)
                .await?;
            // Those that are missing were deleted since. That is further on in the log.
            records.extend(
                feature
                    .read_page(&answer)?
                    .records
                    .into_iter()
                    .map(|record| (*name, record)),
            );
        }
    }
    store.write(|tx| {
        for (feature, record) in &records {
            store::apply(tx, feature, record)?;
        }
        for (feature, change) in &deleted {
            store::apply_deleted(tx, feature, &change.entity_id, workspace_id, change.version)?;
        }
        store::set_place(tx, workspace_id, seq)
    })?;
    let changed: BTreeSet<&str> = records
        .iter()
        .map(|(name, _)| *name)
        .chain(deleted.iter().map(|(name, _)| *name))
        .collect();
    changed.into_iter().for_each(|feature| inner.changed(feature));
    Ok(())
}

/// Downloads a workspace again. `seq` was read first, so whatever changes meanwhile comes after it.
async fn reload(inner: &Arc<Inner>, store: &Store, workspace_id: &str, seq: i64) -> Result<()> {
    let mut everything = Vec::new();
    for (name, feature) in &inner.features {
        everything.push((*name, download(inner, name, feature.as_ref(), workspace_id).await?));
    }
    store.write(|tx| {
        for (feature, records) in &everything {
            let ids: Vec<String> = records.iter().map(|record| record.id.clone()).collect();
            store::keep_only(tx, feature, workspace_id, &ids)?;
            for record in records {
                store::apply(tx, feature, record)?;
            }
        }
        store::set_place(tx, workspace_id, seq)
    })?;
    inner.features.keys().for_each(|feature| inner.changed(feature));
    Ok(())
}

async fn download(
    inner: &Arc<Inner>,
    name: &str,
    feature: &dyn Feature,
    workspace_id: &str,
) -> Result<Vec<crate::ServerRecord>> {
    let mut records: Vec<crate::ServerRecord> = Vec::new();
    loop {
        let after = records.last().map(|record| record.id.clone());
        let request = feature.list(workspace_id, after);
        let answer = inner
            .server
            .call(&format!("{name}/List"), Uuid::now_v7(), request)
            .await?;
        let page = feature.read_page(&answer)?;
        let done = !page.more || page.records.is_empty();
        records.extend(page.records);
        if done {
            return Ok(records);
        }
    }
}

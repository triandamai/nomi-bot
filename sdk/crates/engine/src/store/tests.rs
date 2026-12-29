//! The order in which answers and changes arrive is up to the network. Each order gets a test
//! here, since whole devices rarely hit a given one.

use async_trait::async_trait;

use super::*;
use crate::{Context, Page};

struct Texts;

#[async_trait]
impl Feature for Texts {
    fn name(&self) -> &'static str {
        "texts"
    }
    async fn call(&self, _: &Context, _: &str, _: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn get(&self, _: &str, _: Vec<String>) -> Vec<u8> {
        vec![]
    }
    fn list(&self, _: &str, _: Option<String>) -> Vec<u8> {
        vec![]
    }
    fn read_page(&self, _: &[u8]) -> Result<Page> {
        Ok(Page {
            records: vec![],
            more: false,
        })
    }
    fn read_answer(&self, _: &str, _: &[u8]) -> Result<Answer> {
        Ok(Answer::Deleted { version: 0 })
    }
    fn rebase(&self, _: &str, _: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        Ok(Some(format!("based on {version}").into()))
    }
}

fn store() -> Store {
    Store::open(Path::new(":memory:")).unwrap()
}

fn version(version: i64, text: &str) -> ServerRecord {
    ServerRecord {
        id: "a".into(),
        workspace_id: "w".into(),
        version,
        data: text.into(),
    }
}

fn from_server(store: &Store, record: ServerRecord) {
    store.write(|tx| apply(tx, "texts", &record)).unwrap();
}

/// The person changes the record, and a command is queued.
fn edit(store: &Store, text: Option<&str>) {
    let edit = |tx: &Transaction| {
        set_local(tx, "texts", "a", "w", text.map(str::as_bytes))?;
        queue(tx, Uuid::now_v7(), "texts", "Update", "w", "a", b"new")
    };
    store.write(edit).unwrap();
}

fn answered(store: &Store, record: ServerRecord) {
    store
        .write(|tx| {
            let sent = take_next(tx)?.expect("a command");
            accept(tx, &sent, Answer::Saved(record), &Texts)
        })
        .unwrap();
}

fn row(store: &Store) -> RecordRow {
    store.read(|db| find(db, "texts", "a")).unwrap().unwrap()
}

fn shown(store: &Store) -> Option<String> {
    row(store).local.map(|text| String::from_utf8(text).unwrap())
}

#[test]
fn older_and_repeated_versions_are_ignored() {
    let store = store();
    from_server(&store, version(3, "three"));
    from_server(&store, version(2, "two"));
    from_server(&store, version(3, "three again"));
    assert_eq!((shown(&store).as_deref(), row(&store).version), (Some("three"), 3));
}

#[test]
fn an_old_change_does_not_bring_a_deleted_record_back() {
    let store = store();
    from_server(&store, version(1, "one"));
    store.write(|tx| apply_deleted(tx, "texts", "a", "w", 3)).unwrap();
    from_server(&store, version(2, "two"));
    assert_eq!(shown(&store), None);
    from_server(&store, version(4, "restored"));
    assert_eq!(shown(&store).as_deref(), Some("restored"));
    store.write(|tx| apply_deleted(tx, "texts", "a", "w", 3)).unwrap();
    assert_eq!(shown(&store).as_deref(), Some("restored"));
}

#[test]
fn unsent_edits_stay_on_screen_when_others_change_or_delete_the_record() {
    let store = store();
    from_server(&store, version(1, "one"));
    edit(&store, Some("mine"));
    from_server(&store, version(2, "theirs"));
    assert_eq!(shown(&store).as_deref(), Some("mine"));
    store.write(|tx| apply_deleted(tx, "texts", "a", "w", 3)).unwrap();
    assert_eq!(shown(&store).as_deref(), Some("mine"));
    let sent = store.write(take_next).unwrap().unwrap();
    store.write(|tx| refuse(tx, &sent, "deleted")).unwrap();
    assert_eq!(shown(&store), None);
    let kept = store.read(problems).unwrap();
    assert_eq!((kept.len(), kept[0].record.as_slice()), (1, &b"mine"[..]));
}

#[test]
fn a_reload_keeps_unsent_edits_and_drops_the_rest() {
    let store = store();
    from_server(&store, version(1, "one"));
    from_server(
        &store,
        ServerRecord {
            id: "b".into(),
            ..version(1, "gone")
        },
    );
    from_server(
        &store,
        ServerRecord {
            id: "c".into(),
            ..version(1, "listed")
        },
    );
    edit(&store, Some("mine"));
    store.write(|tx| keep_only(tx, "texts", "w", &["c".into()])).unwrap();
    let left = store.read(|db| list(db, "texts", "w")).unwrap();
    let texts: Vec<_> = left
        .iter()
        .map(|(_, text)| std::str::from_utf8(text).unwrap())
        .collect();
    assert_eq!(texts, ["mine", "listed"]);
}

#[test]
fn an_own_change_that_comes_back_before_its_answer_is_not_foreign() {
    let store = store();
    from_server(&store, version(1, "one"));
    edit(&store, Some("mine"));
    from_server(&store, version(2, "mine"));
    assert_eq!(row(&store).foreign_version, 2, "it can't know yet");
    answered(&store, version(2, "mine"));
    // So the screen, which was opened at version 1, can go on editing.
    assert_eq!((row(&store).version, row(&store).foreign_version), (2, 1));
}

#[test]
fn the_next_edit_builds_on_the_version_the_last_one_got() {
    let store = store();
    from_server(&store, version(1, "one"));
    edit(&store, Some("mine"));
    edit(&store, Some("mine too"));
    // Someone else was faster than the second edit. It has to be refused, so it keeps version 2.
    from_server(&store, version(3, "theirs"));
    answered(&store, version(2, "mine"));
    let next = store.write(take_next).unwrap().unwrap();
    assert_eq!(next.payload, b"based on 2");
    assert_eq!((shown(&store).as_deref(), row(&store).version), (Some("mine too"), 3));
}

#[test]
fn losing_a_workspace_erases_everything_about_it() {
    let store = store();
    from_server(&store, version(1, "one"));
    from_server(
        &store,
        ServerRecord {
            id: "b".into(),
            workspace_id: "other".into(),
            ..version(1, "stays")
        },
    );
    edit(&store, Some("mine"));
    let sent = store.write(take_next).unwrap().unwrap();
    store.write(|tx| refuse(tx, &sent, "forbidden")).unwrap();
    edit(&store, Some("mine again"));
    store.write(|tx| set_place(tx, "w", 5)).unwrap();
    assert_eq!(store.write(|tx| keep_workspaces(tx, &["other".into()])).unwrap(), ["w"]);
    assert_eq!(store.read(counts).unwrap(), (0, 0));
    assert!(store.read(|db| find(db, "texts", "a")).unwrap().is_none());
    assert_eq!(store.read(|db| place(db, "w")).unwrap(), None);
    assert_eq!(store.read(|db| list(db, "texts", "other")).unwrap().len(), 1);
}

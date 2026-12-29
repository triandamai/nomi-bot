//! Who is signed in and their workspaces, as far as this device knows.
//!
//! They aren't records like a feature's. The device keeps the server's last answers, and lays what
//! wasn't sent yet over them. So there is no second copy that could be wrong.

use foundation_proto::accounts::{UpdateMeRequest, User};
use foundation_proto::workspaces::{CreateRequest, Member, MemberList, MembersRequest, Role, Workspace, WorkspaceList};
use prost::Message;
use rusqlite::{Connection, Transaction};

use crate::feature::Context;
use crate::store::{self, Command, Store};
use crate::{Result, SdkError};

pub const ME: &str = "accounts/Me";
pub const LIST: &str = "workspaces/List";
const MEMBERS: &str = "workspaces/Members";
const RENAME_ME: &str = "accounts/UpdateMe";
const CREATE: &str = "workspaces/Create";
const HERE: &str = "here";
/// The same as on the server.
const LONGEST_NAME: usize = 80;

/// Methods that only read. Their last answer is kept for when there is no connection.
const READS: &[&str] = &[ME, "accounts/ListDevices", LIST, MEMBERS, "workspaces/MyInvitations"];

pub fn is_read(path: &str) -> bool {
    READS.contains(&path)
}

/// Whether the device queues this itself, although no feature does it.
pub fn queues(feature: &str, method: &str) -> bool {
    [RENAME_ME, CREATE]
        .iter()
        .any(|path| path.split_once('/') == Some((feature, method)))
}

/// What an answer is kept under. The same question gets the same place.
fn place_for(path: &str, payload: &[u8]) -> String {
    let question: String = payload.iter().map(|byte| format!("{byte:02x}")).collect();
    if question.is_empty() {
        path.into()
    } else {
        format!("{path}:{question}")
    }
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    match name.chars().count() {
        0 => Err(SdkError::invalid("name_required", "name")),
        1..=LONGEST_NAME => Ok(name.into()),
        _ => Err(SdkError::invalid("name_too_long", "name")),
    }
}

/// Runs a command that also works offline. `None` if this isn't one.
pub fn run(ctx: &Context, path: &str, payload: &[u8]) -> Option<Result<Vec<u8>>> {
    match path {
        RENAME_ME => Some(rename_me(ctx, payload)),
        CREATE => Some(create(ctx, payload)),
        _ => None,
    }
}

fn rename_me(ctx: &Context, payload: &[u8]) -> Result<Vec<u8>> {
    let request = UpdateMeRequest::decode(payload)?;
    let name = request.name.as_deref().map(clean_name).transpose()?;
    let payload = UpdateMeRequest { name }.encode_to_vec();
    let answer = ctx.store.write(|tx| {
        store::queue(tx, ctx.command_id, "accounts", "UpdateMe", "", "me", &payload)?;
        known(tx, ME, &[])
    })?;
    ctx.inner.wrote("accounts");
    answer.ok_or_else(SdkError::offline)
}

fn create(ctx: &Context, payload: &[u8]) -> Result<Vec<u8>> {
    let mut request = CreateRequest::decode(payload)?;
    request.name = clean_name(&request.name)?;
    let id = request.id.get_or_insert_with(|| ctx.command_id.to_string()).clone();
    let workspace = made(&request).encode_to_vec();
    ctx.store.write(|tx| {
        store::queue(
            tx,
            ctx.command_id,
            "workspaces",
            "Create",
            &id,
            &id,
            &request.encode_to_vec(),
        )
    })?;
    ctx.inner.wrote("workspaces");
    Ok(workspace)
}

/// The workspace that a request will make.
fn made(request: &CreateRequest) -> Workspace {
    Workspace {
        id: request.id.clone().unwrap_or_default(),
        name: request.name.clone(),
        personal: false,
        role: Role::Owner.into(),
    }
}

fn unsent_workspaces(db: &Connection) -> Result<Vec<Workspace>> {
    let requests = store::unsent(db, "workspaces", "Create")?;
    requests
        .iter()
        .map(|payload| Ok(made(&CreateRequest::decode(payload.as_slice())?)))
        .collect()
}

/// Everything here belongs to a workspace the server hasn't heard of.
pub fn unsent_workspace_ids(db: &Connection) -> Result<Vec<String>> {
    Ok(unsent_workspaces(db)?
        .into_iter()
        .map(|workspace| workspace.id)
        .collect())
}

/// The answer as far as the device knows, with what wasn't sent yet.
pub fn known(db: &Connection, path: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
    if let Some(only_here) = only_here(db, path, payload)? {
        return Ok(Some(only_here));
    }
    let Some(answer) = store::answer(db, &place_for(path, payload))? else {
        return Ok(None);
    };
    match path {
        ME => {
            let mut user = User::decode(answer.as_slice())?;
            for payload in store::unsent(db, "accounts", "UpdateMe")? {
                user.name = UpdateMeRequest::decode(payload.as_slice())?.name.unwrap_or(user.name);
            }
            Ok(Some(user.encode_to_vec()))
        }
        LIST => {
            let mut list = WorkspaceList::decode(answer.as_slice())?;
            for workspace in unsent_workspaces(db)? {
                add(&mut list, workspace);
            }
            Ok(Some(list.encode_to_vec()))
        }
        _ => Ok(Some(answer)),
    }
}

/// In the server's order, so nothing moves once it has been sent.
fn add(list: &mut WorkspaceList, workspace: Workspace) {
    if list.items.iter().any(|item| item.id == workspace.id) {
        return;
    }
    let place = list.items.partition_point(|item| {
        item.personal || (item.name.as_str(), item.id.as_str()) < (workspace.name.as_str(), workspace.id.as_str())
    });
    list.items.insert(place, workspace);
}

/// The members of a workspace that isn't on the server yet: only this person.
pub fn only_here(db: &Connection, path: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
    if path != MEMBERS {
        return Ok(None);
    }
    let id = MembersRequest::decode(payload)?.workspace_id;
    if !unsent_workspace_ids(db)?.contains(&id) {
        return Ok(None);
    }
    let Some(me) = known(db, ME, &[])? else {
        return Ok(None);
    };
    let me = User::decode(me.as_slice())?;
    let owner = Member {
        user_id: me.id,
        name: me.name,
        email: me.email,
        role: Role::Owner.into(),
    };
    let list = MemberList {
        items: vec![owner],
        invitations: vec![],
    };
    Ok(Some(list.encode_to_vec()))
}

/// Keeps what the server said.
pub fn keep(tx: &Transaction, path: &str, payload: &[u8], answer: &[u8]) -> Result<()> {
    // The sync keeps the list, together with what is stored for each workspace. An answer that
    // arrives late must not undo that.
    if path == LIST && store::answer(tx, LIST)?.is_some() {
        return Ok(());
    }
    // Neither may it bring back who was in a workspace that was erased while it was on its way.
    if path == MEMBERS {
        let id = MembersRequest::decode(payload)?.workspace_id;
        let list = store::answer(tx, LIST)?.map(|list| WorkspaceList::decode(list.as_slice()));
        if list
            .transpose()?
            .is_some_and(|list| list.items.iter().all(|item| item.id != id))
        {
            return Ok(());
        }
    }
    store::set_answer(tx, &place_for(path, payload), answer)
}

pub fn forget(tx: &Transaction, path: &str, payload: &[u8]) -> Result<()> {
    store::remove_answer(tx, &place_for(path, payload))
}

/// Takes over the server's list, and erases every workspace that isn't in it. Gives their ids, and
/// those of the commands that went with them.
pub fn take_list(tx: &Transaction, list: &WorkspaceList) -> Result<(Vec<String>, Vec<String>)> {
    let before = store::answer(tx, LIST)?.unwrap_or_default();
    let before = WorkspaceList::decode(before.as_slice())?.items;
    store::set_answer(tx, LIST, &list.encode_to_vec())?;
    let mut ids: Vec<String> = list.items.iter().map(|workspace| workspace.id.clone()).collect();
    // Made on this device a moment ago, so the server's list can't have it.
    ids.extend(unsent_workspace_ids(tx)?);
    let waiting = store::waiting(tx)?;
    let mut gone = store::keep_workspaces(tx, &ids)?;
    // Also one that nothing was stored for yet. Who is in it may be known already.
    let left = before.into_iter().map(|workspace| workspace.id);
    gone.extend(left.filter(|id| !ids.contains(id)).collect::<Vec<_>>());
    gone.sort();
    gone.dedup();
    if !gone.is_empty() {
        // Whatever may mention them.
        store::keep_answers(tx, &[ME, LIST, HERE])?;
    }
    let after = store::waiting(tx)?;
    let dropped = waiting.into_iter().filter(|id| !after.contains(id)).collect();
    Ok((gone, dropped))
}

/// The server ran a queued command.
pub fn accept(tx: &Transaction, sent: &Command, answer: &[u8]) -> Result<()> {
    store::remove_command(tx, sent.id)?;
    if sent.feature == "accounts" {
        return store::set_answer(tx, ME, answer);
    }
    // Its notes stay only if it's in the list, and the next list from the server may take a while.
    if let Some(list) = store::answer(tx, LIST)? {
        let mut list = WorkspaceList::decode(list.as_slice())?;
        add(&mut list, Workspace::decode(answer)?);
        store::set_answer(tx, LIST, &list.encode_to_vec())?;
    }
    Ok(())
}

/// The chosen workspace while it exists, or else their own.
pub fn here(store: &Store) -> Result<String> {
    store.read(|db| {
        let chosen = store::answer(db, HERE)?.and_then(|id| String::from_utf8(id).ok());
        let list = known(db, LIST, &[])?.unwrap_or_default();
        let list = WorkspaceList::decode(list.as_slice())?.items;
        let found = list
            .iter()
            .find(|workspace| Some(&workspace.id) == chosen.as_ref())
            .or_else(|| list.iter().find(|workspace| workspace.personal))
            .or(list.first());
        Ok(found.map(|workspace| workspace.id.clone()).unwrap_or_default())
    })
}

pub fn choose(store: &Store, id: &str) -> Result<()> {
    store.write(|tx| store::set_answer(tx, HERE, id.as_bytes()))
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn list(names: &[&str]) -> WorkspaceList {
        let items = names.iter().map(|name| Workspace {
            id: name.to_lowercase(),
            name: (*name).into(),
            ..Workspace::default()
        });
        WorkspaceList { items: items.collect() }
    }

    fn names(store: &Store) -> Vec<String> {
        let list = store.read(|db| known(db, LIST, &[])).unwrap().unwrap();
        let list = WorkspaceList::decode(list.as_slice()).unwrap();
        list.items.into_iter().map(|workspace| workspace.name).collect()
    }

    #[test]
    fn a_new_workspace_keeps_its_place_before_during_and_after_it_is_sent() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let request = CreateRequest {
            name: "Shop".into(),
            id: Some("shop".into()),
        };
        store
            .write(|tx| {
                keep(tx, LIST, &[], &list(&["Bakery", "Village"]).encode_to_vec())?;
                store::queue(
                    tx,
                    Uuid::now_v7(),
                    "workspaces",
                    "Create",
                    "shop",
                    "shop",
                    &request.encode_to_vec(),
                )
            })
            .unwrap();
        assert_eq!(names(&store), ["Bakery", "Shop", "Village"]);
        assert_eq!(store.read(unsent_workspace_ids).unwrap(), ["shop"]);
        // An answer that was on its way for a while.
        store
            .write(|tx| keep(tx, LIST, &[], &list(&["Bakery"]).encode_to_vec()))
            .unwrap();
        assert_eq!(names(&store), ["Bakery", "Shop", "Village"]);
        store
            .write(|tx| {
                let sent = store::take_next(tx)?.expect("a command");
                accept(tx, &sent, &made(&request).encode_to_vec())
            })
            .unwrap();
        assert_eq!(names(&store), ["Bakery", "Shop", "Village"]);
        assert!(store.read(unsent_workspace_ids).unwrap().is_empty());
    }

    #[test]
    fn a_list_that_comes_in_erases_only_what_was_left() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let (new, note) = (Uuid::now_v7(), Uuid::now_v7());
        let request = CreateRequest {
            name: "Shop".into(),
            id: Some("shop".into()),
        };
        let members = MembersRequest {
            workspace_id: "old".into(),
        }
        .encode_to_vec();
        let (gone, dropped) = store
            .write(|tx| {
                store::queue(
                    tx,
                    new,
                    "workspaces",
                    "Create",
                    "shop",
                    "shop",
                    &request.encode_to_vec(),
                )?;
                for (workspace, command) in [("shop", Uuid::now_v7()), ("old", note)] {
                    store::set_local(tx, "notes", workspace, workspace, Some(b"text"))?;
                    store::queue(tx, command, "notes", "Create", workspace, workspace, b"")?;
                }
                keep(tx, MEMBERS, &members, b"who was there")?;
                take_list(tx, &list(&["Bakery"]))
            })
            .unwrap();
        assert_eq!(gone, ["old"]);
        assert_eq!(dropped, [note.to_string()]);
        assert_eq!(names(&store), ["Bakery", "Shop"]);
        let left = store.read(|db| store::list(db, "notes", "shop")).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(store.read(|db| known(db, MEMBERS, &members)).unwrap(), None);
    }

    #[test]
    fn an_answer_about_a_workspace_that_arrives_after_leaving_it_is_not_kept() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let members = |id: &str| {
            MembersRequest {
                workspace_id: id.into(),
            }
            .encode_to_vec()
        };
        let keep = |id: &str| store.write(|tx| keep(tx, MEMBERS, &members(id), b"who")).unwrap();
        let kept = |id: &str| store.read(|db| known(db, MEMBERS, &members(id))).unwrap();
        store.write(|tx| take_list(tx, &list(&["a", "b"]))).unwrap();
        keep("a");
        assert!(kept("a").is_some());
        store.write(|tx| take_list(tx, &list(&["b"]))).unwrap();
        keep("a");
        assert_eq!(kept("a"), None);
        keep("b");
        assert!(kept("b").is_some());
    }
}

//! What a screen sees: reports about its commands, and answers that stay up to date. All of it
//! without a connection where that is possible.

mod common;

use std::time::Duration;

use common::*;
use foundation_proto::accounts::{DeviceList, ListDevicesRequest, MeRequest, UpdateMeRequest, User};
use foundation_proto::agents::*;
use foundation_proto::sync::*;
use foundation_proto::workspaces::{
    ChangeRoleRequest, CreateRequest, InvitationList, ListRequest, MemberList, MembersRequest, MyInvitationsRequest,
    Role, Workspace, WorkspaceList,
};
use foundation_test_support::{Network, Person};
use prost::Message;
use uuid::Uuid;

fn draft(device: &Device, name: &str) -> CreateAgent {
    CreateAgent {
        id: Uuid::now_v7().to_string(),
        name: name.into(),
        workspace_id: device.workspace_id.clone(),
        ..CreateAgent::default()
    }
}

fn all_notes(device: &Device) -> ListAgents {
    ListAgents {
        workspace_id: device.workspace_id.clone(),
        ..ListAgents::default()
    }
}

fn titles(list: &AgentList) -> Vec<&str> {
    list.items.iter().map(|a| a.name.as_str()).collect()
}

async fn a_moment() {
    tokio::time::sleep(Duration::from_millis(300)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_is_saved_first_and_done_once_the_server_has_it() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    phone.offline().await;
    let id = phone.send("agents/Create", draft(&phone, "Milk"));
    let saved = phone.update(&id, 0).await;
    assert_eq!(saved.state(), CommandState::Saved);
    assert_eq!(Agent::decode(saved.answer.as_slice()).unwrap().name, "Milk");
    a_moment().await;
    assert_eq!(phone.updates(&id).len(), 1, "it isn't there yet");
    phone.online().await;
    let done = phone.update(&id, 1).await;
    assert_eq!(done.state(), CommandState::Done);
    assert_eq!(Agent::decode(done.answer.as_slice()).unwrap().version, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn commands_sent_in_a_row_run_in_that_order() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    let create = draft(&phone, "0");
    let id = create.id.clone();
    let mut sent = vec![phone.send("agents/Create", create)];
    for number in 1..=30 {
        let change = UpdateAgent {
            id: id.clone(),
            name: Some(number.to_string()),
            ..UpdateAgent::default()
        };
        sent.push(phone.send("agents/Update", change));
    }
    for id in &sent {
        assert_eq!(phone.update(id, 0).await.state(), CommandState::Saved);
        assert_eq!(phone.update(id, 1).await.state(), CommandState::Done);
    }
    phone.shows(&["30"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_command_says_why() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    let id = phone.send("agents/Create", draft(&phone, " "));
    let refused = phone.update(&id, 0).await;
    assert_eq!(refused.state(), CommandState::Refused);
    let refusal = refused.refusal.unwrap();
    assert_eq!(
        (refusal.key.as_str(), refusal.details["field"].as_str()),
        ("name_required", "name")
    );

    // Refused by the server, long after it was saved. The edit made on top of it goes with it.
    let note = phone.create("Milk").await;
    laptop.shows(&["Milk"]).await;
    phone.settled().await;
    phone.offline().await;
    let edit = |name: &str| UpdateAgent {
        id: note.id.clone(),
        base_version: 1,
        name: Some(name.into()),
        ..UpdateAgent::default()
    };
    let (first, second) = (
        phone.send("agents/Update", edit("Oat")),
        phone.send("agents/Update", edit("Oat milk")),
    );
    assert_eq!(phone.update(&second, 0).await.state(), CommandState::Saved);
    laptop.retitle(&laptop.agent("Milk").await, "Soy milk").await.unwrap();
    laptop.settled().await;
    phone.online().await;
    for id in [first, second] {
        let refused = phone.update(&id, 1).await;
        assert_eq!(refused.state(), CommandState::Refused);
        assert_eq!(refused.refusal.unwrap().key, "version_conflict");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_that_a_deletion_made_unnecessary_is_done() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    let note = phone.create("Milk").await;
    phone.settled().await;
    phone.offline().await;
    // The first is being tried, so only the second can still be dropped.
    phone.create("other").await;
    let change = UpdateAgent {
        id: note.id.clone(),
        base_version: 1,
        name: Some("Oat milk".into()),
        ..UpdateAgent::default()
    };
    let edit = phone.send("agents/Update", change);
    phone.update(&edit, 0).await;
    phone.delete(&note).await.unwrap();
    assert_eq!(phone.update(&edit, 1).await.state(), CommandState::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_watch_reports_now_and_after_every_change() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    let request = ListAgents {
        search: Some("milk".into()),
        ..all_notes(&phone)
    };
    let list = phone.watch("agents/List", request);
    phone
        .sees(&list, "it starts empty", |list: &AgentList| list.items.is_empty())
        .await;
    phone.create("Milk").await;
    phone.sees(&list, "its own note", |list| titles(list) == ["Milk"]).await;
    laptop.create("Oat milk").await;
    phone
        .sees(&list, "one from elsewhere", |list| titles(list) == ["Oat milk", "Milk"])
        .await;
    phone.settled().await;
    a_moment().await;

    let before = phone.reports::<AgentList>(&list).len();
    phone.create("Eggs").await;
    phone.settled().await;
    a_moment().await;
    assert_eq!(
        phone.reports::<AgentList>(&list).len(),
        before,
        "nothing it shows has changed"
    );

    phone.engine.as_ref().unwrap().unwatch(&list);
    phone.create("Soy milk").await;
    a_moment().await;
    assert_eq!(phone.reports::<AgentList>(&list).len(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn pinned_notes_come_first_and_then_the_last_changed() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    phone.offline().await;
    let (pinned, old) = (phone.create("pinned").await, phone.create("old").await);
    phone.create("new").await;
    let pin = UpdateAgent {
        id: pinned.id,
        pinned: Some(true),
        ..UpdateAgent::default()
    };
    phone.call::<Agent>("agents/Update", pin).await.unwrap();
    tokio::time::sleep(Duration::from_millis(5)).await;
    phone.retitle(&old, "old, changed").await.unwrap();
    let titles: Vec<String> = phone.agents().await.into_iter().map(|a| a.name).collect();
    assert_eq!(titles, ["pinned", "old, changed", "new"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_watch_that_started_offline_gets_its_answer_by_itself() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    phone.offline().await;
    let watch = phone.watch("workspaces/MyInvitations", MyInvitationsRequest {});
    until("it says why there is nothing", async || {
        let reports = phone.reports::<InvitationList>(&watch);
        reports.len() == 1 && reports[0].as_ref().is_err_and(|error| error.key == "offline")
    })
    .await;
    phone.online().await;
    phone
        .sees(&watch, "the answer", |list: &InvitationList| list.items.is_empty())
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn everything_opens_offline_with_what_was_last_known() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let shop = app.shared_workspace(&ayu, &budi).await;
    let mut phone = Device::of(&app, &ayu).await;
    let open = |phone: &Device| {
        [
            phone.watch("accounts/Me", MeRequest {}),
            phone.watch("accounts/ListDevices", ListDevicesRequest {}),
            phone.watch("workspaces/List", ListRequest {}),
            phone.watch(
                "workspaces/Members",
                MembersRequest {
                    workspace_id: shop.clone(),
                },
            ),
            phone.watch("workspaces/MyInvitations", MyInvitationsRequest {}),
        ]
    };
    let complete = async |phone: &Device, [me, devices, workspaces, members, invitations]: &[String; 5]| {
        phone
            .sees(me, "her name", |user: &User| user.email == "ayu@example.com")
            .await;
        phone
            .sees(devices, "her devices", |list: &DeviceList| !list.items.is_empty())
            .await;
        phone
            .sees(workspaces, "both workspaces", |list: &WorkspaceList| {
                list.items.len() == 2
            })
            .await;
        phone
            .sees(members, "both members", |list: &MemberList| list.items.len() == 2)
            .await;
        phone
            .sees(invitations, "no invitations", |list: &InvitationList| {
                list.items.is_empty()
            })
            .await;
    };
    complete(&phone, &open(&phone)).await;
    phone.offline().await;
    phone.restart();
    let watches = open(&phone);
    complete(&phone, &watches).await;
    a_moment().await;
    for watch in &watches {
        assert_eq!(
            phone.reports::<Done>(watch).len(),
            1,
            "being offline isn't worth a report"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_can_be_changed_offline() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mut phone = Device::of(&app, &ayu).await;
    phone.offline().await;
    let watch = phone.watch("accounts/Me", MeRequest {});
    let rename = |name: &str| UpdateMeRequest {
        name: Some(name.into()),
    };
    let empty = phone.call::<User>("accounts/UpdateMe", rename("  ")).await;
    assert_eq!(empty.unwrap_err().key, "name_required");
    let user: User = phone.call("accounts/UpdateMe", rename(" Ayu Lestari ")).await.unwrap();
    assert_eq!(
        (user.name.as_str(), user.email.as_str()),
        ("Ayu Lestari", "ayu@example.com")
    );
    phone
        .sees(&watch, "the new name", |user: &User| user.name == "Ayu Lestari")
        .await;
    assert_eq!(phone.status().await.unsent, 1);
    phone.restart();
    let me: User = phone.call("accounts/Me", MeRequest {}).await.unwrap();
    assert_eq!(me.name, "Ayu Lestari");
    phone.online().await;
    phone.settled().await;
    let laptop = Device::of(&app, &ayu).await;
    let me: User = laptop.call("accounts/Me", MeRequest {}).await.unwrap();
    assert_eq!(me.name, "Ayu Lestari");
    phone.offline().await;
    let me: User = phone.call("accounts/Me", MeRequest {}).await.unwrap();
    assert_eq!(me.name, "Ayu Lestari", "it stays after it was sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workspace_can_be_made_and_used_offline() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mut phone = Device::of(&app, &ayu).await;
    // The app shows this list first. Being online doesn't mean it has arrived.
    let _: WorkspaceList = phone.call("workspaces/List", ListRequest {}).await.unwrap();
    phone.offline().await;
    let id = Uuid::now_v7().to_string();
    let request = CreateRequest {
        name: "Toko".into(),
        id: Some(id.clone()),
    };
    let shop: Workspace = phone.call("workspaces/Create", request).await.unwrap();
    assert_eq!(
        (shop.id.as_str(), shop.name.as_str(), shop.personal),
        (id.as_str(), "Toko", false)
    );
    phone.create_in(&id, "Rice").await;
    phone.restart();
    let request = MembersRequest {
        workspace_id: id.clone(),
    };
    let members: MemberList = phone.call("workspaces/Members", request).await.unwrap();
    assert_eq!(members.items[0].email, "ayu@example.com");

    let list = phone.watch("workspaces/List", ListRequest {});
    let has_shop = |list: &WorkspaceList| list.items.iter().filter(|item| item.id == id).count() == 1;
    phone.sees(&list, "the new workspace", has_shop).await;
    phone.online().await;
    phone.settled().await;
    a_moment().await;
    let reports = phone.reports::<WorkspaceList>(&list);
    assert!(
        reports.iter().all(|list| has_shop(list.as_ref().unwrap())),
        "it never disappears"
    );

    let mut laptop = Device::of(&app, &ayu).await;
    laptop.workspace_id = id.clone();
    laptop.shows(&["Rice"]).await;
    phone.workspace_id = id;
    phone.shows(&["Rice"]).await;
    assert!(phone.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workspace_whose_answer_was_lost_is_made_once() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    phone.server.network(Network::LosesAnswers);
    let request = CreateRequest {
        name: "Toko".into(),
        id: Some(Uuid::now_v7().to_string()),
    };
    phone.call::<Workspace>("workspaces/Create", request).await.unwrap();
    a_moment().await;
    phone.online().await;
    phone.settled().await;
    let laptop = Device::of(&app, &ayu).await;
    let list: WorkspaceList = laptop.call("workspaces/List", ListRequest {}).await.unwrap();
    assert_eq!(list.items.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_workspace_is_remembered_until_it_is_gone() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let shop = app.shared_workspace(&ayu, &budi).await;
    let mut his = Device::of(&app, &budi).await;
    let here = his.watch("sync/Here", HereRequest {});
    his.sees(&here, "his own at first", |place: &Place| {
        place.workspace_id == budi.workspace_id
    })
    .await;
    let choose = ChooseRequest {
        workspace_id: shop.clone(),
    };
    his.call::<Place>("sync/Choose", choose).await.unwrap();
    his.sees(&here, "the shop", |place: &Place| place.workspace_id == shop)
        .await;
    his.offline().await;
    his.restart();
    let here = his.watch("sync/Here", HereRequest {});
    his.sees(&here, "still the shop", |place: &Place| place.workspace_id == shop)
        .await;
    app.remove_member(&ayu, &shop, &budi).await;
    his.online().await;
    his.sees(&here, "his own again", |place: &Place| {
        place.workspace_id == budi.workspace_id
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn who_was_in_a_workspace_is_erased_with_it() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let shop = app.shared_workspace(&ayu, &budi).await;
    let his = Device::of(&app, &budi).await;
    let request = MembersRequest {
        workspace_id: shop.clone(),
    };
    let watch = his.watch("workspaces/Members", request);
    his.sees(&watch, "both", |list: &MemberList| list.items.len() == 2)
        .await;
    app.remove_member(&ayu, &shop, &budi).await;
    until("he is told", async || {
        matches!(his.reports::<MemberList>(&watch).last(), Some(Err(_)))
    })
    .await;
    until("nothing of it is left in the files", async || {
        let files = std::fs::read_dir(his.folder.path()).unwrap();
        let mut contents = files.map(|file| std::fs::read(file.unwrap().path()).unwrap());
        !contents.any(|bytes| bytes.windows(15).any(|part| part == b"ayu@example.com"))
    })
    .await;
}

async fn restore(device: &Device, agent: &Agent) -> Agent {
    let request = RestoreAgent { id: agent.id.clone() };
    device.call("agents/Restore", request).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn undoing_a_deletion_that_was_never_sent_sends_nothing() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    let sent = phone.create("sent").await;
    phone.settled().await;
    phone.offline().await;
    // Blocks the line, so what follows is never tried.
    phone.create("first").await;
    until("the first was tried", async || phone.server.requests() > 0).await;
    let never_sent = phone.create("never sent").await;
    phone.retitle(&never_sent, "never sent, edited").await.unwrap();
    phone.retitle(&sent, "sent, edited").await.unwrap();
    assert_eq!(phone.status().await.unsent, 4);
    phone.delete(&never_sent).await.unwrap();
    phone.delete(&sent).await.unwrap();
    assert_eq!(phone.titles().await, ["first"]);
    assert_eq!(restore(&phone, &never_sent).await.name, "never sent, edited");
    assert_eq!(restore(&phone, &sent).await.name, "sent, edited");
    assert_eq!(phone.status().await.unsent, 4, "the same as before");
    phone.online().await;
    phone.settled().await;
    let mut server = on_server(&app).await;
    server.sort();
    assert_eq!(
        server,
        [
            ("first".into(), 1, false),
            ("never sent, edited".into(), 2, false),
            ("sent, edited".into(), 2, false)
        ]
    );
    assert!(phone.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn undoing_a_deletion_that_was_sent_brings_unsent_edits_back() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mut phone = Device::of(&app, &ayu).await;
    let note = phone.create("Milk").await;
    phone.settled().await;
    phone.offline().await;
    phone.create("blocks the line").await;
    phone.retitle(&note, "Oat milk").await.unwrap();
    phone.delete(&note).await.unwrap();
    phone.online().await;
    phone.settled().await;
    until("the server has the deletion", async || {
        on_server(&app).await.iter().any(|row| row.2)
    })
    .await;
    phone.offline().await;
    phone.restart();
    assert_eq!(restore(&phone, &note).await.name, "Oat milk");
    assert_eq!(restore(&phone, &note).await.name, "Oat milk", "twice is fine");
    phone.online().await;
    phone.settled().await;
    until("it is back with the edit", async || {
        on_server(&app).await.contains(&("Oat milk".into(), 4, false))
    })
    .await;
    assert!(phone.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_role_shows_on_a_screen_that_is_already_open() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let shop = app.shared_workspace(&ayu, &budi).await;
    let (hers, his) = (Device::of(&app, &ayu).await, Device::of(&app, &budi).await);
    let request = MembersRequest {
        workspace_id: shop.clone(),
    };
    let watch = his.watch("workspaces/Members", request);
    let role = |list: &MemberList| {
        list.items
            .iter()
            .find(|member| member.user_id == budi.user_id)
            .map(|member| member.role())
    };
    his.sees(&watch, "his role", |list: &MemberList| role(list) == Some(Role::Member))
        .await;
    a_moment().await;
    let request = ChangeRoleRequest {
        workspace_id: shop.clone(),
        user_id: budi.user_id.clone(),
        role: Role::Admin.into(),
    };
    hers.call::<Done>("workspaces/ChangeRole", request).await.unwrap();
    his.sees(&watch, "his new role", |list: &MemberList| {
        role(list) == Some(Role::Admin)
    })
    .await;
}

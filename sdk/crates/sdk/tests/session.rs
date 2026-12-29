mod common;

use common::*;
use foundation_proto::accounts::{
    Done, MeRequest, OptionsRequest, Session, SignInOptions, SignInWithGoogleRequest, SignOutRequest, User,
};
use foundation_proto::agents::{Agent, AgentList, ListAgents, RestoreAgent};
use foundation_proto::sync::event;
use foundation_proto::workspaces::{CreateRequest, Invitation, InviteRequest, ListRequest, Workspace, WorkspaceList};
use foundation_test_support::{Person, google, new_device};

fn files(device: &Device) -> usize {
    std::fs::read_dir(device.folder.path()).unwrap().count()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_app_never_sees_tokens() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::signed_out(&app, &ayu).await;
    let session = phone.sign_in(&ayu).await.unwrap();
    assert_eq!(session.user.unwrap().email, "ayu@example.com");
    assert!(session.access_token.is_empty() && session.refresh_token.is_empty());
    let answer = phone.call::<Done>("accounts/Refresh", SignOutRequest {}).await;
    assert!(answer.is_err(), "swapping tokens is the SDK's business");
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_in_with_google_is_signing_in() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@gmail.com").await;
    let phone = Device::signed_out(&app, &ayu).await;
    let options: SignInOptions = phone.call("accounts/Options", OptionsRequest {}).await.unwrap();
    assert!(options.google_page.ends_with("/google"));

    let request = SignInWithGoogleRequest {
        code: google::confirmed(&app, "ayu@gmail.com", "kept on the phone").await,
        verifier: "kept on the phone".into(),
        device: new_device(),
    };
    let session: Session = phone.call("accounts/SignInWithGoogle", request).await.unwrap();
    assert!(session.access_token.is_empty() && session.refresh_token.is_empty());
    assert!(phone.status().await.signed_in);
    phone.create("Milk").await;
    phone.settled().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_changes_nothing() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::signed_out(&app, &ayu).await;
    let wrong = Person {
        password: "not the password".into(),
        ..ayu
    };
    assert_eq!(phone.sign_in(&wrong).await.unwrap_err().key, "wrong_credentials");
    assert!(!phone.status().await.signed_in);
    let request = ListAgents::default();
    assert_eq!(
        phone.call::<AgentList>("agents/List", request).await.unwrap_err().key,
        "signed_out"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_out_erases_the_device() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mut phone = Device::of(&app, &ayu).await;
    phone.create("Milk").await;
    phone.settled().await;
    assert!(files(&phone) > 0);
    phone.call::<Done>("accounts/SignOut", SignOutRequest {}).await.unwrap();
    assert!(!phone.status().await.signed_in);
    assert_eq!(files(&phone), 0);
    assert!(phone.secrets.0.lock().unwrap().is_empty());
    phone.restart();
    assert!(!phone.status().await.signed_in);
    phone.sign_in(&ayu).await.unwrap();
    phone.shows(&["Milk"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_signed_out_from_elsewhere_finds_out_at_once_and_keeps_unsent_work() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    phone.offline().await;
    phone.create("not sent yet").await;
    app.sign_out_other_devices(&ayu).await;
    phone.online().await;
    until("it is signed out", async || !phone.status().await.signed_in).await;
    let events = phone.events.0.lock().unwrap().clone();
    let mut statuses = events.iter().rev().filter_map(|event| match event {
        event::Kind::Status(status) => Some(status),
        _ => None,
    });
    assert!(statuses.next().is_some_and(|status| !status.signed_in));
    phone.sign_in(&ayu).await.unwrap();
    phone.settled().await;
    assert_eq!(on_server(&app).await, [("not sent yet".into(), 1, false)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_access_token_is_fetched_when_needed() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mut phone = Device::of(&app, &ayu).await;
    phone.close();
    phone.expire_access_token();
    phone.restart();
    let calls = (0..5).map(|_| phone.call::<User>("accounts/Me", MeRequest {}));
    for answer in futures::future::join_all(calls).await {
        assert_eq!(answer.unwrap().email, "ayu@example.com");
    }
    phone.settled().await;
    // Her first one, the one from signing in, and a single new one for everything at once.
    assert_eq!(app.refresh_tokens().await, 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn some_answers_are_kept_for_offline_and_the_rest_say_so() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    phone.call::<User>("accounts/Me", MeRequest {}).await.unwrap();
    phone
        .call::<Workspace>(
            "workspaces/Create",
            CreateRequest {
                name: "Toko".into(),
                id: None,
            },
        )
        .await
        .unwrap();
    phone
        .call::<WorkspaceList>("workspaces/List", ListRequest {})
        .await
        .unwrap();
    let note = phone.create("Milk").await;
    phone.settled().await;
    phone.delete(&note).await.unwrap();
    phone.settled().await;
    phone.offline().await;
    assert_eq!(
        phone.call::<User>("accounts/Me", MeRequest {}).await.unwrap().email,
        "ayu@example.com"
    );
    let list = phone
        .call::<WorkspaceList>("workspaces/List", ListRequest {})
        .await
        .unwrap();
    assert_eq!(list.items.len(), 2);
    let request = InviteRequest {
        workspace_id: list.items[1].id.clone(),
        email: "budi@example.com".into(),
        ..InviteRequest::default()
    };
    let invited = phone.call::<Invitation>("workspaces/Invite", request).await;
    assert_eq!(invited.unwrap_err().key, "offline");
    let restore = RestoreAgent { id: note.id };
    phone.call::<Agent>("agents/Restore", restore).await.unwrap();
    phone.shows(&["Milk"]).await;
    phone.online().await;
    phone.settled().await;
    assert_eq!(on_server(&app).await, [("Milk".into(), 3, false)]);
    phone.shows(&["Milk"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_shared_workspace_is_heard_without_a_restart() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let (hers, mut his) = (Device::of(&app, &ayu).await, Device::of(&app, &budi).await);
    let shop = app.shared_workspace(&ayu, &budi).await;
    hers.create_in(&shop, "Rice").await;
    his.workspace_id = shop.clone();
    his.shows(&["Rice"]).await;
    his.settled().await;
    hers.create_in(&shop, "Eggs").await;
    his.shows(&["Rice", "Eggs"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_database_is_downloaded_again() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mut phone = Device::of(&app, &ayu).await;
    phone.create("Milk").await;
    phone.settled().await;
    phone.close();
    let path = phone.folder.path().join(format!("{}.db", ayu.user_id));
    std::fs::write(&path, vec![7; 8192]).unwrap();
    let _ = std::fs::remove_file(path.with_extension("db-wal"));
    phone.restart();
    phone.shows(&["Milk"]).await;
}

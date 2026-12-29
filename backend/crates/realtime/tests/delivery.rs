//! From a write to the devices that should hear about it, through the real broker.

use std::time::Duration;

use foundation_core::topics;
use foundation_proto::accounts::{Done, SignOutDeviceRequest};
use foundation_proto::agents::{Agent, CreateAgent};
use foundation_proto::realtime::*;
use foundation_proto::workspaces as ws;
use foundation_test_support::{Person, Setup, TestApp, app_with};
use prost::Message;
use rumqttc::{AsyncClient, Event, EventLoop, MqttOptions, Packet, QoS};
use uuid::Uuid;

async fn live() -> TestApp {
    app_with(Setup {
        live: true,
        ..Setup::default()
    })
    .await
}

async fn token(app: &TestApp, access_token: &str) -> Result<BrokerToken, String> {
    app.call("realtime/Token", Some(access_token), &TokenRequest {}).await
}

/// Connected and listening to everything its token allows.
async fn listen(app: &TestApp, access_token: &str) -> (AsyncClient, EventLoop) {
    let token = token(app, access_token).await.unwrap();
    let mut options = MqttOptions::new(&token.client_id, "127.0.0.1", 1893);
    options
        .set_credentials("device", &token.token)
        .set_keep_alive(Duration::from_secs(20));
    let (client, mut events) = AsyncClient::new(options, 100);
    for topic in &token.topics {
        client.subscribe(topic, QoS::AtLeastOnce).await.unwrap();
    }
    let mut left = token.topics.len();
    while left > 0 {
        left -= usize::from(matches!(
            events.poll().await.unwrap(),
            Event::Incoming(Packet::SubAck(_))
        ));
    }
    (client, events)
}

/// The next signal, or `None` when the connection ends.
async fn heard(events: &mut EventLoop) -> Option<(String, i64)> {
    let waiting = async {
        loop {
            match events.poll().await {
                Ok(Event::Incoming(Packet::Publish(message))) => {
                    return Some((message.topic, Signal::decode(message.payload).unwrap().seq));
                }
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("a signal")
}

async fn write_note(app: &TestApp, who: &Person, workspace: &str) {
    let request = CreateAgent {
        id: Uuid::now_v7().to_string(),
        name: "Atlas".into(),
        workspace_id: workspace.into(),
        ..Default::default()
    };
    let _: Agent = app
        .command("agents/Create", &who.access_token, Uuid::now_v7(), &request)
        .await
        .unwrap();
}

async fn changes(app: &TestApp, who: &Person, after_seq: i64) -> Result<ChangeList, String> {
    let request = ChangesRequest {
        workspace_id: who.workspace_id.clone(),
        after_seq,
    };
    app.call("realtime/Changes", Some(&who.access_token), &request).await
}

fn workspace_topic(id: &str) -> String {
    topics::workspace(id.parse().unwrap())
}

/// Ayu's shop, with Budi in it.
async fn shop(app: &TestApp, ayu: &Person, budi: &Person) -> String {
    let shop: ws::Workspace = app
        .call(
            "workspaces/Create",
            Some(&ayu.access_token),
            &ws::CreateRequest {
                name: "Toko".into(),
                id: None,
            },
        )
        .await
        .unwrap();
    let invite = ws::InviteRequest {
        workspace_id: shop.id.clone(),
        email: budi.email.clone(),
        role: ws::Role::Member.into(),
        language: "en".into(),
    };
    let invitation: ws::Invitation = app
        .call("workspaces/Invite", Some(&ayu.access_token), &invite)
        .await
        .unwrap();
    let accept = ws::AcceptInvitationRequest {
        invitation_id: invitation.id,
    };
    let _: ws::Workspace = app
        .call("workspaces/AcceptInvitation", Some(&budi.access_token), &accept)
        .await
        .unwrap();
    shop.id
}

#[tokio::test]
async fn a_write_reaches_everyone_in_the_workspace_and_nobody_else() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let eve = Person::sign_up(&app, "eve@example.com").await;
    let shop = shop(&app, &ayu, &budi).await;
    app.outbox_empty().await;
    let (_b, mut budi_hears) = listen(&app, &budi.access_token).await;
    let (_e, mut eve_hears) = listen(&app, &eve.access_token).await;

    write_note(&app, &ayu, &shop).await;
    assert_eq!(heard(&mut budi_hears).await, Some((workspace_topic(&shop), 1)));
    write_note(&app, &eve, &eve.workspace_id).await;
    assert_eq!(
        heard(&mut eve_hears).await,
        Some((workspace_topic(&eve.workspace_id), 1))
    );
}

#[tokio::test]
async fn numbers_have_no_gaps_when_many_write_at_once() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    futures::future::join_all((0..30).map(|_| write_note(&app, &ayu, &ayu.workspace_id))).await;
    let log = changes(&app, &ayu, 0).await.unwrap();
    assert_eq!(
        log.items.iter().map(|change| change.seq).collect::<Vec<_>>(),
        (1..=30).collect::<Vec<_>>()
    );
    app.outbox_empty().await;
}

#[tokio::test]
async fn signals_wait_while_the_broker_is_away() {
    let app = app_with(Setup {
        live: false,
        ..Setup::default()
    })
    .await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (_c, mut hears) = listen(&app, &ayu.access_token).await;
    write_note(&app, &ayu, &ayu.workspace_id).await;
    write_note(&app, &ayu, &ayu.workspace_id).await;
    app.start_worker();
    let mut last = 0;
    while last < 2 {
        last = heard(&mut hears).await.unwrap().1;
    }
    app.outbox_empty().await;
}

#[tokio::test]
async fn signing_a_device_out_ends_its_connection() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = ayu.second_device(&app).await;
    let (_a, mut still_here) = listen(&app, &ayu.access_token).await;
    let (_p, mut gone) = listen(&app, &phone.access_token).await;
    let request = SignOutDeviceRequest {
        id: phone.device_id.clone(),
    };
    let _: Done = app
        .call("accounts/SignOutDevice", Some(&ayu.access_token), &request)
        .await
        .unwrap();
    assert_eq!(heard(&mut gone).await, None);
    assert_eq!(token(&app, &phone.access_token).await.unwrap_err(), "signed_out");
    write_note(&app, &ayu, &ayu.workspace_id).await;
    assert_eq!(
        heard(&mut still_here).await,
        Some((workspace_topic(&ayu.workspace_id), 1))
    );
}

#[tokio::test]
async fn joining_and_leaving_a_workspace_changes_what_a_device_may_hear() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let (_b, mut budi_hears) = listen(&app, &budi.access_token).await;
    let shop = shop(&app, &ayu, &budi).await;
    assert_eq!(
        heard(&mut budi_hears).await,
        Some((topics::user(budi.user_id.parse().unwrap()), 0))
    );
    assert!(
        token(&app, &budi.access_token)
            .await
            .unwrap()
            .topics
            .contains(&workspace_topic(&shop))
    );

    let request = ws::RemoveMemberRequest {
        workspace_id: shop.clone(),
        user_id: budi.user_id.clone(),
    };
    let _: ws::Done = app
        .call("workspaces/RemoveMember", Some(&ayu.access_token), &request)
        .await
        .unwrap();
    while heard(&mut budi_hears).await.is_some() {}
    assert!(
        !token(&app, &budi.access_token)
            .await
            .unwrap()
            .topics
            .contains(&workspace_topic(&shop))
    );
}

#[tokio::test]
async fn catching_up_after_a_while() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    for _ in 0..5 {
        write_note(&app, &ayu, &ayu.workspace_id).await;
    }
    let missed = changes(&app, &ayu, 3).await.unwrap();
    assert_eq!((missed.items.len(), missed.latest_seq, missed.reload), (2, 5, false));
    let nothing = changes(&app, &ayu, 5).await.unwrap();
    assert!(nothing.items.is_empty() && !nothing.reload);
    // Before a full reload, and after the server's data went back in time.
    for after in [-1, 9] {
        let answer = changes(&app, &ayu, after).await.unwrap();
        assert!(
            answer.items.is_empty() && answer.reload && answer.latest_seq == 5,
            "{after}"
        );
    }

    sqlx::query("UPDATE changes SET created_at = now() - interval '31 days' WHERE seq <= 3")
        .execute(&app.db)
        .await
        .unwrap();
    app.clean_up().await;
    assert!(changes(&app, &ayu, 2).await.unwrap().reload);
    assert_eq!(changes(&app, &ayu, 3).await.unwrap().items.len(), 2);

    let eve = Person::sign_up(&app, "eve@example.com").await;
    let peek = ChangesRequest {
        workspace_id: ayu.workspace_id.clone(),
        after_seq: 0,
    };
    let answer: Result<ChangeList, _> = app.call("realtime/Changes", Some(&eve.access_token), &peek).await;
    assert_eq!(answer.unwrap_err(), "not_found");
}

#[tokio::test]
async fn a_long_log_comes_in_pages() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    sqlx::query(
        "INSERT INTO changes (workspace_id, seq, feature, entity_id, deleted, version)
         SELECT $1::uuid, n, 'agents', gen_random_uuid(), false, 1 FROM generate_series(1, 600) n",
    )
    .bind(&ayu.workspace_id)
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query("UPDATE workspaces SET change_seq = 600 WHERE id = $1::uuid")
        .bind(&ayu.workspace_id)
        .execute(&app.db)
        .await
        .unwrap();
    let first = changes(&app, &ayu, 0).await.unwrap();
    assert!(first.more && first.latest_seq == 600);
    let rest = changes(&app, &ayu, first.items.last().unwrap().seq).await.unwrap();
    assert!(!rest.more && first.items.len() + rest.items.len() == 600);
}

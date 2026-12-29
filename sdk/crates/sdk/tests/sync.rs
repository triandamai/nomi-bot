//! Several devices, a real server and a real broker. After everything has settled, they agree.

mod common;

use common::*;
use foundation_proto::agents::*;
use foundation_proto::sync::*;
use foundation_test_support::{Network, Person};
use prost::Message;

#[tokio::test(flavor = "multi_thread")]
async fn what_one_device_writes_appears_on_another() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    let note = phone.create("Milk").await;
    assert_eq!(phone.titles().await, ["Milk"], "it shows before the server has it");
    laptop.shows(&["Milk"]).await;
    phone.settled().await;
    laptop.retitle(&laptop.agent("Milk").await, "Oat milk").await.unwrap();
    phone.shows(&["Oat milk"]).await;
    phone.delete(&note).await.unwrap();
    laptop.shows(&[]).await;
    assert!(phone.problems().await.is_empty() && laptop.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn two_devices_that_were_offline_end_up_the_same() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    phone.offline().await;
    laptop.offline().await;
    for number in 1..=10 {
        let note = phone.create(&format!("phone {number}")).await;
        phone.retitle(&note, &format!("phone {number}!")).await.unwrap();
        laptop.create(&format!("laptop {number}")).await;
    }
    assert_eq!(phone.status().await.unsent, 20);
    phone.online().await;
    laptop.online().await;
    until("both have all twenty", async || {
        phone.titles().await.len() == 20 && phone.titles().await == laptop.titles().await
    })
    .await;
    phone.settled().await;
    let server = on_server(&app).await;
    assert_eq!(server.len(), 20, "nothing was lost or doubled");
    assert!(
        phone
            .titles()
            .await
            .iter()
            .all(|title| title.starts_with("laptop") || title.ends_with('!'))
    );
    assert!(phone.problems().await.is_empty() && laptop.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn lost_answers_do_not_repeat_or_lose_anything() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    phone.server.network(Network::LosesAnswers);
    let note = phone.create("Milk").await;
    phone.retitle(&note, "Oat milk").await.unwrap();
    until("the server has it", async || on_server(&app).await.len() == 1).await;
    phone.online().await;
    phone.settled().await;
    assert_eq!(on_server(&app).await, [("Oat milk".into(), 2, false)]);
    phone.shows(&["Oat milk"]).await;
    // The answer to an edit is lost, and the change arrives through the log first.
    phone.server.network(Network::LosesAnswers);
    phone.retitle(&phone.agent("Oat milk").await, "Soy milk").await.unwrap();
    until("the server has it", async || on_server(&app).await[0].1 == 3).await;
    phone.online().await;
    phone.settled().await;
    phone
        .retitle(&phone.agent("Soy milk").await, "Rice milk")
        .await
        .unwrap();
    phone.settled().await;
    assert_eq!(on_server(&app).await, [("Rice milk".into(), 4, false)]);
    assert!(phone.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_on_does_not_conflict_with_oneself() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    // The screen keeps the version it opened with, while each edit is sent.
    let opened = phone.create("M").await;
    for title in ["Mi", "Mil", "Milk"] {
        phone.retitle(&opened, title).await.unwrap();
        phone.settled().await;
    }
    assert_eq!(on_server(&app).await, [("Milk".into(), 4, false)]);
    assert!(phone.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_that_lost_is_kept_as_a_problem() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    phone.create("Milk").await;
    laptop.shows(&["Milk"]).await;
    phone.settled().await;
    phone.offline().await;
    let note = phone.agent("Milk").await;
    phone.retitle(&note, "Oat milk").await.unwrap();
    phone.retitle(&note, "Oat milk, two").await.unwrap();
    laptop.retitle(&laptop.agent("Milk").await, "Soy milk").await.unwrap();
    laptop.settled().await;
    phone.online().await;
    phone.shows(&["Soy milk"]).await;
    let problems = phone.problems().await;
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].key, "version_conflict");
    assert_eq!(
        Agent::decode(problems[0].record.as_slice()).unwrap().name,
        "Oat milk, two"
    );
    let _: Done = phone
        .call("sync/Dismiss", DismissRequest { id: problems[0].id })
        .await
        .unwrap();
    assert_eq!(phone.status().await.problems, 0);
    // Someone who opened the old text and saves only now is told at once.
    assert_eq!(phone.retitle(&note, "x").await.unwrap_err().key, "version_conflict");
}

// The table in section 5.1 of the design.

#[tokio::test(flavor = "multi_thread")]
async fn both_devices_delete_the_same_record() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    let note = phone.create("Milk").await;
    laptop.shows(&["Milk"]).await;
    phone.settled().await;
    phone.offline().await;
    laptop.offline().await;
    phone.delete(&note).await.unwrap();
    laptop.delete(&note).await.unwrap();
    laptop.delete(&note).await.expect("a second time is fine");
    phone.online().await;
    laptop.online().await;
    phone.settled().await;
    laptop.settled().await;
    assert_eq!(on_server(&app).await, [("Milk".into(), 2, true)]);
    assert!(phone.problems().await.is_empty() && laptop.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_wins_from_an_offline_edit_and_the_text_is_kept() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    let note = phone.create("Milk").await;
    laptop.shows(&["Milk"]).await;
    phone.settled().await;
    phone.offline().await;
    phone.retitle(&phone.agent("Milk").await, "Oat milk").await.unwrap();
    laptop.delete(&note).await.unwrap();
    laptop.settled().await;
    phone.online().await;
    phone.shows(&[]).await;
    let problems = phone.problems().await;
    assert_eq!((problems.len(), problems[0].key.as_str()), (1, "deleted"));
    assert_eq!(Agent::decode(problems[0].record.as_slice()).unwrap().name, "Oat milk");
    assert!(on_server(&app).await[0].2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_retried_create_does_not_bring_a_deleted_record_back() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    phone.server.network(Network::LosesAnswers);
    let note = phone.create("Milk").await;
    laptop.shows(&["Milk"]).await;
    phone.offline().await;
    laptop.delete(&note).await.unwrap();
    laptop.settled().await;
    phone.online().await;
    phone.settled().await;
    phone.shows(&[]).await;
    assert_eq!(on_server(&app).await, [("Milk".into(), 2, true)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn something_made_and_deleted_offline_is_never_sent() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mut phone = Device::of(&app, &ayu).await;
    // Closed, so that nothing is attempted: the first note is queued behind a stopped sync.
    phone.engine.as_ref().unwrap().set_active(false);
    phone.offline().await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let first = phone.create("first").await;
    until("the first was tried", async || phone.server.requests() > 0).await;
    let note = phone.create("Milk").await;
    phone.delete(&note).await.unwrap();
    assert_eq!(phone.status().await.unsent, 1, "only the first is left");
    phone.restart();
    phone.online().await;
    phone.settled().await;
    assert_eq!(on_server(&app).await, [("first".into(), 1, false)]);
    // One that may have arrived is deleted on the server too.
    phone.server.network(Network::LosesAnswers);
    let tried = phone.create("tried").await;
    until("the server has it", async || on_server(&app).await.len() == 2).await;
    phone.delete(&tried).await.unwrap();
    phone.delete(&first).await.unwrap();
    phone.online().await;
    phone.settled().await;
    assert_eq!(
        on_server(&app).await,
        [("first".into(), 2, true), ("tried".into(), 2, true)]
    );
    phone.shows(&[]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn leaving_a_workspace_erases_it_from_the_device() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let shop = app.shared_workspace(&ayu, &budi).await;
    let (hers, mut his) = (Device::of(&app, &ayu).await, Device::of(&app, &budi).await);
    his.workspace_id = shop.clone();
    hers.create_in(&shop, "Secret plan").await;
    his.shows(&["Secret plan"]).await;
    his.offline().await;
    his.create("never sent").await;
    app.remove_member(&ayu, &shop, &budi).await;
    his.online().await;
    his.shows(&[]).await;
    his.settled().await;
    until("nothing of it is left in the files", async || {
        let files = std::fs::read_dir(his.folder.path()).unwrap();
        let mut contents = files.map(|file| std::fs::read(file.unwrap().path()).unwrap());
        !contents.any(|bytes| bytes.windows(11).any(|part| part == b"Secret plan"))
    })
    .await;
    assert_eq!(on_server(&app).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_was_away_for_months_learns_about_deletions() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    let gone = phone.create("gone").await;
    phone.create("stays").await;
    laptop.shows(&["gone", "stays"]).await;
    phone.settled().await;
    phone.offline().await;
    phone.create("written on a mountain").await;
    laptop.delete(&gone).await.unwrap();
    laptop.create("new").await;
    laptop.settled().await;
    app.months_pass().await;
    phone.online().await;
    until("they agree", async || {
        phone.titles().await == laptop.titles().await && phone.titles().await.len() == 3
    })
    .await;
    let mut titles = phone.titles().await;
    titles.sort();
    assert_eq!(titles, ["new", "stays", "written on a mountain"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workspace_with_many_records_arrives_whole() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    app.add_agents(&ayu.workspace_id, 450).await;
    let phone = Device::of(&app, &ayu).await;
    until("all have arrived", async || phone.titles().await.len() == 450).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_works_without_live_updates_and_after_a_restart() {
    // No worker passes signals on here.
    let app = server(false).await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let mut phone = Device::of(&app, &ayu).await;
    phone.offline().await;
    phone.create("Milk").await;
    phone.restart();
    assert_eq!(phone.titles().await, ["Milk"], "it is still there");
    phone.online().await;
    phone.settled().await;
    assert_eq!(on_server(&app).await, [("Milk".into(), 1, false)]);
}

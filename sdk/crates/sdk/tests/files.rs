//! Files: shown at once, sent when possible, never sent twice, and there offline once opened.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::*;
use foundation_engine::SdkError;
use foundation_proto::accounts;
use foundation_proto::file_transfers::*;
use foundation_proto::files::{DeleteFile, DeletedFile};
use foundation_proto::projects::{Project, RestoreProject};
use foundation_test_support::{Person, Setup, StorageLine, TestApp};
use uuid::Uuid;

const MIB: usize = 1024 * 1024;

struct World {
    app: TestApp,
    line: StorageLine,
    ayu: Person,
}

/// A server whose way to storage can break.
async fn world() -> World {
    let line = StorageLine::open().await;
    let app = server_with(Setup {
        live: true,
        storage: Some(line.settings()),
        ..Setup::default()
    })
    .await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    World { app, line, ayu }
}

fn bytes(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at * 31 + at / 251) as u8).collect()
}

fn picture() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    let picture = image::RgbImage::from_pixel(800, 600, image::Rgb([200, 30, 30]));
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// The files of one note, as its screen shows them.
struct Screen<'a> {
    device: &'a Device,
    note: Project,
    watch: String,
}

impl<'a> Screen<'a> {
    async fn open(device: &'a Device, note: &Project) -> Self {
        let request = ListTransfers {
            workspace_id: note.workspace_id.clone(),
            owner_id: note.id.clone(),
        };
        let screen = Self {
            device,
            note: note.clone(),
            watch: device.watch("file_transfers/List", request),
        };
        screen
            .sees("it knows whether files can be added", |list| list.can_add)
            .await;
        screen
    }

    async fn sees(&self, what: &str, right: impl Fn(&TransferList) -> bool) {
        self.device.sees(&self.watch, what, right).await;
    }

    fn shown(&self) -> Vec<Transfer> {
        let reports = self.device.reports::<TransferList>(&self.watch);
        reports.last().cloned().and_then(Result::ok).unwrap_or_default().items
    }

    async fn state(&self, state: TransferState) -> Transfer {
        self.sees(&format!("{state:?}"), |list| {
            list.items.len() == 1 && list.items[0].state() == state
        })
        .await;
        self.shown().remove(0)
    }

    async fn add_from(&self, path: &Path, name: &str, take: bool) -> Result<Transfer, SdkError> {
        let request = AddFile {
            id: Uuid::now_v7().to_string(),
            workspace_id: self.note.workspace_id.clone(),
            owner_feature: "projects".into(),
            owner_id: self.note.id.clone(),
            path: path.to_str().unwrap().into(),
            name: name.into(),
            r#type: "image/png".into(),
            take,
        };
        self.device.call("file_transfers/Add", request).await
    }

    async fn add(&self, name: &str, bytes: &[u8]) -> Result<Transfer, SdkError> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("picked");
        std::fs::write(&path, bytes).unwrap();
        // The folder is gone afterwards, like what a picker hands over.
        self.add_from(&path, name, false).await
    }

    async fn asks<Answer: prost::Message + Default>(&self, method: &str, id: &str) -> Result<Answer, SdkError> {
        let request = TransferRequest { id: id.into() };
        self.device.call(&format!("file_transfers/{method}"), request).await
    }
}

fn id(transfer: &Transfer) -> String {
    transfer.stored.as_ref().unwrap().id.clone()
}

/// Leaves no room in the workspace, which a device can't know.
async fn fill(app: &TestApp, person: &Person) {
    app.execute(&format!(
        "INSERT INTO files (id, workspace_id, owner_feature, owner_id, name, type, size)
         VALUES ('{}', '{}', 'projects', '{}', 'big', '', {})",
        Uuid::now_v7(),
        person.workspace_id,
        Uuid::now_v7(),
        40 * MIB
    ))
    .await;
}

/// Every file in the device's own folders.
fn on_disk(device: &Device) -> Vec<PathBuf> {
    fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                walk(&entry.path(), found);
            } else {
                found.push(entry.path());
            }
        }
    }
    let mut found = Vec::new();
    walk(
        &device.folder.path().join(format!("{}.files", device.user_id)),
        &mut found,
    );
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_added_offline_is_there_at_once_and_reaches_the_other_device() {
    let World { app, line, ayu } = world().await;
    let mut phone = Device::of(&app, &ayu).await;
    let laptop = Device::of(&app, &ayu).await;
    let note = phone.create_project("Holiday").await;
    phone.settled().await;
    drop(Screen::open(&phone, &note).await);
    phone.offline().await;
    let screen = Screen::open(&phone, &note).await;
    let added = screen.add("beach.png", &picture()).await.unwrap();
    assert!(added.here && !added.preview_path.is_empty());
    assert_eq!(added.state(), TransferState::Waiting);
    let opened: OpenedFile = screen.asks("Open", &id(&added)).await.unwrap();
    assert!(opened.path.ends_with("beach.png"));
    assert!(std::fs::read(&opened.path).unwrap() == picture());

    // The app is closed before anything was sent.
    drop(screen);
    phone.restart();
    let screen = Screen::open(&phone, &note).await;
    screen.state(TransferState::Waiting).await;
    phone.online().await;
    screen.state(TransferState::Ready).await;

    laptop.shows_projects(&["Holiday"]).await;
    let there = Screen::open(&laptop, &laptop.project("Holiday").await).await;
    there
        .sees("the small picture arrives by itself", |list| {
            list.items.len() == 1 && !list.items[0].preview_path.is_empty()
        })
        .await;
    let seen = there.state(TransferState::Ready).await;
    assert!(!seen.here, "only fetched when someone opens it");
    let opened: OpenedFile = there.asks("Open", &id(&seen)).await.unwrap();
    assert!(std::fs::read(&opened.path).unwrap() == picture());

    // From now on without a connection too.
    laptop.offline().await;
    line.set_down(true);
    let again: OpenedFile = there.asks("Open", &id(&seen)).await.unwrap();
    assert_eq!(again, opened);
    there.sees("it says so", |list| list.items[0].here).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_that_stands_still_shows_how_far_it_came() {
    let World { app, line, ayu } = world().await;
    let phone = Device::of(&app, &ayu).await;
    let note = phone.create_project("Film").await;
    phone.settled().await;
    let screen = Screen::open(&phone, &note).await;
    line.sent();
    line.hold_after(9 * MIB as i64);
    screen.add("film.mp4", &bytes(18 * MIB)).await.unwrap();
    screen
        .sees("half of it has gone", |list| {
            list.items.len() == 1 && list.items[0].percent >= 49
        })
        .await;
    line.go_on();
    screen.state(TransferState::Ready).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_upload_continues_and_nothing_waits_for_it() {
    let World { app, line, ayu } = world().await;
    let mut phone = Device::of(&app, &ayu).await;
    let note = phone.create_project("Film").await;
    phone.settled().await;
    let screen = Screen::open(&phone, &note).await;
    let film = bytes(18 * MIB);
    line.sent();
    // Two parts go at a time, so at least one of them has arrived by then.
    line.break_after(17 * MIB as i64);
    // Here it can all go out before a screen could show anything.
    line.hold_after(9 * MIB as i64);
    screen.add("film.mp4", &film).await.unwrap();
    screen
        .sees("it moves", |list| {
            list.items.iter().any(|transfer| transfer.percent > 0)
        })
        .await;
    line.go_on();
    until("the line broke", async || line.is_down()).await;

    // The rest goes on meanwhile.
    phone.create("Milk").await;
    phone.settled().await;
    let mut seen: Vec<i32> = Vec::new();
    for list in phone.reports::<TransferList>(&screen.watch).into_iter().flatten() {
        seen.extend(list.items.iter().map(|transfer| transfer.percent));
    }
    assert!(seen.iter().any(|percent| *percent > 0), "progress shows: {seen:?}");
    assert_eq!(phone.status().await.problems, 0);

    drop(screen);
    phone.close();
    let first = line.sent();
    line.set_down(false);
    phone.restart();
    let screen = Screen::open(&phone, &note).await;
    let _ = screen.state(TransferState::Ready).await;
    let second = line.sent();
    assert!(first + second < 36 * MIB as i64, "sent {first} and then {second}");
    assert!(second < 11 * MIB as i64, "only what was missing: {second}");

    let laptop = Device::of(&app, &ayu).await;
    let there = Screen::open(&laptop, &note).await;
    let seen = there.state(TransferState::Ready).await;
    let opened: OpenedFile = there.asks("Open", &id(&seen)).await.unwrap();
    assert!(std::fs::read(opened.path).unwrap() == film);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_note_arrives_before_its_file() {
    let World { app, line, ayu } = world().await;
    let phone = Device::of(&app, &ayu).await;
    let laptop = Device::of(&app, &ayu).await;
    let note = phone.create_project("Holiday").await;
    phone.settled().await;
    line.set_down(true);
    let screen = Screen::open(&phone, &note).await;
    screen.add("beach.png", &picture()).await.unwrap();
    laptop.shows_projects(&["Holiday"]).await;
    let there = Screen::open(&laptop, &note).await;
    let coming = there.state(TransferState::Coming).await;
    let early: Result<OpenedFile, _> = there.asks("Open", &id(&coming)).await;
    assert_eq!(early.unwrap_err().key, "file_not_ready");
    line.set_down(false);
    there.state(TransferState::Ready).await;

    // A download that breaks leaves nothing that looks complete.
    line.set_down(true);
    let broken: Result<OpenedFile, _> = there.asks("Open", &id(&coming)).await;
    assert_eq!(broken.unwrap_err().key, "offline");
    assert!(!there.state(TransferState::Ready).await.here);
    line.set_down(false);
    there.asks::<OpenedFile>("Open", &id(&coming)).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_server_does_not_take_shows_on_the_note() {
    let World { app, ayu, line: _line } = world().await;
    let phone = Device::of(&app, &ayu).await;
    let note = phone.create_project("Film").await;
    phone.settled().await;
    let screen = Screen::open(&phone, &note).await;
    let empty = screen.add("empty", &[]).await;
    assert_eq!(empty.unwrap_err().key, "file_empty");
    let large = screen.add("large", &bytes(20 * MIB + 1)).await;
    assert_eq!(large.unwrap_err().key, "file_too_large");
    assert!(on_disk(&phone).is_empty(), "nothing is copied for that");

    fill(&app, &ayu).await;
    screen.add("beach.png", &picture()).await.unwrap();
    let failed = screen.state(TransferState::Failed).await;
    assert_eq!(failed.problem, "workspace_full");
    assert_eq!(phone.status().await.problems, 0, "it isn't told twice");

    app.execute("DELETE FROM files").await;
    screen.asks::<Transfer>("Retry", &id(&failed)).await.unwrap();
    screen.state(TransferState::Ready).await;

    screen.asks::<Done>("Remove", &id(&failed)).await.unwrap();
    screen.sees("it is gone", |list| list.items.is_empty()).await;
    let back: Transfer = screen.asks("Restore", &id(&failed)).await.unwrap();
    assert!(back.here, "the copy was kept for this");
    screen.state(TransferState::Ready).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_file_can_be_removed_for_good() {
    let World { app, ayu, line: _line } = world().await;
    let mut phone = Device::of(&app, &ayu).await;
    let note = phone.create_project("Holiday").await;
    phone.settled().await;
    let screen = Screen::open(&phone, &note).await;
    fill(&app, &ayu).await;
    screen.add("beach.png", &picture()).await.unwrap();
    let failed = screen.state(TransferState::Failed).await;
    drop(screen);
    phone.restart();
    let screen = Screen::open(&phone, &note).await;
    screen.state(TransferState::Failed).await;
    assert_eq!(on_disk(&phone).len(), 2, "it isn't lost while it waits for an answer");
    screen.asks::<Done>("Remove", &id(&failed)).await.unwrap();
    screen.sees("it is gone", |list| list.items.is_empty()).await;
    assert!(on_disk(&phone).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn undoing_a_note_brings_its_files_along() {
    let World { app, ayu, line: _line } = world().await;
    let phone = Device::of(&app, &ayu).await;
    phone.offline().await;
    // None of it was ever sent.
    let note = phone.create_project("Holiday").await;
    let screen = Screen::open(&phone, &note).await;
    screen.add("beach.png", &picture()).await.unwrap();
    phone.delete_project(&note).await.unwrap();
    let request = RestoreProject { id: note.id.clone() };
    phone.call::<Project>("projects/Restore", request).await.unwrap();
    phone.online().await;
    screen.state(TransferState::Ready).await;
    assert!(phone.problems().await.is_empty());

    // And when it stays deleted, nobody hears about the file.
    phone.offline().await;
    let other = phone.create_project("Never mind").await;
    let screen = Screen::open(&phone, &other).await;
    screen.add("beach.png", &picture()).await.unwrap();
    phone.delete_project(&other).await.unwrap();
    phone.online().await;
    phone.settled().await;
    assert!(phone.problems().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_deleted_elsewhere_disappears_with_its_copy() {
    let World { app, ayu, line: _line } = world().await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    let note = phone.create_project("Holiday").await;
    let screen = Screen::open(&phone, &note).await;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("copy.png");
    std::fs::write(&path, picture()).unwrap();
    screen.add_from(&path, "beach.png", true).await.unwrap();
    assert!(!path.exists(), "it was moved");
    let done = screen.state(TransferState::Ready).await;
    assert_eq!(on_disk(&phone).len(), 2);

    laptop.shows_projects(&["Holiday"]).await;
    let there = Screen::open(&laptop, &note).await;
    there.state(TransferState::Ready).await;
    let gone = DeleteFile { id: id(&done) };
    laptop.call::<DeletedFile>("files/Delete", gone).await.unwrap();
    screen.sees("it is gone", |list| list.items.is_empty()).await;
    until("its copy is erased", async || on_disk(&phone).is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn copies_are_erased_with_the_workspace_and_when_signing_out() {
    let World { app, ayu, line: _line } = world().await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let shop = app.shared_workspace(&ayu, &budi).await;
    let phone = Device::of(&app, &budi).await;
    let (own, shared) = (
        phone.create_project("Own").await,
        phone.create_project_in(&shop, "Shared").await,
    );
    phone.settled().await;
    for note in [&own, &shared] {
        let screen = Screen::open(&phone, note).await;
        screen.add("beach.png", &picture()).await.unwrap();
        screen.state(TransferState::Ready).await;
    }
    assert_eq!(on_disk(&phone).len(), 4);
    app.remove_member(&ayu, &shop, &budi).await;
    until("the workspace's files are gone", async || on_disk(&phone).len() == 2).await;
    assert!(
        on_disk(&phone)
            .iter()
            .all(|path| !path.to_str().unwrap().contains(&shop))
    );

    phone
        .call::<accounts::Done>("accounts/SignOut", accounts::SignOutRequest {})
        .await
        .unwrap();
    assert!(on_disk(&phone).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_storage_nothing_can_be_added() {
    let app = server_with(Setup {
        live: true,
        storage: None,
        ..Setup::default()
    })
    .await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    let note = phone.create_project("Holiday").await;
    let request = ListTransfers {
        workspace_id: note.workspace_id.clone(),
        owner_id: note.id.clone(),
    };
    let watch = phone.watch("file_transfers/List", request);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let reports = phone.reports::<TransferList>(&watch);
    assert!(!reports.is_empty() && reports.iter().flatten().all(|list| !list.can_add));
}

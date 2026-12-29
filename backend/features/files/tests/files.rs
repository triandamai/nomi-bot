use std::time::Duration;

use foundation_core::{config, http_client};
use foundation_proto::files::*;
use foundation_proto::projects::{CreateProject, DeleteProject, DeletedProject, Project, RestoreProject};
use foundation_proto::realtime::{ChangeList, ChangesRequest};
use foundation_test_support::{Person, Setup, TestApp, app, app_with, storage_settings};
use md5::{Digest, Md5};
use prost::Message;
use reqwest::Response;
use uuid::Uuid;

const MIB: usize = 1024 * 1024;
const PART: usize = 8 * MIB;
const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];

async fn write<Request: Message, Answer: Message + Default>(
    app: &TestApp,
    who: &Person,
    method: &str,
    request: Request,
) -> Result<Answer, String> {
    app.command(method, &who.access_token, Uuid::now_v7(), &request).await
}

async fn note(app: &TestApp, who: &Person) -> Project {
    let request = CreateProject {
        id: Uuid::now_v7().to_string(),
        name: "Holiday".into(),
        workspace_id: who.workspace_id.clone(),
        ..Default::default()
    };
    write(app, who, "projects/Create", request).await.unwrap()
}

fn draft(note: &Project, name: &str, kind: &str, size: usize) -> CreateFile {
    CreateFile {
        id: Uuid::now_v7().to_string(),
        workspace_id: note.workspace_id.clone(),
        owner_feature: "projects".into(),
        owner_id: note.id.clone(),
        name: name.into(),
        r#type: kind.into(),
        size: size as i64,
    }
}

async fn create(app: &TestApp, who: &Person, note: &Project, size: usize) -> Result<StoredFile, String> {
    write(app, who, "files/Create", draft(note, "a.png", "image/png", size)).await
}

fn bytes(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at * 31 + at / 251) as u8).collect()
}

fn ask(file: &StoredFile, bytes: &[u8]) -> UploadFile {
    UploadFile {
        id: file.id.clone(),
        parts: bytes.chunks(PART).map(|part| Md5::digest(part).to_vec()).collect(),
    }
}

async fn links(app: &TestApp, who: &Person, file: &StoredFile, bytes: &[u8]) -> Result<Vec<PartLink>, String> {
    let links: UploadLinks = write(app, who, "files/Upload", ask(file, bytes)).await?;
    Ok(links.parts)
}

async fn send(link: &PartLink, bytes: &[u8]) -> Response {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let part = bytes.chunks(PART).nth(link.number as usize - 1).unwrap().to_vec();
    http_client(Duration::from_secs(20))
        .unwrap()
        .put(&link.url)
        .header("content-md5", STANDARD.encode(Md5::digest(&part)))
        .body(part)
        .send()
        .await
        .unwrap()
}

async fn finish(app: &TestApp, who: &Person, file: &StoredFile, preview: Option<&[u8]>) -> Result<StoredFile, String> {
    let request = FinishFile {
        id: file.id.clone(),
        preview: preview.map(Into::into),
    };
    write(app, who, "files/Finish", request).await
}

/// A file with its bytes in place.
async fn upload(app: &TestApp, who: &Person, request: CreateFile, bytes: &[u8]) -> StoredFile {
    let file: StoredFile = write(app, who, "files/Create", request).await.unwrap();
    for link in links(app, who, &file, bytes).await.unwrap() {
        assert!(send(&link, bytes).await.status().is_success());
    }
    finish(app, who, &file, Some(JPEG)).await.unwrap()
}

async fn delete(app: &TestApp, who: &Person, file: &StoredFile) -> Result<DeletedFile, String> {
    write(app, who, "files/Delete", DeleteFile { id: file.id.clone() }).await
}

async fn restore(app: &TestApp, who: &Person, file: &StoredFile) -> Result<StoredFile, String> {
    write(app, who, "files/Restore", RestoreFile { id: file.id.clone() }).await
}

async fn list(app: &TestApp, who: &Person, workspace: &str) -> Result<Vec<String>, String> {
    let request = ListFiles {
        workspace_id: workspace.into(),
        ..Default::default()
    };
    let list: FileList = app.call("files/List", Some(&who.access_token), &request).await?;
    Ok(list.items.into_iter().map(|file| file.id).collect())
}

async fn open(app: &TestApp, who: &Person, file: &StoredFile, previews: bool) -> Result<Option<Response>, String> {
    let request = LinkFiles {
        workspace_id: file.workspace_id.clone(),
        ids: vec![file.id.clone()],
        previews,
    };
    let links: FileLinks = app.call("files/Links", Some(&who.access_token), &request).await?;
    let client = http_client(Duration::from_secs(20)).unwrap();
    Ok(match links.items.first() {
        Some(link) => Some(client.get(&link.url).send().await.unwrap()),
        None => None,
    })
}

async fn age(app: &TestApp, table: &str, column: &str, id: &str) {
    app.execute(&format!(
        "UPDATE {table} SET {column} = now() - interval '31 days' WHERE id = '{id}'"
    ))
    .await;
}

#[tokio::test]
async fn a_large_file_is_sent_in_parts_and_opened_again() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(PART + 1000));
    let file: StoredFile = write(
        &app,
        &ayu,
        "files/Create",
        draft(&note, "été.png", "image/png", sent.len()),
    )
    .await
    .unwrap();
    assert_eq!((file.version, file.ready, file.name.as_str()), (1, false, "été.png"));
    assert!(open(&app, &ayu, &file, false).await.unwrap().is_none());

    // The connection broke after the second part. Asking again gives what is missing.
    let first = links(&app, &ayu, &file, &sent).await.unwrap();
    assert_eq!(first.iter().map(|link| link.number).collect::<Vec<_>>(), [1, 2]);
    assert!(send(&first[1], &sent).await.status().is_success());
    assert_eq!(finish(&app, &ayu, &file, None).await.unwrap_err(), "file_incomplete");
    let left = links(&app, &ayu, &file, &sent).await.unwrap();
    assert_eq!(left.iter().map(|link| link.number).collect::<Vec<_>>(), [1]);
    assert!(send(&left[0], &sent).await.status().is_success());
    assert!(links(&app, &ayu, &file, &sent).await.unwrap().is_empty());

    let done = finish(&app, &ayu, &file, Some(JPEG)).await.unwrap();
    assert_eq!((done.version, done.ready, done.has_preview), (2, true, true));
    let opened = open(&app, &ayu, &done, false).await.unwrap().unwrap();
    assert_eq!(opened.headers()["content-type"], "image/png");
    assert!(opened.bytes().await.unwrap() == sent);
    let preview = open(&app, &ayu, &done, true).await.unwrap().unwrap();
    assert_eq!(preview.bytes().await.unwrap(), JPEG);
}

#[tokio::test]
async fn everything_can_be_repeated() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(1000));
    let request = draft(&note, "a.png", "image/png", sent.len());
    let (first, second): (Result<StoredFile, _>, Result<StoredFile, _>) = tokio::join!(
        write(&app, &ayu, "files/Create", request.clone()),
        write(&app, &ayu, "files/Create", request.clone()),
    );
    let file = first.unwrap();
    assert_eq!(second.unwrap(), file);

    // Two at once make one upload.
    let (first, second) = tokio::join!(links(&app, &ayu, &file, &sent), links(&app, &ayu, &file, &sent));
    assert!(first.is_ok() || second.is_ok());
    let link = links(&app, &ayu, &file, &sent).await.unwrap().remove(0);
    assert!(send(&link, &sent).await.status().is_success());

    let (first, second) = tokio::join!(finish(&app, &ayu, &file, None), finish(&app, &ayu, &file, None));
    assert_eq!(first.unwrap(), second.unwrap());
    let again = finish(&app, &ayu, &file, None).await.unwrap();
    assert_eq!((again.version, again.ready), (2, true));
    assert!(links(&app, &ayu, &file, &sent).await.unwrap().is_empty());
    assert!(!send(&link, &sent).await.status().is_success());

    assert_eq!(delete(&app, &ayu, &file).await.unwrap().version, 3);
    assert_eq!(delete(&app, &ayu, &file).await.unwrap().version, 3);
    let late: Result<StoredFile, _> = write(&app, &ayu, "files/Create", request).await;
    assert_eq!(late.unwrap_err(), "deleted");
    assert_eq!(restore(&app, &ayu, &file).await.unwrap().version, 4);
    assert_eq!(restore(&app, &ayu, &file).await.unwrap().version, 4);

    let request = ChangesRequest {
        workspace_id: ayu.workspace_id.clone(),
        after_seq: 0,
    };
    let log: ChangeList = app
        .call("realtime/Changes", Some(&ayu.access_token), &request)
        .await
        .unwrap();
    let seen: Vec<_> = log
        .items
        .iter()
        .filter(|change| change.feature == "files")
        .map(|change| change.version)
        .collect();
    assert_eq!(seen, [1, 2, 3, 4]);
}

#[tokio::test]
async fn an_upload_that_storage_forgot_starts_over() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(1000));
    let file = create(&app, &ayu, &note, sent.len()).await.unwrap();
    links(&app, &ayu, &file, &sent).await.unwrap();
    app.execute("UPDATE files SET upload = 'forgotten'").await;
    let again = links(&app, &ayu, &file, &sent).await.unwrap();
    assert!(send(&again[0], &sent).await.status().is_success());
    assert!(finish(&app, &ayu, &file, None).await.unwrap().ready);
}

#[tokio::test]
async fn a_file_put_together_just_before_the_server_stopped_is_finished() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(1000));
    let file = create(&app, &ayu, &note, sent.len()).await.unwrap();
    let link = links(&app, &ayu, &file, &sent).await.unwrap().remove(0);
    let (upload,): (String,) = sqlx::query_as("SELECT upload FROM files")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert!(send(&link, &sent).await.status().is_success());
    finish(&app, &ayu, &file, None).await.unwrap();
    // As if the last step hadn't happened.
    app.execute(&format!("UPDATE files SET ready = false, upload = '{upload}'"))
        .await;
    assert!(links(&app, &ayu, &file, &sent).await.unwrap().is_empty());
    assert!(finish(&app, &ayu, &file, None).await.unwrap().ready);
}

#[tokio::test]
async fn outsiders_see_nothing_and_members_cannot_send_for_each_other() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(1000));
    let waiting = create(&app, &ayu, &note, sent.len()).await.unwrap();
    let file = upload(&app, &ayu, draft(&note, "a.png", "image/png", sent.len()), &sent).await;

    for refused in [
        create(&app, &budi, &note, 10).await.map(drop),
        links(&app, &budi, &waiting, &sent).await.map(drop),
        finish(&app, &budi, &waiting, None).await.map(drop),
        delete(&app, &budi, &file).await.map(drop),
        restore(&app, &budi, &file).await.map(drop),
        open(&app, &budi, &file, false).await.map(drop),
        list(&app, &budi, &ayu.workspace_id).await.map(drop),
    ] {
        assert_eq!(refused.unwrap_err(), "not_found");
    }
    // Asking in the own workspace doesn't help either.
    let elsewhere = StoredFile {
        workspace_id: budi.workspace_id.clone(),
        ..file.clone()
    };
    assert!(open(&app, &budi, &elsewhere, false).await.unwrap().is_none());

    app.execute(&format!(
        "INSERT INTO memberships (workspace_id, user_id, role) VALUES ('{}', '{}', 'member')",
        ayu.workspace_id, budi.user_id
    ))
    .await;
    assert!(open(&app, &budi, &file, false).await.unwrap().is_some());
    assert_eq!(links(&app, &budi, &waiting, &sent).await.unwrap_err(), "forbidden");
    assert_eq!(finish(&app, &budi, &waiting, None).await.unwrap_err(), "forbidden");
    let taken: Result<StoredFile, _> = write(
        &app,
        &budi,
        "files/Create",
        CreateFile {
            id: waiting.id.clone(),
            ..draft(&note, "b.png", "image/png", 10)
        },
    )
    .await;
    assert_eq!(taken.unwrap_err(), "id_taken");
    delete(&app, &budi, &file).await.unwrap();
}

#[tokio::test]
async fn files_need_an_owner_that_is_there() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let note = note(&app, &ayu).await;
    for (feature, owner, expected) in [
        ("users", ayu.user_id.clone(), "invalid_owner"),
        ("projects; DROP TABLE projects", note.id.clone(), "invalid_owner"),
        ("projects", Uuid::now_v7().to_string(), "deleted"),
    ] {
        let request = CreateFile {
            owner_feature: feature.into(),
            owner_id: owner,
            ..draft(&note, "a.png", "image/png", 10)
        };
        let refused: Result<StoredFile, _> = write(&app, &ayu, "files/Create", request).await;
        assert_eq!(refused.unwrap_err(), expected);
    }
}

#[tokio::test]
async fn the_limits_hold_for_files_added_together() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let note = note(&app, &ayu).await;
    assert_eq!(create(&app, &ayu, &note, 0).await.unwrap_err(), "file_empty");
    assert_eq!(
        create(&app, &ayu, &note, 20 * MIB + 1).await.unwrap_err(),
        "file_too_large"
    );

    // The workspace has room for two of these.
    let (a, b, c) = tokio::join!(
        create(&app, &ayu, &note, 20 * MIB),
        create(&app, &ayu, &note, 20 * MIB),
        create(&app, &ayu, &note, 20 * MIB),
    );
    let (fine, refused): (Vec<_>, Vec<_>) = [a, b, c].into_iter().partition(Result::is_ok);
    assert_eq!((fine.len(), refused.len()), (2, 1));
    assert_eq!(refused[0].as_ref().unwrap_err(), "workspace_full");
    let first = fine[0].as_ref().unwrap();
    delete(&app, &ayu, first).await.unwrap();
    create(&app, &ayu, &note, 20 * MIB).await.unwrap();
    assert_eq!(restore(&app, &ayu, first).await.unwrap_err(), "workspace_full");

    app.execute("DELETE FROM files").await;
    for _ in 0..20 {
        create(&app, &ayu, &note, 1).await.unwrap();
    }
    assert_eq!(create(&app, &ayu, &note, 1).await.unwrap_err(), "too_many_files");
}

#[tokio::test]
async fn what_is_announced_is_checked() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(1000));
    let page = draft(&note, "../a.html", "text/html", sent.len());
    let file = upload(&app, &ayu, page, &sent).await;
    assert_eq!(file.name, ".._a.html");
    let opened = open(&app, &ayu, &file, false).await.unwrap().unwrap();
    assert_eq!(opened.headers()["content-type"], "application/octet-stream");
    let how = opened.headers()["content-disposition"].to_str().unwrap();
    assert!(how.starts_with("attachment"), "{how}");

    let file = create(&app, &ayu, &note, sent.len()).await.unwrap();
    for parts in [vec![], vec![vec![0; 15]], vec![vec![0; 16]; 2]] {
        let request = UploadFile {
            id: file.id.clone(),
            parts,
        };
        let refused: Result<UploadLinks, _> = write(&app, &ayu, "files/Upload", request).await;
        assert_eq!(refused.unwrap_err(), "invalid_parts");
    }
    let too_large = [JPEG, &vec![0; 200_000]].concat();
    for preview in [&b"<svg>"[..], &too_large] {
        let refused = finish(&app, &ayu, &file, Some(preview)).await;
        assert_eq!(refused.unwrap_err(), "invalid_preview");
    }
}

#[tokio::test]
async fn files_stay_with_a_note_that_comes_back_and_go_with_one_that_does_not() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(1000));
    let file = upload(&app, &ayu, draft(&note, "a.png", "image/png", sent.len()), &sent).await;
    let delete_note = async || {
        let request = DeleteProject { id: note.id.clone() };
        let _: DeletedProject = write(&app, &ayu, "projects/Delete", request).await.unwrap();
    };
    delete_note().await;
    app.clean_up().await;
    let request = RestoreProject { id: note.id.clone() };
    let _: Project = write(&app, &ayu, "projects/Restore", request).await.unwrap();
    assert!(open(&app, &ayu, &file, false).await.unwrap().is_some());

    let address = open(&app, &ayu, &file, false).await.unwrap().unwrap().url().clone();
    let preview = open(&app, &ayu, &file, true).await.unwrap().unwrap().url().clone();
    delete_note().await;
    age(&app, "projects", "deleted_at", &note.id).await;
    app.clean_up().await;
    assert!(list(&app, &ayu, &ayu.workspace_id).await.unwrap().is_empty());
    let client = http_client(Duration::from_secs(20)).unwrap();
    for link in [address, preview] {
        assert_eq!(client.get(link).send().await.unwrap().status(), 404);
    }
    let (name,): (String,) = sqlx::query_as("SELECT name FROM files")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(name, "");
    assert_eq!(restore(&app, &ayu, &file).await.unwrap_err(), "deleted");
}

#[tokio::test]
async fn deleted_and_unfinished_files_are_erased_after_30_days() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(1000));
    let deleted = upload(&app, &ayu, draft(&note, "a.png", "image/png", sent.len()), &sent).await;
    let unfinished = create(&app, &ayu, &note, sent.len()).await.unwrap();
    let link = links(&app, &ayu, &unfinished, &sent).await.unwrap().remove(0);
    let kept = create(&app, &ayu, &note, sent.len()).await.unwrap();
    let address = open(&app, &ayu, &deleted, false).await.unwrap().unwrap().url().clone();
    delete(&app, &ayu, &deleted).await.unwrap();
    app.clean_up().await;
    let client = http_client(Duration::from_secs(20)).unwrap();
    assert!(client.get(address.clone()).send().await.unwrap().status().is_success());

    age(&app, "files", "deleted_at", &deleted.id).await;
    age(&app, "files", "created_at", &unfinished.id).await;
    app.clean_up().await;
    assert_eq!(client.get(address).send().await.unwrap().status(), 404);
    assert!(!send(&link, &sent).await.status().is_success());
    assert_eq!(list(&app, &ayu, &ayu.workspace_id).await.unwrap(), [kept.id]);
}

#[tokio::test]
async fn without_storage_files_are_off_and_the_rest_works() {
    let app = app_with(Setup {
        storage: None,
        ..Setup::default()
    })
    .await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let note = note(&app, &ayu).await;
    assert_eq!(create(&app, &ayu, &note, 10).await.unwrap_err(), "files_off");
    let limits: FileLimits = app
        .call("files/Limits", Some(&ayu.access_token), &GetFileLimits {})
        .await
        .unwrap();
    assert!(!limits.on);
    assert!(list(&app, &ayu, &ayu.workspace_id).await.unwrap().is_empty());
    app.clean_up().await;
}

#[tokio::test]
async fn storage_that_is_away_leaves_nothing_half_done() {
    let app = app_with(Setup {
        storage: Some(config::Storage {
            endpoint: "http://127.0.0.1:1".into(),
            ..storage_settings()
        }),
        ..Setup::default()
    })
    .await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (note, sent) = (note(&app, &ayu).await, bytes(1000));
    // The record needs no storage, so devices see the file coming.
    let file = create(&app, &ayu, &note, sent.len()).await.unwrap();
    assert_eq!(links(&app, &ayu, &file, &sent).await.unwrap_err(), "try_again");
    app.execute("UPDATE files SET upload = 'u'").await;
    assert_eq!(finish(&app, &ayu, &file, None).await.unwrap_err(), "try_again");
    delete(&app, &ayu, &file).await.unwrap();
    age(&app, "files", "deleted_at", &file.id).await;
    app.clean_up().await;
    let (name,): (String,) = sqlx::query_as("SELECT name FROM files")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(name, "a.png", "it is erased another time");
}

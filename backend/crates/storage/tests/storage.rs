//! What this app uses of S3, against the storage from `infra/compose.yml`.
//!
//! Before a release, run the same against the real provider:
//! `TEST_S3_ENDPOINT=… TEST_S3_BUCKET=… TEST_S3_ACCESS_KEY=… TEST_S3_SECRET_KEY=… cargo test -p foundation-storage`

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use foundation_core::{config, http_client};
use foundation_storage::{Part, Storage};
use md5::{Digest, Md5};
use reqwest::{Response, StatusCode};
use uuid::Uuid;

const MIB: usize = 1024 * 1024;

fn setting(name: &str, usual: &str) -> String {
    std::env::var(format!("TEST_{name}")).unwrap_or_else(|_| usual.into())
}

fn settings() -> config::Storage {
    config::Storage {
        endpoint: setting("S3_ENDPOINT", "http://127.0.0.1:9010"),
        region: setting("S3_REGION", "auto"),
        bucket: setting("S3_BUCKET", "foundation-test"),
        access_key: setting("S3_ACCESS_KEY", "development-only-storage"),
        secret_key: setting("S3_SECRET_KEY", "development-only-storage-secret"),
        largest_file: 0,
        largest_workspace: 0,
    }
}

async fn storage() -> Storage {
    let storage = Storage::new(&settings()).unwrap();
    if std::env::var("TEST_S3_ENDPOINT").is_err() {
        storage.make_bucket().await.unwrap();
    }
    storage
}

fn key() -> String {
    format!("tests/{}", Uuid::now_v7())
}

/// Bytes that differ from place to place.
fn bytes(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at * 31 + at / 251) as u8).collect()
}

fn part(number: u16, bytes: &[u8]) -> Part {
    Part {
        number,
        size: bytes.len() as i64,
        md5: STANDARD.encode(Md5::digest(bytes)),
    }
}

async fn send(link: url::Url, md5: &str, bytes: &[u8]) -> Response {
    http_client(Duration::from_secs(20))
        .unwrap()
        .put(link)
        .header("content-md5", md5)
        .body(bytes.to_vec())
        .send()
        .await
        .unwrap()
}

async fn open(link: url::Url) -> reqwest::Result<Response> {
    let client = http_client(Duration::from_secs(20)).unwrap();
    client.get(link).send().await
}

async fn send_part(storage: &Storage, key: &str, upload: &str, number: u16, bytes: &[u8]) -> StatusCode {
    let part = part(number, bytes);
    send(storage.part_link(key, upload, &part), &part.md5, bytes)
        .await
        .status()
}

#[tokio::test]
async fn a_small_file_goes_there_and_back() {
    let (storage, key, sent) = (storage().await, key(), bytes(1000));
    assert_eq!(storage.size(&key).await.unwrap(), None);
    let upload = storage.start(&key, "text/html").await.unwrap();
    assert_eq!(storage.parts(&key, &upload).await.unwrap().unwrap(), []);
    assert!(send_part(&storage, &key, &upload, 1, &sent).await.is_success());
    let parts = storage.parts(&key, &upload).await.unwrap().unwrap();
    storage.finish(&key, &upload, &parts).await.unwrap();
    assert_eq!(storage.size(&key).await.unwrap(), Some(1000));

    let name = "attachment; filename*=UTF-8''r%C3%A9sum%C3%A9%20%281%29.html";
    let opened = open(storage.open_link(&key, "application/octet-stream", name))
        .await
        .unwrap();
    assert_eq!(opened.headers()["content-type"], "application/octet-stream");
    assert_eq!(opened.headers()["content-disposition"], name);
    assert_eq!(opened.bytes().await.unwrap(), sent);

    storage.delete(&key).await.unwrap();
    storage.delete(&key).await.unwrap();
    assert_eq!(storage.size(&key).await.unwrap(), None);
}

#[tokio::test]
async fn a_large_file_continues_with_the_parts_that_are_missing() {
    let (storage, key, sent) = (storage().await, key(), bytes(12 * MIB));
    let upload = storage.start(&key, "video/mp4").await.unwrap();
    let pieces: Vec<&[u8]> = sent.chunks(5 * MIB).collect();
    // The last one first, and the second never arrived.
    for number in [3, 1] {
        let status = send_part(&storage, &key, &upload, number, pieces[usize::from(number) - 1]).await;
        assert!(status.is_success());
    }
    let arrived = storage.parts(&key, &upload).await.unwrap().unwrap();
    let seen: Vec<_> = arrived.iter().map(|part| (part.number, part.size)).collect();
    assert_eq!(seen, [(1, 5 * MIB as i64), (3, 2 * MIB as i64)]);

    assert!(send_part(&storage, &key, &upload, 2, pieces[1]).await.is_success());
    let arrived = storage.parts(&key, &upload).await.unwrap().unwrap();
    storage.finish(&key, &upload, &arrived).await.unwrap();
    let opened = open(storage.open_link(&key, "video/mp4", "attachment")).await.unwrap();
    assert!(opened.bytes().await.unwrap() == sent);
    storage.delete(&key).await.unwrap();
}

#[tokio::test]
async fn a_link_is_only_good_for_what_was_announced() {
    let (storage, key, sent) = (storage().await, key(), bytes(1000));
    let upload = storage.start(&key, "image/png").await.unwrap();
    let announced = part(1, &sent);
    let link = || storage.part_link(&key, &upload, &announced);

    let mut other = sent.clone();
    other[0] ^= 1;
    assert!(!send(link(), &announced.md5, &other).await.status().is_success());
    assert!(!send(link(), &part(1, &other).md5, &other).await.status().is_success());
    assert!(!send(link(), &announced.md5, &bytes(2000)).await.status().is_success());

    // Another file, another part, a longer time.
    let changed = |from: &str, to: &str| link().as_str().replace(from, to).parse().unwrap();
    for elsewhere in [
        changed("tests/", "tests/other-"),
        changed("partNumber=1", "partNumber=2"),
        changed("X-Amz-Expires=900", "X-Amz-Expires=9000"),
    ] {
        assert_eq!(
            send(elsewhere, &announced.md5, &sent).await.status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(storage.parts(&key, &upload).await.unwrap().unwrap(), []);
    storage.cancel(&key, &upload).await.unwrap();
}

#[tokio::test]
async fn a_finished_file_cannot_be_replaced() {
    let (storage, key, sent) = (storage().await, key(), bytes(1000));
    let upload = storage.start(&key, "image/png").await.unwrap();
    assert!(send_part(&storage, &key, &upload, 1, &sent).await.is_success());
    let parts = storage.parts(&key, &upload).await.unwrap().unwrap();
    storage.finish(&key, &upload, &parts).await.unwrap();

    // The link still has minutes left.
    assert!(!send_part(&storage, &key, &upload, 1, &bytes(900)).await.is_success());
    assert_eq!(storage.parts(&key, &upload).await.unwrap(), None);
    storage.finish(&key, &upload, &parts).await.unwrap();
    assert_eq!(storage.size(&key).await.unwrap(), Some(1000));
    storage.delete(&key).await.unwrap();
}

#[tokio::test]
async fn nothing_is_open_without_a_link() {
    let (storage, key) = (storage().await, key());
    storage.put(&key, "image/jpeg", bytes(100)).await.unwrap();
    let mut address = storage.open_link(&key, "image/jpeg", "inline");
    assert!(open(address.clone()).await.unwrap().status().is_success());
    address.set_query(None);
    assert_eq!(open(address.clone()).await.unwrap().status(), 403);
    address.set_path("/foundation-test/");
    assert_eq!(open(address).await.unwrap().status(), 403);
    storage.delete(&key).await.unwrap();
}

#[tokio::test]
async fn a_cancelled_upload_is_gone() {
    let (storage, key) = (storage().await, key());
    let upload = storage.start(&key, "image/png").await.unwrap();
    storage.cancel(&key, &upload).await.unwrap();
    storage.cancel(&key, &upload).await.unwrap();
    assert_eq!(storage.parts(&key, &upload).await.unwrap(), None);
    assert!(!send_part(&storage, &key, &upload, 1, &bytes(10)).await.is_success());
}

#[tokio::test]
async fn trouble_with_storage_can_be_tried_again() {
    let away = Storage::new(&config::Storage {
        endpoint: "http://127.0.0.1:1".into(),
        ..settings()
    });
    assert_eq!(away.unwrap().size("a").await.unwrap_err().key(), "try_again");
    // A wrong key won't get better by itself.
    let locked_out = Storage::new(&config::Storage {
        secret_key: "wrong".into(),
        ..settings()
    });
    let error = locked_out.unwrap().start("a", "image/png").await.unwrap_err();
    assert_eq!(error.key(), "internal");
}

//! S3-compatible storage. Devices send and fetch the bytes themselves, with links signed here.
//!
//! Only what S3, Cloudflare R2 and RustFS all do. Every upload is made of parts, even when there is
//! only one: finishing closes it, so a finished file can't be replaced through an old link.

use std::time::Duration;

use anyhow::{Context, anyhow};
use foundation_core::{AppError, config, http_client};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use rusty_s3::actions::{CreateMultipartUpload, ListParts, S3Action};
use rusty_s3::{Bucket, Credentials, UrlStyle};
use url::Url;

/// Links to send a part with.
pub const UPLOAD_LINK: Duration = Duration::from_secs(15 * 60);
/// Links to open a file with.
pub const OPEN_LINK: Duration = Duration::from_secs(5 * 60);

/// For requests that the server makes itself, straight away.
const OWN: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct Storage {
    bucket: Bucket,
    credentials: Credentials,
    client: Client,
}

/// One part of a file that a device is about to send. Numbers start at 1.
pub struct Part {
    pub number: u16,
    pub size: i64,
    /// MD5 of its bytes in base64. Storage refuses other bytes.
    pub md5: String,
}

/// A part that has arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrived {
    pub number: u16,
    pub size: i64,
    tag: String,
}

impl Storage {
    pub fn new(settings: &config::Storage) -> anyhow::Result<Self> {
        let endpoint: Url = settings.endpoint.parse().context("S3_ENDPOINT isn't an address")?;
        let bucket = Bucket::new(
            endpoint,
            UrlStyle::Path,
            settings.bucket.clone(),
            settings.region.clone(),
        )
        .context("S3_ENDPOINT or S3_BUCKET isn't valid")?;
        Ok(Self {
            bucket,
            credentials: Credentials::new(settings.access_key.clone(), settings.secret_key.clone()),
            client: http_client(TIMEOUT)?,
        })
    }

    /// Makes the bucket if it isn't there. For development; elsewhere it is made by hand.
    pub async fn make_bucket(&self) -> Result<(), AppError> {
        let url = self.bucket.create_bucket(&self.credentials).sign(OWN);
        let response = self.ask(self.client.put(url)).await?;
        match response.status() {
            StatusCode::CONFLICT => Ok(()),
            _ => expect_success(response).await.map(|_| ()),
        }
    }

    /// Starts an upload and gives its id.
    pub async fn start(&self, key: &str, content_type: &str) -> Result<String, AppError> {
        let mut action = self.bucket.create_multipart_upload(Some(&self.credentials), key);
        action.headers_mut().insert("content-type", content_type);
        let request = self.client.post(action.sign(OWN)).header("content-type", content_type);
        let body = text(expect_success(self.ask(request).await?).await?).await?;
        let answer = CreateMultipartUpload::parse_response(&body).map_err(unreadable)?;
        Ok(answer.upload_id().to_owned())
    }

    /// Lets a device send one part. It must send `Content-MD5` with it.
    pub fn part_link(&self, key: &str, upload: &str, part: &Part) -> Url {
        let mut action = self
            .bucket
            .upload_part(Some(&self.credentials), key, part.number, upload);
        let headers = action.headers_mut();
        headers.insert("content-length", part.size.to_string());
        headers.insert("content-md5", part.md5.as_str());
        action.sign(UPLOAD_LINK)
    }

    /// The parts that have arrived. `None` when storage doesn't know the upload: it was finished, or
    /// forgotten after a while.
    pub async fn parts(&self, key: &str, upload: &str) -> Result<Option<Vec<Arrived>>, AppError> {
        let mut arrived = Vec::new();
        let mut after = None;
        loop {
            let mut action = self.bucket.list_parts(Some(&self.credentials), key, upload);
            if let Some(after) = after {
                action.set_part_number_marker(after);
            }
            let response = self.ask(self.client.get(action.sign(OWN))).await?;
            if response.status() == StatusCode::NOT_FOUND {
                return Ok(None);
            }
            let body = text(expect_success(response).await?).await?;
            let page = ListParts::parse_response(&body).map_err(unreadable)?;
            arrived.extend(page.parts.into_iter().map(|part| Arrived {
                number: part.number,
                size: part.size as i64,
                tag: part.etag,
            }));
            after = page.next_part_number_marker;
            if after.is_none() {
                arrived.sort_by_key(|part| part.number);
                return Ok(Some(arrived));
            }
        }
    }

    /// Makes one file of the parts. Look at [`size`](Self::size) afterwards: storage may say yes and
    /// still fail.
    pub async fn finish(&self, key: &str, upload: &str, parts: &[Arrived]) -> Result<(), AppError> {
        let tags = parts.iter().map(|part| part.tag.as_str());
        let action = self
            .bucket
            .complete_multipart_upload(Some(&self.credentials), key, upload, tags);
        let request = self.client.post(action.sign(OWN)).body(action.body());
        let response = self.ask(request).await?;
        match response.status() {
            // Someone else was faster.
            StatusCode::NOT_FOUND => Ok(()),
            _ => expect_success(response).await.map(|_| ()),
        }
    }

    /// For small things the server has itself, such as previews.
    pub async fn put(&self, key: &str, content_type: &str, bytes: Vec<u8>) -> Result<(), AppError> {
        let url = self.bucket.put_object(Some(&self.credentials), key).sign(OWN);
        let request = self.client.put(url).header("content-type", content_type).body(bytes);
        expect_success(self.ask(request).await?).await.map(|_| ())
    }

    /// `None` when there is no such file.
    pub async fn size(&self, key: &str) -> Result<Option<i64>, AppError> {
        let url = self.bucket.head_object(Some(&self.credentials), key).sign(OWN);
        let response = self.ask(self.client.head(url)).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = expect_success(response).await?;
        let size = response
            .headers()
            .get("content-length")
            .and_then(|size| size.to_str().ok()?.parse().ok());
        size.map(Some)
            .ok_or_else(|| AppError::Internal(anyhow!("storage gave no size")))
    }

    /// Lets someone fetch a file. The answer says it is of this type, whatever was sent.
    pub fn open_link(&self, key: &str, content_type: &str, disposition: &str) -> Url {
        let mut action = self.bucket.get_object(Some(&self.credentials), key);
        let query = action.query_mut();
        query.insert("response-content-type", content_type);
        query.insert("response-content-disposition", disposition);
        action.sign(OPEN_LINK)
    }

    /// Succeeds when it is gone already.
    pub async fn delete(&self, key: &str) -> Result<(), AppError> {
        let url = self.bucket.delete_object(Some(&self.credentials), key).sign(OWN);
        self.gone(url).await
    }

    /// Drops an upload and its parts.
    pub async fn cancel(&self, key: &str, upload: &str) -> Result<(), AppError> {
        let action = self.bucket.abort_multipart_upload(Some(&self.credentials), key, upload);
        self.gone(action.sign(OWN)).await
    }

    async fn gone(&self, url: Url) -> Result<(), AppError> {
        let response = self.ask(self.client.delete(url)).await?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(()),
            _ => expect_success(response).await.map(|_| ()),
        }
    }

    async fn ask(&self, request: RequestBuilder) -> Result<Response, AppError> {
        request.send().await.map_err(unreachable)
    }
}

/// Without the address, which would let anyone who reads the log do the same.
fn unreachable(error: reqwest::Error) -> AppError {
    let error = error.without_url();
    tracing::warn!(%error, "storage can't be reached");
    AppError::TryAgain
}

fn unreadable(error: impl std::fmt::Display) -> AppError {
    AppError::Internal(anyhow!("storage gave an answer that can't be read: {error}"))
}

async fn text(response: Response) -> Result<String, AppError> {
    response.text().await.map_err(unreachable)
}

async fn expect_success(response: Response) -> Result<Response, AppError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
        tracing::warn!(%status, "storage has a problem");
        return Err(AppError::TryAgain);
    }
    // Only the code. The rest may repeat the address.
    let body = text(response).await?;
    let code = body
        .split_once("<Code>")
        .and_then(|(_, rest)| rest.split_once("</Code>"))
        .map_or("no reason", |(code, _)| code);
    Err(AppError::Internal(anyhow!("storage refused: {status} {code}")))
}

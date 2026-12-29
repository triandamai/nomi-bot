//! Sends files to storage and fetches them, with links from the server.

use std::convert::Infallible;
use std::io::Write;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};
use reqwest::{Client, StatusCode, redirect};
use tokio::sync::watch;

use crate::server::tls;
use crate::{Result, SdkError};

/// How much goes out between two reports.
const PIECE: usize = 64 * 1024;
/// However long the whole takes, something has to move within this time.
const STUCK: Duration = Duration::from_secs(60);

/// The connections to storage.
pub(crate) struct Lines {
    http: Client,
    #[cfg(feature = "devtools")]
    devtools: std::sync::Arc<crate::devtools::DevTools>,
}

/// Gives its bytes away piece by piece, and says so.
struct Pieces<F> {
    left: Bytes,
    sent: F,
}

impl<F: Fn(usize) + Unpin> Body for Pieces<F> {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, Infallible>>> {
        if self.left.is_empty() {
            return Poll::Ready(None);
        }
        let length = PIECE.min(self.left.len());
        let piece = self.left.split_to(length);
        (self.sent)(length);
        Poll::Ready(Some(Ok(Frame::data(piece))))
    }

    fn is_end_stream(&self) -> bool {
        self.left.is_empty()
    }

    /// The link is only good for this length.
    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.left.len() as u64)
    }
}

fn offline(error: reqwest::Error) -> SdkError {
    // Whoever has the address can do the same, so it isn't logged.
    tracing::info!(error = %error.without_url(), "storage can't be reached");
    SdkError::offline()
}

async fn unless_stuck<T>(work: impl Future<Output = reqwest::Result<T>>) -> Result<T> {
    match tokio::time::timeout(STUCK, work).await {
        Ok(result) => result.map_err(offline),
        Err(_) => Err(SdkError::offline()),
    }
}

fn check(status: StatusCode) -> Result<()> {
    if status.is_success() {
        return Ok(());
    }
    tracing::info!(%status, "storage refused");
    if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
        return Err(SdkError::new("try_again"));
    }
    Err(SdkError::new("link_refused"))
}

#[cfg(feature = "devtools")]
fn storage_path(link: &str) -> String {
    url::Url::parse(link)
        .map(|u| format!("storage{}", u.path()))
        .unwrap_or_else(|_| "storage".into())
}

impl Lines {
    pub fn new(
        server: Option<&str>,
        #[cfg(feature = "devtools")] devtools: std::sync::Arc<crate::devtools::DevTools>,
    ) -> Result<Self> {
        let mut client = Client::builder()
            .tls_backend_preconfigured((*tls()).clone())
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10));
        // In development, links say `localhost`. On an emulator that is the phone itself, and another
        // address would make the link invalid. So go where the server is, and keep the name.
        if let Some(address) = server.and_then(|host| host.parse::<IpAddr>().ok()) {
            client = client.resolve("localhost", SocketAddr::new(address, 0));
        }
        let http = client.build().map_err(|error| {
            tracing::error!(%error, "the HTTP client couldn't be made");
            SdkError::new("internal")
        })?;
        Ok(Self {
            http,
            #[cfg(feature = "devtools")]
            devtools,
        })
    }

    pub async fn send(
        &self,
        link: &str,
        md5: &str,
        bytes: Vec<u8>,
        sent: impl Fn(usize) + Send + Sync + 'static,
    ) -> Result<()> {
        #[cfg(feature = "devtools")]
        let log_id = {
            let summary = format!("[file upload {} B]", bytes.len());
            self.devtools.start_http(
                "PUT",
                link,
                &storage_path(link),
                "",
                vec![crate::devtools::HeaderEntry::new("content-md5", md5)],
                summary.as_bytes(),
                false,
            )
        };
        let (moved, mut moves) = watch::channel(());
        let sent = move |length| {
            sent(length);
            let _ = moved.send(());
        };
        let body = Pieces {
            left: bytes.into(),
            sent: Box::new(sent),
        };
        let request = self.http.put(link).header("content-md5", md5);
        let request = request.body(reqwest::Body::wrap(body)).send();
        let stuck = async {
            while tokio::time::timeout(STUCK, moves.changed())
                .await
                .is_ok_and(|moved| moved.is_ok())
            {}
            // Everything went out. Now storage has to answer.
            tokio::time::sleep(STUCK).await;
        };
        let result = tokio::select! {
            response = request => match response {
                Ok(resp) => {
                    let status = resp.status();
                    let checked = check(status);
                    #[cfg(feature = "devtools")]
                    self.devtools.finish_http(
                        log_id,
                        i32::from(status.as_u16()),
                        Vec::new(),
                        &[],
                        false,
                        checked.as_ref().err().map(|e| e.key.as_str()),
                    );
                    checked
                }
                Err(error) => {
                    let error = error.without_url();
                    #[cfg(feature = "devtools")]
                    self.devtools.finish_http(
                        log_id,
                        0,
                        Vec::new(),
                        &[],
                        false,
                        Some(&error.to_string()),
                    );
                    Err(offline(error))
                }
            },
            () = stuck => {
                #[cfg(feature = "devtools")]
                self.devtools.finish_http(log_id, 0, Vec::new(), &[], false, Some("timeout"));
                Err(SdkError::offline())
            }
        };
        result
    }

    pub async fn fetch(&self, link: &str, to: &Path, got: impl Fn(usize) + Send) -> Result<()> {
        #[cfg(feature = "devtools")]
        let log_id = self
            .devtools
            .start_http("GET", link, &storage_path(link), "", Vec::new(), &[], false);
        let mut response = match unless_stuck(self.http.get(link).send()).await {
            Ok(response) => response,
            Err(error) => {
                #[cfg(feature = "devtools")]
                self.devtools
                    .finish_http(log_id, 0, Vec::new(), &[], false, Some(&error.key));
                return Err(error);
            }
        };
        let status = response.status();
        check(status).inspect_err(|_error| {
            #[cfg(feature = "devtools")]
            self.devtools.finish_http(
                log_id,
                i32::from(status.as_u16()),
                Vec::new(),
                &[],
                false,
                Some(&_error.key),
            );
        })?;
        let mut unfinished = to.as_os_str().to_owned();
        unfinished.push("~");
        #[cfg(feature = "devtools")]
        let mut total_bytes: usize = 0;
        let write = async {
            let mut file = std::fs::File::create(&unfinished)?;
            while let Some(piece) = unless_stuck(response.chunk()).await? {
                file.write_all(&piece)?;
                #[cfg(feature = "devtools")]
                {
                    total_bytes += piece.len();
                }
                got(piece.len());
            }
            Ok(std::fs::rename(&unfinished, to)?)
        };
        let result: Result<()> = write.await;
        if result.is_err() {
            let _ = std::fs::remove_file(&unfinished);
        }
        #[cfg(feature = "devtools")]
        {
            let summary = format!("[file download {total_bytes} B]");
            self.devtools.finish_http(
                log_id,
                i32::from(status.as_u16()),
                Vec::new(),
                summary.as_bytes(),
                false,
                result.as_ref().err().map(|e| e.key.as_str()),
            );
        }
        result
    }
}

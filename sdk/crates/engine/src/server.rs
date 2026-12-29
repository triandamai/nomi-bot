//! Calls to the server, and the tokens they need.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use foundation_proto::accounts::{RefreshRequest, Session};
use foundation_proto::common::ErrorBody;
use prost::Message;
use reqwest::{Client, header};
use rustls::{ClientConfig, RootCertStore};
use uuid::Uuid;

use crate::{Result, SdkError, SecretStore, now_ms};

const SESSION: &str = "session";
/// Refreshes this long before the end, so a request doesn't arrive just too late.
const EARLY_MS: i64 = 60_000;

/// Deprecated in rustls because it has no post-quantum key exchange. The one that does needs CMake
/// to build for phones.
#[allow(deprecated)]
pub fn tls() -> Arc<ClientConfig> {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config = ClientConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
        .with_safe_default_protocol_versions()
        .expect("ring supports these versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(config)
}

pub struct Server {
    http: Client,
    url: String,
    host: Option<String>,
    secrets: Box<dyn SecretStore>,
    session: Mutex<Option<Session>>,
    /// One refresh at a time.
    refreshing: tokio::sync::Mutex<()>,
    #[cfg(feature = "devtools")]
    devtools: Arc<crate::devtools::DevTools>,
}

fn to_text(session: &Session) -> String {
    session
        .encode_to_vec()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn from_text(text: &str) -> Option<Session> {
    let digits = text.as_bytes().chunks(2).map(|pair| std::str::from_utf8(pair).ok());
    let bytes: Option<Vec<u8>> = digits.map(|pair| u8::from_str_radix(pair?, 16).ok()).collect();
    Session::decode(bytes?.as_slice()).ok()
}

impl Server {
    pub fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }

    pub fn new(
        url: &str,
        secrets: Box<dyn SecretStore>,
        #[cfg(feature = "devtools")] devtools: Arc<crate::devtools::DevTools>,
    ) -> Result<Self> {
        let http = Client::builder()
            .tls_backend_preconfigured((*tls()).clone())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(40))
            .build()
            .map_err(|error| {
                tracing::error!(%error, "the HTTP client couldn't be made");
                SdkError::new("internal")
            })?;
        let session = secrets.read(SESSION).and_then(|text| from_text(&text));
        Ok(Self {
            http,
            host: url::Url::parse(url).ok().and_then(|url| url.host_str().map(Into::into)),
            url: url.trim_end_matches('/').into(),
            secrets,
            session: Mutex::new(session),
            refreshing: tokio::sync::Mutex::default(),
            #[cfg(feature = "devtools")]
            devtools,
        })
    }

    pub fn session(&self) -> Option<Session> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_session(&self, session: Option<Session>) {
        // Stored first: the old refresh token stops working once the new one is out.
        match &session {
            Some(session) => self.secrets.write(SESSION, &to_text(session)),
            None => self.secrets.delete(SESSION),
        }
        *self.session.lock().unwrap_or_else(PoisonError::into_inner) = session;
    }

    /// Calls a method as whoever is signed in. `command_id` stays the same when it's sent again.
    pub async fn call(&self, path: &str, command_id: Uuid, payload: Vec<u8>) -> Result<Vec<u8>> {
        let Some(mut session) = self.session() else {
            return self.send(path, command_id, payload, None).await;
        };
        if session.access_expires_at_ms - EARLY_MS < now_ms() {
            session = self.refresh(&session.access_token).await?;
        }
        let answer = self
            .send(path, command_id, payload.clone(), Some(&session.access_token))
            .await;
        match answer {
            // The device's clock may be wrong, so the token can be too old without us knowing.
            Err(error) if error.key == "signed_out" => {
                let session = self.refresh(&session.access_token).await?;
                self.send_once(path, command_id, payload, Some(&session.access_token), true)
                    .await
            }
            answer => answer,
        }
    }

    /// Swaps the tokens, unless someone else already did. `signed_out` means it's over.
    async fn refresh(&self, old_access_token: &str) -> Result<Session> {
        let _turn = self.refreshing.lock().await;
        let session = self.session().ok_or_else(|| SdkError::new("signed_out"))?;
        if session.access_token != old_access_token {
            return Ok(session);
        }
        let request = RefreshRequest {
            refresh_token: session.refresh_token,
        };
        let answer = self
            .send("accounts/Refresh", Uuid::now_v7(), request.encode_to_vec(), None)
            .await?;
        let fresh = Session::decode(answer.as_slice())?;
        self.set_session(Some(fresh.clone()));
        Ok(fresh)
    }

    pub async fn send(&self, path: &str, command_id: Uuid, payload: Vec<u8>, token: Option<&str>) -> Result<Vec<u8>> {
        self.send_once(path, command_id, payload, token, false).await
    }

    /// `again` when it was refused a moment ago, with tokens that were too old.
    #[cfg_attr(not(feature = "devtools"), allow(unused_variables))]
    async fn send_once(
        &self,
        path: &str,
        command_id: Uuid,
        payload: Vec<u8>,
        token: Option<&str>,
        again: bool,
    ) -> Result<Vec<u8>> {
        let full_url = format!("{}/api/{path}", self.url);
        let command_text = command_id.to_string();
        #[cfg(feature = "devtools")]
        let log_id = {
            let mut headers = vec![
                crate::devtools::HeaderEntry::new("x-command-id", &command_text),
                crate::devtools::HeaderEntry::new("content-type", "application/x-protobuf"),
            ];
            if let Some(token) = token {
                headers.push(crate::devtools::HeaderEntry::new(
                    "authorization",
                    format!("Bearer {token}"),
                ));
            }
            self.devtools
                .start_http("POST", &full_url, path, &command_text, headers, &payload, true)
        };
        #[cfg(feature = "devtools")]
        if let Some(answer) = self.devtools.mock_for(path, again) {
            return self.answer_with(log_id, answer).await;
        }
        let mut request = self.http.post(full_url).body(payload);
        request = request.header("x-command-id", command_text);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        let offline = |error: reqwest::Error| {
            tracing::info!(error = %error.without_url(), "the server can't be reached");
            SdkError::offline()
        };
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => {
                let error = error.without_url();
                #[cfg(feature = "devtools")]
                self.devtools
                    .finish_http(log_id, 0, Vec::new(), &[], false, Some(&error.to_string()));
                return Err(offline(error));
            }
        };
        let status = response.status();
        #[cfg(feature = "devtools")]
        let resp_headers: Vec<crate::devtools::HeaderEntry> = response
            .headers()
            .iter()
            .map(|(k, v)| crate::devtools::HeaderEntry::new(k.as_str(), v.to_str().unwrap_or("<binary>")))
            .collect();
        // Anything else comes from something in between, such as a hotel's sign-in page.
        let ours = response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|kind| kind == "application/x-protobuf");
        let body = match response.bytes().await {
            Ok(body) => body,
            Err(error) => {
                let error = error.without_url();
                #[cfg(feature = "devtools")]
                self.devtools.finish_http(
                    log_id,
                    i32::from(status.as_u16()),
                    resp_headers,
                    &[],
                    false,
                    Some(&error.to_string()),
                );
                return Err(offline(error));
            }
        };
        match (ours, status.is_success()) {
            (true, true) => {
                #[cfg(feature = "devtools")]
                self.devtools
                    .finish_http(log_id, i32::from(status.as_u16()), resp_headers, &body, true, None);
                Ok(body.to_vec())
            }
            (true, false) => {
                let err_body = ErrorBody::decode(body.as_ref())?;
                #[cfg(feature = "devtools")]
                self.devtools.finish_http(
                    log_id,
                    i32::from(status.as_u16()),
                    resp_headers,
                    &body,
                    true,
                    Some(&err_body.key),
                );
                Err(err_body.into())
            }
            (false, _) => {
                #[cfg(feature = "devtools")]
                self.devtools.finish_http(
                    log_id,
                    i32::from(status.as_u16()),
                    resp_headers,
                    &body,
                    false,
                    Some("offline"),
                );
                Err(SdkError::offline())
            }
        }
    }

    /// Instead of asking the server.
    #[cfg(feature = "devtools")]
    async fn answer_with(&self, log_id: i64, answer: crate::devtools::Answer) -> Result<Vec<u8>> {
        use crate::devtools::Reply;
        self.devtools.mark_mocked(log_id, answer.mock_id);
        tokio::time::sleep(answer.delay).await;
        let finish = |status, body: &[u8], error| {
            self.devtools.finish_http(log_id, status, Vec::new(), body, true, error);
        };
        match answer.reply {
            Reply::Success(body) => {
                finish(200, &body, None);
                Ok(body)
            }
            Reply::Refused(status, key) => {
                let body = ErrorBody {
                    key: key.into(),
                    ..ErrorBody::default()
                };
                finish(status, &body.encode_to_vec(), Some(key));
                Err(body.into())
            }
            Reply::Offline => {
                finish(0, &[], Some("offline"));
                Err(SdkError::offline())
            }
        }
    }
}

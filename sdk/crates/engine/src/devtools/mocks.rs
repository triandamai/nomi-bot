//! Replies that DevTools gives instead of the server. They are gone when the app restarts.

use std::sync::PoisonError;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::DevTools;
use super::wire::parse_body;

/// Asked for by the SDK itself. Faking it would sign someone out for real.
const NEVER: &str = "accounts/Refresh";
/// What the server refuses with, and the status it sends along.
const REFUSALS: &[(&str, i32)] = &[
    ("version_conflict", 409),
    ("not_found", 404),
    ("limited", 429),
    ("internal", 500),
    ("signed_out", 401),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Success(Vec<u8>),
    Refused(i32, &'static str),
    Offline,
}

pub struct Answer {
    pub mock_id: i64,
    pub delay: Duration,
    pub reply: Reply,
}

struct Mock {
    id: i64,
    /// Such as `notes/Update`, or `notes/*` for every method.
    path: String,
    reply: Reply,
    /// The success as it was written.
    body: String,
    delay_ms: u32,
    on: bool,
    used: i64,
}

#[derive(Default)]
pub struct Mocks {
    /// Newest first.
    items: Vec<Mock>,
    paused: bool,
}

#[derive(Serialize)]
pub struct MockItem {
    pub id: i64,
    pub path: String,
    pub reply: &'static str,
    pub error: &'static str,
    pub body: String,
    pub delay_ms: u32,
    pub on: bool,
    pub used: i64,
}

#[derive(Serialize)]
pub struct MockList {
    pub on: bool,
    pub items: Vec<MockItem>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct SaveMockRequest {
    /// 0 for a new one.
    pub id: i64,
    pub path: String,
    /// `success`, `error` or `offline`.
    pub reply: String,
    /// For `error`: what the server would refuse with.
    pub error: String,
    /// For `success`, written like the bodies in the log.
    pub body: String,
    pub delay_ms: u32,
    /// The person knows that a faked save never reaches the server.
    pub confirmed: bool,
}

/// Nothing was saved if there is a problem or it needs confirmation.
#[derive(Default, Serialize)]
pub struct MockSaved {
    pub id: i64,
    /// What is wrong: `path`, `reply` or `body`.
    pub problem: &'static str,
    /// Where in the body, counted from 1.
    pub line: usize,
    pub needs_confirmation: bool,
}

#[derive(Deserialize)]
pub(super) struct SetMockRequest {
    pub id: i64,
    pub on: bool,
}

#[derive(Deserialize)]
pub(super) struct SetMocksRequest {
    pub on: bool,
}

#[derive(Deserialize)]
pub(super) struct DeleteMockRequest {
    pub id: i64,
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
}

/// Files go straight to storage, so those can't be faked here.
fn can_mock(path: &str) -> bool {
    path != NEVER
        && path.split_once('/').is_some_and(|(feature, method)| {
            is_name(feature) && feature != "storage" && (method == "*" || is_name(method))
        })
}

/// Whether the commands of this path wait in the outbox, where a faked success removes them.
fn saves(path: &str) -> bool {
    let Some((feature, method)) = path.split_once('/') else {
        return false;
    };
    matches!(method, "*" | "Create" | "Update" | "Delete" | "Restore") || crate::account::queues(feature, method)
}

impl Mock {
    fn matches(&self, path: &str) -> bool {
        match self.path.strip_suffix('*') {
            Some(start) => path.starts_with(start),
            None => self.path == path,
        }
    }

    fn shown(&self) -> MockItem {
        let (reply, error) = match self.reply {
            Reply::Success(_) => ("success", ""),
            Reply::Refused(_, key) => ("error", key),
            Reply::Offline => ("offline", ""),
        };
        MockItem {
            id: self.id,
            path: self.path.clone(),
            reply,
            error,
            body: self.body.clone(),
            delay_ms: self.delay_ms,
            on: self.on,
            used: self.used,
        }
    }
}

impl DevTools {
    fn with_mocks<T>(&self, work: impl FnOnce(&mut Mocks) -> T) -> T {
        work(&mut self.mocks.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The reply to give instead of asking the server. `again` is the second try, with new tokens:
    /// `signed_out` lets that one through, so that it only tests the refresh.
    pub fn mock_for(&self, path: &str, again: bool) -> Option<Answer> {
        self.with_mocks(|mocks| {
            if mocks.paused || path == NEVER {
                return None;
            }
            let matching = mocks.items.iter_mut().filter(|mock| mock.on && mock.matches(path));
            let mock = matching.min_by_key(|mock| mock.path != path)?;
            if again && matches!(mock.reply, Reply::Refused(_, "signed_out")) {
                return None;
            }
            mock.used += 1;
            Some(Answer {
                mock_id: mock.id,
                delay: Duration::from_millis(mock.delay_ms.into()),
                reply: mock.reply.clone(),
            })
        })
    }

    pub fn list_mocks(&self) -> MockList {
        self.with_mocks(|mocks| MockList {
            on: !mocks.paused,
            items: mocks.items.iter().map(Mock::shown).collect(),
        })
    }

    /// Saves it and switches it on. There is one for each path.
    pub fn save_mock(&self, request: SaveMockRequest) -> MockSaved {
        let refuse = |problem, line| MockSaved {
            problem,
            line,
            ..MockSaved::default()
        };
        let path = request.path.trim();
        if !can_mock(path) {
            return refuse("path", 0);
        }
        let reply = match request.reply.as_str() {
            "success" => match parse_body(&request.body) {
                Ok(bytes) => Reply::Success(bytes),
                Err(line) => return refuse("body", line),
            },
            "error" => match REFUSALS.iter().find(|(key, _)| *key == request.error) {
                Some((key, status)) => Reply::Refused(*status, key),
                None => return refuse("reply", 0),
            },
            "offline" => Reply::Offline,
            _ => return refuse("reply", 0),
        };
        if matches!(reply, Reply::Success(_)) && saves(path) && !request.confirmed {
            return MockSaved {
                needs_confirmation: true,
                ..MockSaved::default()
            };
        }
        let id = self.with_mocks(|mocks| {
            let old = mocks
                .items
                .iter()
                .find(|mock| mock.id == request.id || mock.path == path);
            let (id, used) = old.map_or_else(|| (self.new_id(), 0), |mock| (mock.id, mock.used));
            mocks.items.retain(|mock| mock.id != id && mock.path != path);
            mocks.items.insert(
                0,
                Mock {
                    id,
                    path: path.into(),
                    reply,
                    body: request.body,
                    delay_ms: request.delay_ms,
                    on: true,
                    used,
                },
            );
            mocks.paused = false;
            id
        });
        self.notify();
        MockSaved {
            id,
            ..MockSaved::default()
        }
    }

    pub fn set_mock(&self, id: i64, on: bool) {
        self.with_mocks(|mocks| {
            if let Some(mock) = mocks.items.iter_mut().find(|mock| mock.id == id) {
                mock.on = on;
            }
        });
        self.notify();
    }

    pub fn set_mocks(&self, on: bool) {
        self.with_mocks(|mocks| mocks.paused = !on);
        self.notify();
    }

    pub fn delete_mock(&self, id: i64) {
        self.with_mocks(|mocks| mocks.items.retain(|mock| mock.id != id));
        self.notify();
    }
}

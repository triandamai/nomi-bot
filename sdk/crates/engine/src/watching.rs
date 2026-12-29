//! Answers a screen keeps getting: what is known now, and again whenever that changes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use foundation_proto::sync::{Refusal, WatchUpdate, event};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::engine::Inner;
use crate::{Result, SdkError};

const SHORTEST_PAUSE: Duration = Duration::from_secs(2);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// Something was changed since the last look. It's never lost, though several may count as one.
pub(crate) struct Wake {
    /// The server has to be asked again, if the answer comes from there.
    pub ask: AtomicBool,
    pub changed: Notify,
}

pub(crate) struct Watch {
    pub feature: String,
    pub wake: Arc<Wake>,
    pub task: JoinHandle<()>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(crate) struct Query {
    pub feature: String,
    pub method: String,
    pub payload: Vec<u8>,
}

struct Reports<'a> {
    inner: &'a Inner,
    id: String,
    last: Option<Result<Vec<u8>>>,
}

impl Reports<'_> {
    /// Only when it's different from the last one.
    fn tell(&mut self, answer: Result<Vec<u8>>) {
        if self.last.as_ref() == Some(&answer) {
            return;
        }
        self.last = Some(answer.clone());
        let (answer, refusal) = match answer {
            Ok(answer) => (answer, None),
            Err(error) => (vec![], Some(refusal(error))),
        };
        self.inner.tell(event::Kind::Watch(WatchUpdate {
            id: self.id.clone(),
            answer,
            refusal,
        }));
    }
}

pub(crate) fn refusal(error: SdkError) -> Refusal {
    Refusal {
        key: error.key,
        details: error.details,
    }
}

pub(crate) async fn run(inner: Arc<Inner>, id: String, wake: Arc<Wake>, query: Query) {
    let mut reports = Reports {
        inner: &inner,
        id,
        last: None,
    };
    let mut pause = SHORTEST_PAUSE;
    loop {
        let mut again = false;
        // What is known shows before anything is asked.
        if let Some(answer) = inner.known(&query).await {
            reports.tell(answer);
        }
        if wake.ask.swap(false, Ordering::AcqRel) && inner.is_remote(&query.feature) {
            match inner.ask(&query).await {
                Err(error) if error.is_temporary() => {
                    again = true;
                    if reports.last.is_none() {
                        reports.tell(Err(error));
                    }
                }
                answer => {
                    pause = SHORTEST_PAUSE;
                    reports.tell(answer);
                }
            }
        }
        if !again {
            wake.changed.notified().await;
        } else if tokio::time::timeout(pause, wake.changed.notified()).await.is_err() {
            pause = LONGEST_PAUSE.min(pause * 2);
            wake.ask.store(true, Ordering::Release);
        }
        let mut active = inner.active.subscribe();
        let _ = active.wait_for(|active| *active).await;
    }
}

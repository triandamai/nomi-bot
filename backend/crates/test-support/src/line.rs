//! A way to storage that can break in the middle of a file.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;

use foundation_core::config;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use crate::storage_settings;

#[derive(Default)]
struct State {
    down: AtomicBool,
    /// How many more bytes go to storage before the line breaks. Below zero there is no end.
    left: AtomicI64,
    sent: AtomicI64,
    /// After how many bytes everything stands still, without the connection ending. Zero is never.
    hold: AtomicI64,
}

pub struct StorageLine {
    address: String,
    state: Arc<State>,
    task: JoinHandle<()>,
}

impl StorageLine {
    pub async fn open() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let address = format!("http://{}", listener.local_addr().expect("an address"));
        let state = Arc::new(State::default());
        state.left.store(-1, Ordering::SeqCst);
        let shared = state.clone();
        let task = tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                tokio::spawn(carry(near, shared.clone()));
            }
        });
        Self { address, state, task }
    }

    /// For a server whose links go through here.
    pub fn settings(&self) -> config::Storage {
        config::Storage {
            endpoint: self.address.clone(),
            ..storage_settings()
        }
    }

    pub fn set_down(&self, down: bool) {
        self.state.down.store(down, Ordering::SeqCst);
    }

    /// Lets this many bytes through to storage, and then nothing any more.
    pub fn break_after(&self, bytes: i64) {
        self.state.left.store(bytes, Ordering::SeqCst);
    }

    /// Lets this many bytes through and then stands still, until it is told to go on.
    pub fn hold_after(&self, bytes: i64) {
        self.state.hold.store(bytes, Ordering::SeqCst);
    }

    pub fn go_on(&self) {
        self.state.hold.store(0, Ordering::SeqCst);
    }

    pub fn is_down(&self) -> bool {
        self.state.down.load(Ordering::SeqCst)
    }

    /// Bytes that went to storage since the last time this was asked.
    pub fn sent(&self) -> i64 {
        self.state.sent.swap(0, Ordering::SeqCst)
    }
}

impl Drop for StorageLine {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Ends the connection when the line is down, in whatever state it is.
async fn carry(near: TcpStream, state: Arc<State>) {
    if state.down.load(Ordering::SeqCst) {
        return;
    }
    let endpoint = storage_settings().endpoint;
    let Ok(far) = TcpStream::connect(endpoint.trim_start_matches("http://")).await else {
        return;
    };
    let ((mut near_in, mut near_out), (mut far_in, mut far_out)) = (near.into_split(), far.into_split());
    let there = async {
        let mut piece = vec![0; 64 * 1024];
        while let Ok(length @ 1..) = near_in.read(&mut piece).await {
            if state.down.load(Ordering::SeqCst) || far_out.write_all(&piece[..length]).await.is_err() {
                return;
            }
            let length = length as i64;
            while (1..=state.sent.load(Ordering::SeqCst)).contains(&state.hold.load(Ordering::SeqCst)) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            state.sent.fetch_add(length, Ordering::SeqCst);
            let left = state.left.load(Ordering::SeqCst);
            if left >= 0 && state.left.fetch_sub(length, Ordering::SeqCst) <= length {
                state.left.store(-1, Ordering::SeqCst);
                state.down.store(true, Ordering::SeqCst);
                return;
            }
        }
    };
    let back = async {
        let mut piece = vec![0; 64 * 1024];
        while let Ok(length @ 1..) = far_in.read(&mut piece).await {
            if state.down.load(Ordering::SeqCst) || near_out.write_all(&piece[..length]).await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        () = there => {}
        () = back => {}
    }
}

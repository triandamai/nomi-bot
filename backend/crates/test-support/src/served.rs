//! The test server on a real port, with a network that can be broken.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::TestApp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Network {
    Up,
    /// Nothing arrives.
    Down,
    /// The server does everything, but its answers get lost.
    LosesAnswers,
}

#[derive(Default)]
struct Wire {
    network: AtomicU8,
    requests: AtomicUsize,
}

pub struct Served {
    pub url: String,
    wire: Arc<Wire>,
    server: JoinHandle<()>,
}

impl Served {
    pub fn network(&self, network: Network) {
        self.wire.network.store(network as u8, Ordering::SeqCst);
    }

    /// How many requests were made, whether or not they arrived.
    pub fn requests(&self) -> usize {
        self.wire.requests.load(Ordering::SeqCst)
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        self.server.abort();
    }
}

async fn carry(State(wire): State<Arc<Wire>>, request: Request, next: Next) -> Response {
    wire.requests.fetch_add(1, Ordering::SeqCst);
    let network = wire.network.load(Ordering::SeqCst);
    // What a gateway would say when it can't reach the server.
    let lost = (StatusCode::BAD_GATEWAY, "<h1>Bad gateway</h1>").into_response();
    if network == Network::Down as u8 {
        return lost;
    }
    let answer = next.run(request).await;
    if network == Network::LosesAnswers as u8 {
        lost
    } else {
        answer
    }
}

impl TestApp {
    /// A way to this server over HTTP. Each has a network of its own.
    pub async fn serve(&self) -> Served {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let url = format!("http://{}", listener.local_addr().expect("an address"));
        let wire = Arc::new(Wire::default());
        let router = self.router.clone().layer(from_fn_with_state(wire.clone(), carry));
        let server = tokio::spawn(async move { axum::serve(listener, router).await.expect("a server") });
        Served { url, wire, server }
    }
}

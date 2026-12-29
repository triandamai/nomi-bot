//! The connection to the broker. A message only says that something changed, so all it does is
//! wake the sync.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use foundation_proto::realtime::{BrokerToken, TokenRequest};
use prost::Message;
use rumqttc::{AsyncClient, Event, EventLoop, MqttOptions, Packet, QoS, SubscribeFilter, TlsConfiguration, Transport};
use url::Url;
use uuid::Uuid;

use crate::engine::{Inner, lock};
use crate::server::tls;
use crate::{Result, SdkError, now_ms};

const LONGEST_PAUSE: Duration = Duration::from_secs(15);
const RENEW_EARLY_MS: i64 = 60_000;

pub(crate) async fn run(inner: Arc<Inner>) {
    let mut active = inner.active.subscribe();
    let mut pause = Duration::from_millis(500);
    loop {
        let _ = active.wait_for(|active| *active).await;
        let result = tokio::select! {
            result = listen(&inner) => result,
            _ = active.wait_for(|active| !*active) => {
                #[cfg(feature = "devtools")]
                inner.devtools.live_off("App moved to background");
                Ok(())
            }
        };
        let was_online = inner.online.swap(false, Ordering::Relaxed);
        inner.tell_status();
        match result {
            Err(error) if error.key == "signed_out" => {
                #[cfg(feature = "devtools")]
                inner.devtools.live_off("Signed out");
                return inner.signed_out();
            }
            Err(_) if !was_online => {
                wait(&inner, pause).await;
                pause = LONGEST_PAUSE.min(pause * 2);
            }
            // Lost after working. Everyone may be coming back at once, so spread out a little.
            Err(_) => {
                pause = Duration::from_millis(500);
                let spread = u64::from(Uuid::new_v7(uuid::Timestamp::now(uuid::NoContext)).as_bytes()[15]);
                wait(&inner, Duration::from_millis(100 + spread * 4)).await;
            }
            Ok(()) => pause = Duration::from_millis(500),
        }
    }
}

async fn wait(#[cfg_attr(not(feature = "devtools"), allow(unused_variables))] inner: &Inner, pause: Duration) {
    #[cfg(feature = "devtools")]
    inner.devtools.live_wait(pause).await;
    #[cfg(not(feature = "devtools"))]
    tokio::time::sleep(pause).await;
}

/// Listens until the token is nearly over or its topics may have changed. Both need a new one.
async fn listen(inner: &Inner) -> Result<()> {
    let request = TokenRequest {}.encode_to_vec();
    let token = inner.server.call("realtime/Token", Uuid::now_v7(), request).await?;
    let token = BrokerToken::decode(token.as_slice())?;
    #[cfg(feature = "devtools")]
    inner.devtools.live_connecting(
        &broker_address(&token.url, inner.server.host()),
        &token.topics,
        token.expires_at_ms - RENEW_EARLY_MS,
    );
    let (client, mut events) = connect(&token, inner.server.host())?;
    let topics = token
        .topics
        .iter()
        .map(|topic| SubscribeFilter::new(topic.clone(), QoS::AtLeastOnce));
    client.subscribe_many(topics).await.map_err(|_error| {
        #[cfg(feature = "devtools")]
        inner
            .devtools
            .live_lost("closed", &format!("Subscribe failed: {_error}"));
        SdkError::offline()
    })?;

    let left = u64::try_from(token.expires_at_ms - RENEW_EARLY_MS - now_ms()).unwrap_or(0);
    let renew = tokio::time::sleep(Duration::from_millis(left.max(10_000)));
    tokio::pin!(renew);
    loop {
        let event = tokio::select! {
            event = events.poll() => event,
            () = &mut renew => {
                #[cfg(feature = "devtools")]
                inner.devtools.record_realtime("token_renew", "", "Broker token expiring, renewing", &[]);
                return Ok(());
            }
        };
        match event {
            Ok(Event::Incoming(Packet::SubAck(_))) => {
                inner.online.store(true, Ordering::Relaxed);
                #[cfg(feature = "devtools")]
                inner.devtools.live_online();
                // Whatever changed before we were listening.
                let mut needs = lock(&inner.needs);
                needs.workspaces = true;
                needs.every_workspace = true;
                drop(needs);
                inner.tell_status();
                inner.ask_again(None);
                inner.wake.notify_one();
            }
            Ok(Event::Incoming(Packet::Publish(message))) => {
                #[cfg(feature = "devtools")]
                inner.devtools.record_realtime(
                    "message",
                    &message.topic,
                    &format!("Incoming publish ({} B)", message.payload.len()),
                    &message.payload,
                );
                let mut parts = message.topic.split('/');
                match (parts.next(), parts.next()) {
                    (Some("workspace"), Some(id)) => {
                        lock(&inner.needs).some.insert(id.into());
                        inner.wake.notify_one();
                    }
                    // Workspaces were joined, left or renamed.
                    _ => return Ok(()),
                }
            }
            Ok(_) => {}
            Err(error) => {
                tracing::info!(%error, "live updates stopped");
                #[cfg(feature = "devtools")]
                inner.devtools.live_lost(
                    crate::devtools::live_reason(&error),
                    &format!("Connection lost: {error}"),
                );
                return Err(SdkError::offline());
            }
        }
    }
}

/// Where the broker is. A server on someone's own computer calls it `localhost`, which on an emulator
/// or a phone is that device itself. The broker then is where the server is.
fn broker_host<'a>(broker: &'a Url, server: Option<&'a str>) -> Option<&'a str> {
    match broker.host_str() {
        Some("localhost" | "127.0.0.1") if server.is_some() => server,
        host => host,
    }
}

#[cfg(feature = "devtools")]
fn broker_address(broker: &str, server: Option<&str>) -> String {
    Url::parse(broker)
        .ok()
        .and_then(|url| {
            let port = url.port().unwrap_or(if url.scheme() == "mqtts" { 8883 } else { 1883 });
            Some(format!("{}:{port}", broker_host(&url, server)?))
        })
        .unwrap_or_default()
}

fn connect(token: &BrokerToken, server: Option<&str>) -> Result<(AsyncClient, EventLoop)> {
    let wrong = || {
        tracing::error!("the server gave a broker address that can't be used");
        SdkError::new("internal")
    };
    let url = Url::parse(&token.url).map_err(|_| wrong())?;
    let secure = match url.scheme() {
        "mqtts" => true,
        "mqtt" => false,
        _ => return Err(wrong()),
    };
    let port = url.port().unwrap_or(if secure { 8883 } else { 1883 });
    let mut options = MqttOptions::new(&token.client_id, broker_host(&url, server).ok_or_else(wrong)?, port);
    options
        .set_credentials("device", &token.token)
        .set_keep_alive(Duration::from_secs(30));
    if secure {
        options.set_transport(Transport::Tls(TlsConfiguration::Rustls(tls())));
    }
    Ok(AsyncClient::new(options, 16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broker_at_localhost_is_where_the_server_is() {
        let host = |broker, server| {
            broker_host(&Url::parse(broker).unwrap(), Some(server))
                .unwrap()
                .to_string()
        };
        assert_eq!(host("mqtt://localhost:1883", "10.0.2.2"), "10.0.2.2");
        assert_eq!(host("mqtt://127.0.0.1:1883", "192.168.1.5"), "192.168.1.5");
        assert_eq!(host("mqtt://localhost:1883", "localhost"), "localhost");
        assert_eq!(
            host("mqtts://broker.example.com", "api.example.com"),
            "broker.example.com"
        );
    }
}

//! What the real broker allows. These protect every workspace's privacy, so they run against the
//! image that is deployed, not against a stand-in.

use std::time::Duration;

use foundation_core::topics;
use foundation_realtime::{Broker, BrokerTokens, TOKEN_LIFETIME};
use jsonwebtoken::{EncodingKey, Header, encode, get_current_timestamp};
use rumqttc::{AsyncClient, Event, EventLoop, MqttOptions, Packet, QoS, SubscribeReasonCode, Transport};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

const SECRET: &str = "development-only-broker-secret-change-me";
const API_TOKEN: &str = "development-only-broker-api-token-change-me";

struct Device {
    client: AsyncClient,
    events: EventLoop,
}

/// Signs in to the broker. `Err` when it refuses.
async fn connect(client_id: &str, token: &str) -> Result<Device, String> {
    let options = MqttOptions::new(client_id, "127.0.0.1", 1893);
    connect_with(options, token).await
}

async fn connect_with(mut options: MqttOptions, token: &str) -> Result<Device, String> {
    options
        .set_credentials("device", token)
        .set_keep_alive(Duration::from_secs(20));
    let (client, mut events) = AsyncClient::new(options, 10);
    let answer = tokio::time::timeout(Duration::from_secs(5), events.poll())
        .await
        .expect("an answer");
    match answer {
        Ok(Event::Incoming(Packet::ConnAck(_))) => Ok(Device { client, events }),
        other => Err(format!("{other:?}")),
    }
}

impl Device {
    /// The next packet, `None` when the connection ended, or a panic after `patience`.
    async fn next(&mut self, patience: Duration) -> Option<Packet> {
        let waiting = async {
            loop {
                match self.events.poll().await {
                    Ok(Event::Incoming(Packet::PingResp)) | Ok(Event::Outgoing(_)) => {}
                    Ok(Event::Incoming(packet)) => return Some(packet),
                    Err(_) => return None,
                }
            }
        };
        tokio::time::timeout(patience, waiting)
            .await
            .expect("something to happen")
    }

    /// Whether the broker let it listen. Being thrown out counts as no.
    async fn listen(&mut self, topic: &str) -> bool {
        self.client.subscribe(topic, QoS::AtLeastOnce).await.unwrap();
        match self.next(Duration::from_secs(5)).await {
            Some(Packet::SubAck(answer)) => matches!(answer.return_codes[..], [SubscribeReasonCode::Success(_)]),
            Some(other) => panic!("{other:?}"),
            None => false,
        }
    }

    /// Nothing arrives for a moment, though the connection may end.
    async fn hears_nothing(&mut self) -> bool {
        tokio::time::timeout(Duration::from_millis(500), async {
            loop {
                match self.events.poll().await {
                    Ok(Event::Incoming(Packet::Publish(_))) => return,
                    Ok(_) => {}
                    Err(_) => std::future::pending::<()>().await,
                }
            }
        })
        .await
        .is_err()
    }
}

fn tokens() -> BrokerTokens {
    BrokerTokens::new(SECRET).unwrap()
}

fn new_id() -> String {
    Uuid::now_v7().to_string()
}

async fn device_for(topics: &[String]) -> Device {
    let id = new_id();
    connect(&id, &tokens().listen(&id, topics, TOKEN_LIFETIME).unwrap().0)
        .await
        .unwrap()
}

fn server() -> Broker {
    Broker::new("http://127.0.0.1:6093", API_TOKEN).unwrap()
}

#[tokio::test]
async fn a_change_reaches_the_devices_that_may_see_it() {
    let topic = topics::workspace(Uuid::now_v7());
    let mut device = device_for(std::slice::from_ref(&topic)).await;
    assert!(device.listen(&topic).await);
    server().publish(&topic, b"changed").await.unwrap();
    let Some(Packet::Publish(message)) = device.next(Duration::from_secs(5)).await else {
        panic!("no message")
    };
    assert_eq!(
        (message.topic.as_str(), &message.payload[..]),
        (topic.as_str(), &b"changed"[..])
    );
}

#[tokio::test]
async fn topics_that_are_not_in_the_token_are_refused() {
    let mine = topics::workspace(Uuid::now_v7());
    let other = topics::workspace(Uuid::now_v7());
    let wildcards = [
        "#",
        "+/+/+",
        "workspace/#",
        "workspace/+/events",
        "$SYS/#",
        "$share/group/workspace/+/events",
    ];
    let shared = format!("$share/group/{other}");
    for topic in wildcards.into_iter().chain([other.as_str(), shared.as_str()]) {
        let mut device = device_for(std::slice::from_ref(&mine)).await;
        let allowed = device.listen(topic).await;
        server().publish(&other, b"private").await.unwrap();
        assert!(device.hears_nothing().await, "{topic} heard another workspace");
        assert!(!allowed, "{topic} was allowed");
    }
}

#[tokio::test]
async fn devices_cannot_publish() {
    let topic = topics::workspace(Uuid::now_v7());
    let mut listener = device_for(std::slice::from_ref(&topic)).await;
    assert!(listener.listen(&topic).await);
    for retain in [false, true] {
        let mut device = device_for(std::slice::from_ref(&topic)).await;
        device
            .client
            .publish(&topic, QoS::AtLeastOnce, retain, "forged")
            .await
            .unwrap();
        let _ = tokio::time::timeout(Duration::from_millis(300), device.events.poll()).await;
        let _ = tokio::time::timeout(Duration::from_millis(300), device.events.poll()).await;
    }
    assert!(listener.hears_nothing().await);
}

/// A known gap in RMQTT 0.24, closed upstream by rmqtt#534. It is harmless here because signals are
/// only hints: see `Signal` in realtime.proto. When this fails after an upgrade, the gap is gone.
/// Turn the assertion around then.
#[tokio::test]
async fn a_last_will_still_gets_past_the_topic_rules() {
    let topic = topics::workspace(Uuid::now_v7());
    let mut listener = device_for(std::slice::from_ref(&topic)).await;
    assert!(listener.listen(&topic).await);
    let id = new_id();
    let token = tokens()
        .listen(&id, &[topics::user(Uuid::now_v7())], TOKEN_LIFETIME)
        .unwrap()
        .0;
    let mut options = MqttOptions::new(&id, "127.0.0.1", 1893);
    options.set_last_will(rumqttc::LastWill::new(&topic, "forged", QoS::AtLeastOnce, false));
    // Dropped without saying goodbye, which is what sends a last will.
    drop(connect_with(options, &token).await.unwrap());
    assert!(!listener.hears_nothing().await);
}

#[tokio::test]
async fn only_the_devices_own_valid_token_connects() {
    let id = new_id();
    let topic = [topics::user(Uuid::now_v7())];
    let good = tokens().listen(&id, &topic, TOKEN_LIFETIME).unwrap().0;
    connect(&id, &good).await.map(|_| ()).expect("the right token works");

    let claims = |audience: &str, exp: u64| json!({ "aud": audience, "exp": exp, "clientid": id, "acl": [] });
    let sign = |claims, secret: &str| {
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_bytes()).unwrap(),
        )
        .unwrap()
    };
    let now = get_current_timestamp();
    let without_id = json!({ "aud": "broker", "exp": now + 60, "acl": [] });
    for (what, client_id, token) in [
        ("another device's token", new_id(), good.clone()),
        (
            "another secret",
            id.clone(),
            sign(claims("broker", now + 60), "another-secret-of-the-same-length-really"),
        ),
        ("a token for the API", id.clone(), sign(claims("api", now + 60), SECRET)),
        (
            "expired, beyond the 60 seconds the broker forgives",
            id.clone(),
            sign(claims("broker", now - 90), SECRET),
        ),
        ("no client id in it", id.clone(), sign(without_id, SECRET)),
        ("nonsense", id.clone(), "nonsense".into()),
        ("empty", id.clone(), String::new()),
    ] {
        assert!(connect(&client_id, &token).await.is_err(), "{what} was let in");
    }

    let mut options = MqttOptions::new(new_id(), "127.0.0.1", 1893);
    options.set_keep_alive(Duration::from_secs(20));
    let (_client, mut events) = AsyncClient::new(options, 10);
    assert!(events.poll().await.is_err(), "no credentials at all were let in");
}

#[tokio::test]
async fn a_connection_ends_soon_after_its_token() {
    let id = new_id();
    let token = tokens().listen(&id, &[], Duration::from_secs(2)).unwrap().0;
    let mut options = MqttOptions::new(&id, "127.0.0.1", 1893);
    options
        .set_credentials("device", &token)
        .set_keep_alive(Duration::from_secs(5));
    let (_client, mut events) = AsyncClient::new(options, 10);
    let ended = async { while events.poll().await.is_ok() {} };
    tokio::time::timeout(Duration::from_secs(12), ended)
        .await
        .expect("the broker to end the connection");
}

async fn api_without_password(path: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect("127.0.0.1:6093").await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: broker\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    answer.lines().next().unwrap_or_default().to_owned()
}

#[tokio::test]
async fn the_server_can_disconnect_a_device() {
    let id = new_id();
    let topic = [topics::user(Uuid::now_v7())];
    let mut device = connect(&id, &tokens().listen(&id, &topic, TOKEN_LIFETIME).unwrap().0)
        .await
        .unwrap();
    assert!(device.listen(&topic[0]).await);
    let wrong = Broker::new("http://127.0.0.1:6093", "wrong").unwrap();
    assert!(wrong.disconnect(id.parse().unwrap()).await.is_err());
    assert!(wrong.publish(&topic[0], b"forged").await.is_err());
    assert!(
        api_without_password(&format!("/api/v1/clients/{id}"))
            .await
            .contains("401")
    );
    server().disconnect(id.parse().unwrap()).await.unwrap();
    server()
        .disconnect(Uuid::now_v7())
        .await
        .expect("no problem when it isn't there");
    assert!(device.next(Duration::from_secs(5)).await.is_none());
}

#[tokio::test]
async fn the_website_can_connect_over_a_web_socket() {
    let id = new_id();
    let topic = [topics::user(Uuid::now_v7())];
    let token = tokens().listen(&id, &topic, TOKEN_LIFETIME).unwrap().0;
    let options = || {
        let mut options = MqttOptions::new(&id, "ws://127.0.0.1:8093/mqtt", 8093);
        options.set_transport(Transport::Ws);
        options
    };
    let mut device = connect_with(options(), &token).await.unwrap();
    assert!(device.listen(&topic[0]).await);
    assert!(connect_with(options(), "nonsense").await.is_err());
}

//! Against the test mailbox from `infra/compose.yml`.

use foundation_core::config::{Smtp, SmtpSecurity};
use foundation_mail::{Email, Mailer, SmtpMailer};

fn smtp(port: u16) -> Smtp {
    Smtp {
        host: "127.0.0.1".into(),
        port,
        security: SmtpSecurity::None,
        username: None,
        password: None,
        from: "App <hello@example.com>".into(),
    }
}

fn email() -> Email {
    Email {
        to: "ayu@example.com".into(),
        subject: "Kode Anda 123456".into(),
        text: "Halo — é".into(),
    }
}

#[tokio::test]
async fn an_email_is_delivered() {
    SmtpMailer::new(&smtp(1026)).unwrap().send(email()).await.unwrap();
}

#[tokio::test]
async fn a_server_that_is_down_is_an_error() {
    assert!(SmtpMailer::new(&smtp(1)).unwrap().send(email()).await.is_err());
}

#[test]
fn a_sender_that_is_not_an_address_stops_the_start() {
    assert!(
        SmtpMailer::new(&Smtp {
            from: "App".into(),
            ..smtp(1026)
        })
        .is_err()
    );
}

#[tokio::test]
async fn a_refusal_does_not_repeat_the_address() {
    // A mail server that refuses everything and quotes the address, as many do.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut connection, _) = listener.accept().await.unwrap();
        connection.write_all(b"220 ready\r\n").await.unwrap();
        let mut buffer = [0; 1024];
        while connection.read(&mut buffer).await.is_ok_and(|length| length > 0) {
            let answer: &[u8] = if buffer.starts_with(b"EHLO") {
                b"250 hello\r\n"
            } else {
                b"550 no ayu@example.com\r\n"
            };
            connection.write_all(answer).await.unwrap();
        }
    });
    let error = SmtpMailer::new(&smtp(port))
        .unwrap()
        .send(email())
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("550") && !error.contains("ayu"), "{error}");
}

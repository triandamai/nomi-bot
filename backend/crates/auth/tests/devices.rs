use foundation_proto::accounts::*;
use foundation_test_support::{Person, TestApp, app, new_device};
use sqlx::AssertSqlSafe;

async fn refresh(app: &TestApp, token: &str) -> Result<Session, String> {
    app.call(
        "accounts/Refresh",
        None,
        &RefreshRequest {
            refresh_token: token.into(),
        },
    )
    .await
}

async fn me(app: &TestApp, token: &str) -> Result<User, String> {
    app.call("accounts/Me", Some(token), &MeRequest {}).await
}

async fn second_device(app: &TestApp, person: &Person) -> Session {
    let request = SignInWithPasswordRequest {
        email: person.email.clone(),
        password: person.password.clone(),
        device: new_device(),
    };
    app.call("accounts/SignInWithPassword", None, &request).await.unwrap()
}

/// Makes every swap so far look `seconds` older.
async fn later(app: &TestApp, seconds: u32) {
    let sql = format!("UPDATE refresh_tokens SET replaced_at = replaced_at - interval '{seconds} seconds'");
    sqlx::query(AssertSqlSafe(sql)).execute(&app.db).await.unwrap();
}

#[tokio::test]
async fn a_lost_answer_can_be_asked_for_again() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let lost = refresh(&app, &ayu.refresh_token).await.unwrap();
    later(&app, 50).await;
    let retried = refresh(&app, &ayu.refresh_token).await.unwrap();
    assert_ne!(lost.refresh_token, retried.refresh_token);
    assert_eq!(retried.device_id, ayu.device_id);
    me(&app, &retried.access_token).await.unwrap();
    // Going on with the retried pair works, however long ago the lost one was.
    let next = refresh(&app, &retried.refresh_token).await.unwrap();
    later(&app, 3_600).await;
    refresh(&app, &next.refresh_token).await.unwrap();
}

#[tokio::test]
async fn an_old_token_used_later_signs_that_device_out() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = second_device(&app, &ayu).await;
    let newest = refresh(&app, &ayu.refresh_token).await.unwrap();
    later(&app, 61).await;

    assert_eq!(refresh(&app, &ayu.refresh_token).await.unwrap_err(), "signed_out");
    assert_eq!(refresh(&app, &newest.refresh_token).await.unwrap_err(), "signed_out");
    assert_eq!(me(&app, &newest.access_token).await.unwrap_err(), "signed_out");
    me(&app, &phone.access_token).await.unwrap();
    refresh(&app, &phone.refresh_token).await.unwrap();
}

#[tokio::test]
async fn a_forgotten_twin_token_counts_as_old_once_the_other_is_used() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let twin = refresh(&app, &ayu.refresh_token).await.unwrap();
    let used = refresh(&app, &ayu.refresh_token).await.unwrap();
    refresh(&app, &used.refresh_token).await.unwrap();
    later(&app, 61).await;
    assert_eq!(refresh(&app, &twin.refresh_token).await.unwrap_err(), "signed_out");
}

#[tokio::test]
async fn ten_refreshes_at_once_keep_the_device_signed_in() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let calls: Vec<_> = (0..10).map(|_| refresh(&app, &ayu.refresh_token)).collect();
    let mut last = None;
    for answer in futures::future::join_all(calls).await {
        let session = answer.unwrap();
        me(&app, &session.access_token).await.unwrap();
        last = Some(session);
    }
    refresh(&app, &last.unwrap().refresh_token).await.unwrap();
    assert_eq!(app.signed_in_devices(&ayu.email).await, 1);
}

#[tokio::test]
async fn an_expired_or_made_up_refresh_token_is_refused() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    assert_eq!(refresh(&app, "made-up").await.unwrap_err(), "signed_out");
    sqlx::query("UPDATE refresh_tokens SET expires_at = now()")
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(refresh(&app, &ayu.refresh_token).await.unwrap_err(), "signed_out");
}

#[tokio::test]
async fn refresh_tokens_are_never_stored() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let stored: Vec<String> = sqlx::query_scalar("SELECT t::text FROM refresh_tokens t")
        .fetch_all(&app.db)
        .await
        .unwrap();
    assert!(!stored.is_empty() && stored.iter().all(|row| !row.contains(&ayu.refresh_token)));
}

#[tokio::test]
async fn a_device_can_be_signed_out_from_another() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = second_device(&app, &ayu).await;
    let list: DeviceList = app
        .call("accounts/ListDevices", Some(&ayu.access_token), &ListDevicesRequest {})
        .await
        .unwrap();
    assert_eq!(list.items.len(), 2);
    let current: Vec<_> = list
        .items
        .iter()
        .filter(|device| device.current)
        .map(|device| &device.id)
        .collect();
    assert_eq!(current, [&ayu.device_id]);

    let request = SignOutDeviceRequest {
        id: phone.device_id.clone(),
    };
    let _: Done = app
        .call("accounts/SignOutDevice", Some(&ayu.access_token), &request)
        .await
        .unwrap();
    assert_eq!(me(&app, &phone.access_token).await.unwrap_err(), "signed_out");
    assert_eq!(refresh(&app, &phone.refresh_token).await.unwrap_err(), "signed_out");
    me(&app, &ayu.access_token).await.unwrap();

    let _: Done = app
        .call("accounts/SignOut", Some(&ayu.access_token), &SignOutRequest {})
        .await
        .unwrap();
    assert_eq!(me(&app, &ayu.access_token).await.unwrap_err(), "signed_out");
}

#[tokio::test]
async fn other_peoples_devices_do_not_exist() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    for id in [ayu.device_id.as_str(), "not-an-id"] {
        let answer: Result<Done, _> = app
            .call(
                "accounts/SignOutDevice",
                Some(&budi.access_token),
                &SignOutDeviceRequest { id: id.into() },
            )
            .await;
        assert_eq!(answer.unwrap_err(), "not_found");
    }
    me(&app, &ayu.access_token).await.unwrap();
}

#[tokio::test]
async fn access_tokens_cannot_be_forged() {
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let user = ayu.user_id.clone();
    let claims = |audience: &str, expires: u64| serde_json::json!({ "sub": user, "device": ayu.device_id, "aud": audience, "exp": expires });
    let sign = |secret: &str, algorithm, claims: &serde_json::Value| {
        encode(
            &Header::new(algorithm),
            claims,
            &EncodingKey::from_secret(secret.as_bytes()).unwrap(),
        )
        .unwrap()
    };
    let secret = foundation_test_support::TOKEN_SECRET;
    let soon = get_current_timestamp() + 600;
    // The same recipe with the right values works, so each refusal below is for the one difference.
    me(&app, &sign(secret, Algorithm::HS256, &claims("api", soon)))
        .await
        .unwrap();

    let parts: Vec<_> = ayu.access_token.split('.').collect();
    let hex_free = |text: &str| base64(text.as_bytes());
    let none = format!("{}.{}.", hex_free(r#"{"alg":"none","typ":"JWT"}"#), parts[1]);
    let swapped = format!(
        "{}.{}.{}",
        parts[0],
        hex_free(&claims("api", soon + 9_999).to_string()),
        parts[2]
    );
    for (what, token) in [
        (
            "another secret",
            sign(
                "another-secret-of-the-same-length",
                Algorithm::HS256,
                &claims("api", soon),
            ),
        ),
        (
            "another algorithm",
            sign(secret, Algorithm::HS512, &claims("api", soon)),
        ),
        (
            "another purpose",
            sign(secret, Algorithm::HS256, &claims("realtime", soon)),
        ),
        ("expired", sign(secret, Algorithm::HS256, &claims("api", soon - 700))),
        ("no signature", none),
        ("changed payload", swapped),
        ("nonsense", "nonsense".into()),
    ] {
        assert_eq!(me(&app, &token).await.unwrap_err(), "signed_out", "{what}");
    }
}

/// Unpadded URL-safe base64, as tokens use.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bits = |chunk: &[u8]| (0..3).fold(0u32, |sum, i| sum << 8 | u32::from(*chunk.get(i).unwrap_or(&0)));
    let letters = |chunk: &[u8]| {
        let bits = bits(chunk);
        (0..=chunk.len())
            .map(|i| LETTERS[(bits >> (18 - 6 * i) & 63) as usize] as char)
            .collect::<String>()
    };
    bytes.chunks(3).map(letters).collect()
}

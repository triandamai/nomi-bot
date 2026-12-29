use std::time::{Duration, Instant};

use foundation_proto::accounts::*;
use foundation_test_support::{Person, Setup, TestApp, app, app_with, new_device};

const PASSWORD: &str = "correct horse battery";

async fn request_code(app: &TestApp, email: &str) -> Result<CodeSent, String> {
    app.call(
        "accounts/SendCode",
        None,
        &SendCodeRequest {
            email: email.into(),
            language: "en".into(),
        },
    )
    .await
}

async fn with_code(app: &TestApp, email: &str, code: &str) -> Result<Session, String> {
    let request = SignInWithCodeRequest {
        email: email.into(),
        code: code.into(),
        device: new_device(),
    };
    app.call("accounts/SignInWithCode", None, &request).await
}

async fn with_password(app: &TestApp, email: &str, password: &str) -> Result<Session, String> {
    let request = SignInWithPasswordRequest {
        email: email.into(),
        password: password.into(),
        device: new_device(),
    };
    app.call("accounts/SignInWithPassword", None, &request).await
}

async fn sign_up(app: &TestApp, email: &str, code: &str, password: Option<&str>) -> Result<Session, String> {
    let request = SignUpRequest {
        email: email.into(),
        code: code.into(),
        name: "Ayu".into(),
        password: password.map(Into::into),
        device: new_device(),
    };
    app.call("accounts/SignUp", None, &request).await
}

fn wrong(code: &str) -> String {
    let digits = code.parse::<u32>().unwrap();
    format!("{:06}", (digits + 1) % 1_000_000)
}

#[tokio::test]
async fn signing_up_with_the_emailed_code() {
    let app = app().await;
    request_code(&app, "Ayu@Example.com ").await.unwrap();
    let code = app.mailbox.code_for("ayu@example.com");
    assert_eq!(code.len(), 6);

    let session = sign_up(&app, "ayu@example.com", &code, Some(PASSWORD)).await.unwrap();
    let me: User = app
        .call("accounts/Me", Some(&session.access_token), &MeRequest {})
        .await
        .unwrap();
    assert_eq!(
        (me.email.as_str(), me.name.as_str(), me.has_password),
        ("ayu@example.com", "Ayu", true)
    );
    assert_eq!(session.user.unwrap(), me);

    // Capitals don't make another address.
    let again = with_password(&app, "AYU@example.com", PASSWORD).await.unwrap();
    assert_ne!(again.device_id, session.device_id);
}

#[tokio::test]
async fn a_code_does_not_reveal_who_has_an_account_until_it_is_right() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    app.allow_new_code(&ayu.email).await;

    let known = request_code(&app, &ayu.email).await.unwrap();
    let unknown = request_code(&app, "nobody@example.com").await.unwrap();
    assert_eq!(known, unknown);
    let wording = |email: &str| {
        app.mailbox
            .last_for(email)
            .text
            .replace(&app.mailbox.code_for(email), "")
    };
    assert_eq!(wording(&ayu.email), wording("nobody@example.com"));

    // Someone who proves the address is told, and can go on with the same code.
    let code = app.mailbox.code_for("nobody@example.com");
    assert_eq!(
        with_code(&app, "nobody@example.com", &wrong(&code)).await.unwrap_err(),
        "wrong_code"
    );
    assert_eq!(
        with_code(&app, "nobody@example.com", &code).await.unwrap_err(),
        "no_account"
    );
    sign_up(&app, "nobody@example.com", &code, None).await.unwrap();

    let code = app.mailbox.code_for(&ayu.email);
    assert_eq!(
        sign_up(&app, &ayu.email, &code, Some(PASSWORD)).await.unwrap_err(),
        "account_exists"
    );
    with_code(&app, &ayu.email, &code).await.unwrap();
}

#[tokio::test]
async fn five_wrong_tries_end_a_code() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    app.allow_new_code(&ayu.email).await;
    request_code(&app, &ayu.email).await.unwrap();
    let code = app.mailbox.code_for(&ayu.email);
    for _ in 0..4 {
        assert_eq!(
            with_code(&app, &ayu.email, &wrong(&code)).await.unwrap_err(),
            "wrong_code"
        );
    }
    assert_eq!(
        with_code(&app, &ayu.email, &wrong(&code)).await.unwrap_err(),
        "code_expired"
    );
    assert_eq!(with_code(&app, &ayu.email, &code).await.unwrap_err(), "code_expired");
}

#[tokio::test]
async fn a_code_works_once_even_for_two_answers_at_the_same_moment() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    app.allow_new_code(&ayu.email).await;
    request_code(&app, &ayu.email).await.unwrap();
    let code = app.mailbox.code_for(&ayu.email);
    let (first, second) = tokio::join!(with_code(&app, &ayu.email, &code), with_code(&app, &ayu.email, &code));
    assert_eq!([&first, &second].iter().filter(|answer| answer.is_ok()).count(), 1);
    assert_eq!(first.and(second).unwrap_err(), "code_expired");
    assert_eq!(app.signed_in_devices(&ayu.email).await, 2);
}

#[tokio::test]
async fn an_old_code_stops_working() {
    let app = app().await;
    request_code(&app, "ayu@example.com").await.unwrap();
    let old = app.mailbox.code_for("ayu@example.com");
    app.allow_new_code("ayu@example.com").await;
    request_code(&app, "ayu@example.com").await.unwrap();
    let new = app.mailbox.code_for("ayu@example.com");
    if old != new {
        assert_eq!(
            sign_up(&app, "ayu@example.com", &old, None).await.unwrap_err(),
            "wrong_code"
        );
    }
    app.forget_codes().await;
    assert_eq!(
        sign_up(&app, "ayu@example.com", &new, None).await.unwrap_err(),
        "code_expired"
    );
}

#[tokio::test]
async fn codes_are_limited_per_minute_and_per_hour() {
    let app = app().await;
    request_code(&app, "ayu@example.com").await.unwrap();
    let request = SendCodeRequest {
        email: "ayu@example.com".into(),
        language: "en".into(),
    };
    let answer = app
        .post("/api/accounts/SendCode", None, prost::Message::encode_to_vec(&request))
        .await;
    assert_eq!(answer.key(), "limited");
    let seconds: u32 = answer.error().details["retry_after_seconds"].parse().unwrap();
    assert!((50..=60).contains(&seconds));

    for _ in 1..10 {
        app.allow_new_code("ayu@example.com").await;
        request_code(&app, "ayu@example.com").await.unwrap();
    }
    app.allow_new_code("ayu@example.com").await;
    assert_eq!(request_code(&app, "ayu@example.com").await.unwrap_err(), "limited");
}

#[tokio::test]
async fn an_email_that_could_not_be_sent_can_be_asked_for_again_at_once() {
    let app = app().await;
    app.mailbox.fail_next();
    assert_eq!(request_code(&app, "ayu@example.com").await.unwrap_err(), "try_again");
    request_code(&app, "ayu@example.com").await.unwrap();
}

#[tokio::test]
async fn a_wrong_password_and_an_unknown_address_look_the_same() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    // The first hash of a program is slower, so take one out of the measurement.
    let _ = with_password(&app, "warm-up@example.com", PASSWORD).await;
    let mut times = [Duration::ZERO; 2];
    for _ in 0..4 {
        for (time, email) in times.iter_mut().zip([ayu.email.as_str(), "nobody@example.com"]) {
            let started = Instant::now();
            assert_eq!(
                with_password(&app, email, "not the password").await.unwrap_err(),
                "wrong_credentials"
            );
            *time += started.elapsed();
        }
    }
    let ratio = times[0].as_secs_f64() / times[1].as_secs_f64();
    assert!((0.4..2.5).contains(&ratio), "{times:?}");
}

#[tokio::test]
async fn ten_wrong_passwords_slow_further_tries_for_that_address_only() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    for _ in 0..10 {
        assert_eq!(
            with_password(&app, &ayu.email, "not the password").await.unwrap_err(),
            "wrong_credentials"
        );
    }
    assert_eq!(
        with_password(&app, &ayu.email, &ayu.password).await.unwrap_err(),
        "limited"
    );
    with_password(&app, &budi.email, &budi.password).await.unwrap();

    // The emailed code still lets them in.
    app.allow_new_code(&ayu.email).await;
    request_code(&app, &ayu.email).await.unwrap();
    with_code(&app, &ayu.email, &app.mailbox.code_for(&ayu.email))
        .await
        .unwrap();
}

#[tokio::test]
async fn the_right_password_clears_earlier_mistakes() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    for _ in 0..3 {
        for _ in 0..6 {
            with_password(&app, &ayu.email, "not the password").await.unwrap_err();
        }
        with_password(&app, &ayu.email, &ayu.password).await.unwrap();
    }
}

#[tokio::test]
async fn resetting_the_password_signs_out_every_device() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = with_password(&app, &ayu.email, &ayu.password).await.unwrap();
    app.allow_new_code(&ayu.email).await;
    request_code(&app, &ayu.email).await.unwrap();
    let mut request = ResetPasswordRequest {
        email: ayu.email.clone(),
        code: app.mailbox.code_for(&ayu.email),
        new_password: "too short".into(),
        device: new_device(),
    };
    let short: Result<Session, _> = app.call("accounts/ResetPassword", None, &request).await;
    assert_eq!(short.unwrap_err(), "password_too_short");

    request.new_password = "a brand new password".into();
    let session: Session = app.call("accounts/ResetPassword", None, &request).await.unwrap();
    for old in [&ayu.access_token, &phone.access_token] {
        let me: Result<User, _> = app.call("accounts/Me", Some(old), &MeRequest {}).await;
        assert_eq!(me.unwrap_err(), "signed_out");
    }
    let _: User = app
        .call("accounts/Me", Some(&session.access_token), &MeRequest {})
        .await
        .unwrap();
    assert_eq!(
        with_password(&app, &ayu.email, &ayu.password).await.unwrap_err(),
        "wrong_credentials"
    );
    with_password(&app, &ayu.email, "a brand new password").await.unwrap();
}

#[tokio::test]
async fn bad_input_is_named() {
    let app = app().await;
    for email in [
        "",
        "ayu",
        "ayu@",
        "@example.com",
        "a b@example.com",
        "ayu@example.com\nBcc: x@example.com",
    ] {
        assert_eq!(
            request_code(&app, email).await.unwrap_err(),
            "invalid_email",
            "{email:?}"
        );
    }
    request_code(&app, "ayu@example.com").await.unwrap();
    let code = app.mailbox.code_for("ayu@example.com");
    assert_eq!(
        sign_up(&app, "ayu@example.com", &code, Some("123456789"))
            .await
            .unwrap_err(),
        "password_too_short"
    );
    let long = "x".repeat(1_000);
    assert_eq!(
        sign_up(&app, "ayu@example.com", &code, Some(&long)).await.unwrap_err(),
        "password_too_long"
    );
    sign_up(&app, "ayu@example.com", &code, Some(PASSWORD)).await.unwrap();
}

#[tokio::test]
async fn a_name_can_be_changed_but_not_emptied() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let change = |name: &str| UpdateMeRequest {
        name: Some(name.into()),
    };
    let me: User = app
        .call("accounts/UpdateMe", Some(&ayu.access_token), &change("  Ayu Lestari "))
        .await
        .unwrap();
    assert_eq!(me.name, "Ayu Lestari");
    let empty: Result<User, _> = app
        .call("accounts/UpdateMe", Some(&ayu.access_token), &change("  "))
        .await;
    assert_eq!(empty.unwrap_err(), "name_required");
}

#[tokio::test]
async fn emails_are_in_the_language_asked_for() {
    let app = app().await;
    let request = SendCodeRequest {
        email: "ayu@example.com".into(),
        language: "id".into(),
    };
    let _: CodeSent = app.call("accounts/SendCode", None, &request).await.unwrap();
    let email = app.mailbox.last_for("ayu@example.com");
    assert!(
        email.subject.contains("Kode") && email.text.contains("10 menit"),
        "{email:?}"
    );
}

#[tokio::test]
async fn without_redis_passwords_work_and_codes_ask_to_try_again() {
    let app = app_with(Setup {
        redis_down: true,
        ..Setup::default()
    })
    .await;
    app.add_user("ayu@example.com", PASSWORD).await;
    let session = with_password(&app, "ayu@example.com", PASSWORD).await.unwrap();
    let _: User = app
        .call("accounts/Me", Some(&session.access_token), &MeRequest {})
        .await
        .unwrap();
    assert_eq!(request_code(&app, "ayu@example.com").await.unwrap_err(), "try_again");
}

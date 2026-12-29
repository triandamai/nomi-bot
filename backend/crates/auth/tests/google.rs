use foundation_proto::accounts::*;
use foundation_proto::workspaces::{ListRequest, WorkspaceList};
use foundation_test_support::google::{GOOGLES, challenge, google_code};
use foundation_test_support::{Person, Setup, TestApp, app, app_with, new_device};
use serde_json::json;

const DEVICES: &str = "the device's verifier";

async fn confirm(app: &TestApp, google_code: String) -> Result<String, String> {
    let request = ConfirmGoogleRequest {
        google_code,
        google_verifier: GOOGLES.into(),
        challenge: challenge(DEVICES),
    };
    let confirmed: Result<GoogleConfirmed, String> = app.call("accounts/ConfirmGoogle", None, &request).await;
    confirmed.map(|confirmed| confirmed.code)
}

async fn finish(app: &TestApp, code: &str, verifier: &str) -> Result<Session, String> {
    let request = SignInWithGoogleRequest {
        code: code.into(),
        verifier: verifier.into(),
        device: new_device(),
    };
    app.call("accounts/SignInWithGoogle", None, &request).await
}

async fn sign_in(app: &TestApp, id: &str, email: &str) -> Session {
    let code = confirm(app, google_code(id, email, json!({}))).await.unwrap();
    finish(app, &code, DEVICES).await.unwrap()
}

fn user(session: &Session) -> User {
    session.user.clone().unwrap()
}

#[tokio::test]
async fn someone_new_gets_an_account_and_comes_back_to_it() {
    let app = app().await;
    let first = sign_in(&app, "g-1", "Ayu@gmail.com").await;
    assert_eq!(user(&first).email, "ayu@gmail.com");
    assert_eq!(user(&first).name, "Ayu Lestari");
    assert!(!user(&first).has_password);
    let list: WorkspaceList = app
        .call("workspaces/List", Some(&first.access_token), &ListRequest {})
        .await
        .unwrap();
    assert_eq!(list.items.len(), 1);

    // Google's id counts, not the address, which can change.
    let again = sign_in(&app, "g-1", "ayu.lestari@gmail.com").await;
    assert_eq!(user(&again).id, user(&first).id);
    assert_ne!(again.device_id, first.device_id);
}

#[tokio::test]
async fn an_account_with_the_same_address_is_theirs() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@gmail.com").await;
    let session = sign_in(&app, "g-1", "ayu@gmail.com").await;
    assert_eq!(user(&session).id, ayu.user_id);
    assert!(user(&session).has_password);
}

#[tokio::test]
async fn an_address_google_can_not_vouch_for_opens_nothing() {
    let app = app().await;
    Person::sign_up(&app, "ayu@toko.example").await;
    let unsure = google_code("g-1", "ayu@toko.example", json!({}));
    assert_eq!(confirm(&app, unsure).await.unwrap_err(), "google_unsure");
    let unverified = google_code("g-1", "budi@gmail.com", json!({"email_verified": false}));
    assert_eq!(confirm(&app, unverified).await.unwrap_err(), "google_unsure");
    let hosted = google_code("g-1", "ayu@toko.example", json!({"hd": "toko.example"}));
    confirm(&app, hosted).await.unwrap();
}

#[tokio::test]
async fn the_code_works_once_and_only_for_the_device_that_asked() {
    let app = app().await;
    let code = confirm(&app, google_code("g-1", "ayu@gmail.com", json!({})))
        .await
        .unwrap();
    let (first, second) = tokio::join!(finish(&app, &code, DEVICES), finish(&app, &code, DEVICES));
    assert_eq!([&first, &second].iter().filter(|answer| answer.is_ok()).count(), 1);
    assert_eq!(first.and(second).unwrap_err(), "google_failed");

    let code = confirm(&app, google_code("g-1", "ayu@gmail.com", json!({})))
        .await
        .unwrap();
    assert_eq!(finish(&app, &code, "a guess").await.unwrap_err(), "google_failed");
    assert_eq!(finish(&app, &code, DEVICES).await.unwrap_err(), "google_failed");
}

#[tokio::test]
async fn codes_google_does_not_know_are_refused() {
    let app = app().await;
    assert_eq!(confirm(&app, "made up".into()).await.unwrap_err(), "google_failed");
    // Taken from someone else's visit, whose verifier is in their cookie.
    let stolen = google_code("g-1", "ayu@gmail.com", json!({"challenge": challenge("theirs")}));
    assert_eq!(confirm(&app, stolen).await.unwrap_err(), "google_failed");
}

#[tokio::test]
async fn two_presses_at_once_make_one_account() {
    let app = app().await;
    let code = || google_code("g-1", "ayu@gmail.com", json!({}));
    let (first, second) = tokio::join!(confirm(&app, code()), confirm(&app, code()));
    let first = finish(&app, &first.unwrap(), DEVICES).await.unwrap();
    let second = finish(&app, &second.unwrap(), DEVICES).await.unwrap();
    assert_eq!(user(&first).id, user(&second).id);
}

#[tokio::test]
async fn the_way_to_google_carries_what_is_needed_and_no_secret() {
    let app = app().await;
    let request = StartGoogleRequest {
        state: "a state".into(),
        code_challenge: challenge(GOOGLES),
    };
    let page: GooglePage = app.call("accounts/StartGoogle", None, &request).await.unwrap();
    assert!(page.url.starts_with("http://127.0.0.1:8096/auth?"));
    for part in [
        "state=a+state",
        "code_challenge_method=S256",
        "redirect_uri=https%3A%2F%2Fexample.com%2Fgoogle%2Fcallback",
    ] {
        assert!(page.url.contains(part), "{part} is not in {}", page.url);
    }
    assert!(!page.url.contains("secret"));
}

#[tokio::test]
async fn without_keys_it_is_off() {
    let options = async |google| {
        let app = app_with(Setup {
            google,
            ..Setup::default()
        })
        .await;
        let options: SignInOptions = app.call("accounts/Options", None, &OptionsRequest {}).await.unwrap();
        (
            confirm(&app, google_code("g-1", "ayu@gmail.com", json!({}))).await,
            options.google_page,
        )
    };
    let (refused, page) = options(false).await;
    assert_eq!((refused.unwrap_err().as_str(), page.as_str()), ("not_found", ""));
    let (confirmed, page) = options(true).await;
    assert!(confirmed.is_ok());
    assert_eq!(page, "https://example.com/google");
}

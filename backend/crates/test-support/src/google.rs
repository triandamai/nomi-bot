//! Signing in with Google, without a browser.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use foundation_proto::accounts::{ConfirmGoogleRequest, GoogleConfirmed};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::TestApp;

/// What the website keeps while someone is at Google.
pub const GOOGLES: &str = "the website's verifier";
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

/// What Google sends someone back with. The stand-in reads who it is from the code.
pub fn google_code(id: &str, email: &str, more: Value) -> String {
    let mut who = json!({
        "sub": id, "email": email, "name": "Ayu Lestari", "email_verified": true, "challenge": challenge(GOOGLES),
    });
    let more = more.as_object().unwrap().clone();
    who.as_object_mut().unwrap().extend(more);
    URL_SAFE_NO_PAD.encode(who.to_string())
}

/// The code a device gets back from the website, for the device that keeps `verifier`.
pub async fn confirmed(app: &TestApp, email: &str, verifier: &str) -> String {
    let request = ConfirmGoogleRequest {
        google_code: google_code(email, email, json!({})),
        google_verifier: GOOGLES.into(),
        challenge: challenge(verifier),
    };
    let confirmed: Result<GoogleConfirmed, String> = app.call("accounts/ConfirmGoogle", None, &request).await;
    confirmed.unwrap().code
}

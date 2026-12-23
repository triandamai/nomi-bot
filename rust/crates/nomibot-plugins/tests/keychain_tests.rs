#![cfg(target_os = "macos")]

use nomibot_plugins::{KeychainSecretStore, SecretStore};

#[test]
#[ignore = "adds and removes a temporary item in the login Keychain"]
fn keys_survive_a_restart_and_stay_with_their_data_folder() {
    let data = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let open = |dir: &std::path::Path| KeychainSecretStore::for_data_dir(dir);

    assert_eq!(open(data.path()).read("TEST_KEY"), None);
    let store = open(data.path());
    store.write("TEST_KEY", "first").unwrap();
    store.write("TEST_KEY", "second").unwrap();
    assert_eq!(store.read("TEST_KEY").as_deref(), Some("second"));

    let reopened = open(data.path());
    let after_restart = reopened.read("TEST_KEY");
    let elsewhere = open(other.path()).read("TEST_KEY");
    reopened.delete("TEST_KEY").unwrap();

    assert_eq!(after_restart.as_deref(), Some("second"));
    assert_eq!(elsewhere, None);
    assert_eq!(reopened.read("TEST_KEY"), None);
    assert_eq!(open(data.path()).read("TEST_KEY"), None);
    reopened.delete("TEST_KEY").unwrap();
}

use super::*;

#[test]
fn a_name_is_all_it_takes() {
    let mut state = ProfileState::new(None, Locale::En);
    assert!(!state.is_ready());
    assert!(!state.save("   ", 5));
    assert!(state.error_message.is_some());
    assert!(!state.save(&"x".repeat(MAX_NAME_CHARS + 1), 5));
    assert!(!state.save("line\nbreak", 5));

    assert!(state.save("  Sari Ayu ", 5));
    assert!(state.is_ready() && state.error_message.is_none());
    let profile = state.profile.unwrap();
    assert_eq!(profile.display_name, "Sari Ayu");
    assert_eq!(profile.initials(), "SA");
}

#[test]
fn changing_the_name_can_be_cancelled() {
    let mut state = ProfileState::new(None, Locale::En);
    state.cancel_editing();
    assert!(!state.is_ready(), "there is nothing to go back to");
    assert!(state.save("Sari", 5));

    state.start_editing();
    assert!(!state.is_ready());
    assert!(!state.save("", 6));
    state.cancel_editing();
    assert!(state.is_ready() && state.error_message.is_none());
    assert_eq!(state.profile.as_ref().unwrap().display_name, "Sari");
}

#[test]
fn an_older_sign_in_keeps_the_name_and_forgets_the_email() {
    let old = r#"{"email":"budi@example.com","display_name":"Budi Santoso","initials":"BS","provider":"Google","authenticated_at_ms":9}"#;
    let profile = LocalProfile::from_saved(old).unwrap();
    assert_eq!(profile.display_name, "Budi Santoso");
    assert!(!serde_json::to_string(&profile)
        .unwrap()
        .contains("example.com"));
    assert!(LocalProfile::from_saved("not json").is_none());
    assert!(LocalProfile::from_saved(r#"{"display_name":" "}"#).is_none());
}

#[test]
fn initials_handle_short_and_non_latin_names() {
    for (name, initials) in [
        ("Budi", "BU"),
        ("a", "A"),
        ("Sari Ayu Dewi", "SA"),
        ("明 李", "明李"),
    ] {
        assert_eq!(initials_for(name), initials);
    }
}

#[test]
fn the_welcome_speaks_both_languages_and_promises_no_account() {
    let mut state = ProfileState::new(None, Locale::parse("en"));
    assert_eq!(state.copy().lang_toggle, "ID");
    state.toggle_locale();
    assert_eq!(state.locale.as_str(), "id");
    assert_eq!(state.copy().lang_toggle, "EN");
    assert_eq!(Locale::parse("id-ID"), Locale::Id);
    for copy in [Copy::for_locale(Locale::En), Copy::for_locale(Locale::Id)] {
        for text in [copy.title, copy.subtitle, copy.cta, copy.privacy_body] {
            for word in ["Google", "code", "kode", "account", "akun"] {
                assert!(
                    !text.to_lowercase().contains(&word.to_lowercase()),
                    "{text}"
                );
            }
        }
    }
}

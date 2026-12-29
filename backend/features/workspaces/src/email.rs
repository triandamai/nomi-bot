use foundation_mail::Email;

/// `workspace` is typed by a person, so it is kept to one line.
pub fn invitation(to: &str, workspace: &str, language: &str) -> Email {
    let workspace = workspace.split_whitespace().collect::<Vec<_>>().join(" ");
    let (subject, text) = match language {
        "id" => (
            format!("Undangan ke {workspace}"),
            format!(
                "Anda diundang untuk bergabung dengan {workspace}.\n\nBuka aplikasi, lalu masuk atau daftar dengan \
                 {to}. Undangan ada di sana selama 7 hari.\n\nJika Anda tidak mengenal pengirimnya, abaikan email ini."
            ),
        ),
        _ => (
            format!("You're invited to {workspace}"),
            format!(
                "You've been invited to join {workspace}.\n\nOpen the app and sign in, or sign up, with {to}. The \
                 invitation is there for 7 days.\n\nIf you don't know who sent it, you can ignore this email."
            ),
        ),
    };
    Email {
        to: to.to_owned(),
        subject,
        text,
    }
}

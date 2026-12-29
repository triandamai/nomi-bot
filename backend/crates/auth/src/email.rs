//! What the emails say, in English and Indonesian.

use foundation_mail::Email;

pub fn sign_in_code(to: &str, code: &str, language: &str) -> Email {
    let (subject, text) = match language {
        "id" => (
            format!("Kode Anda {code}"),
            format!(
                "Kode Anda: {code}\n\nMasukkan kode ini di aplikasi. Kode berlaku 10 menit dan hanya bisa dipakai \
                 sekali.\n\nJangan berikan kode ini kepada siapa pun. Jika Anda tidak memintanya, abaikan email ini."
            ),
        ),
        _ => (
            format!("Your code is {code}"),
            format!(
                "Your code: {code}\n\nEnter it in the app. It works once, for the next 10 minutes.\n\nDon't share \
                 this code with anyone. If you didn't ask for it, you can ignore this email."
            ),
        ),
    };
    Email {
        to: to.to_owned(),
        subject,
        text,
    }
}

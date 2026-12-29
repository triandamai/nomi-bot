//! The person using this copy of NomiBot: a name kept on this computer. There is no account
//! and nothing to sign in to.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// These keys hold the sign-in session and language saved by earlier versions.
pub const PROFILE_META_KEY: &str = "auth.session_v1";
pub const LOCALE_META_KEY: &str = "auth.locale";
pub const MAX_NAME_CHARS: usize = 60;

pub fn current_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    En,
    Id,
}

impl Locale {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Id => "id",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "id" | "id-id" => Self::Id,
            _ => Self::En,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegalModalKind {
    Terms,
    Privacy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalProfile {
    pub display_name: String,
    #[serde(default, alias = "authenticated_at_ms")]
    pub created_at_ms: u64,
}

impl LocalProfile {
    /// Reads a saved profile. A sign-in saved by an earlier version keeps only its name.
    pub fn from_saved(raw: &str) -> Option<Self> {
        let saved: Self = serde_json::from_str(raw).ok()?;
        Some(Self {
            display_name: clean_name(&saved.display_name)?,
            ..saved
        })
    }

    pub fn initials(&self) -> String {
        initials_for(&self.display_name)
    }
}

fn clean_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let fits = !name.is_empty() && name.chars().count() <= MAX_NAME_CHARS;
    (fits && !name.chars().any(char::is_control)).then(|| name.to_owned())
}

pub fn initials_for(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let letters: String = match words.as_slice() {
        [only] => only.chars().take(2).collect(),
        many => many
            .iter()
            .take(2)
            .filter_map(|w| w.chars().next())
            .collect(),
    };
    letters.to_uppercase()
}

#[derive(Debug, Clone, Copy)]
pub struct Copy {
    pub lang_toggle: &'static str,
    pub title: &'static str,
    pub edit_title: &'static str,
    pub subtitle: &'static str,
    pub name_label: &'static str,
    pub name_placeholder: &'static str,
    pub cta: &'static str,
    pub save: &'static str,
    pub cancel: &'static str,
    pub error_name: &'static str,
    pub terms_label: &'static str,
    pub privacy_label: &'static str,
    pub terms_title: &'static str,
    pub terms_body: &'static str,
    pub privacy_title: &'static str,
    pub privacy_body: &'static str,
    pub close_label: &'static str,
}

impl Copy {
    pub fn for_locale(locale: Locale) -> Self {
        match locale {
            Locale::En => Self {
                lang_toggle: "ID",
                title: "Welcome to Nomi",
                edit_title: "Change your name",
                subtitle: "What should your crew call you? Your name stays on this computer.",
                name_label: "Your name",
                name_placeholder: "e.g. Sari",
                cta: "Continue",
                save: "Save",
                cancel: "Cancel",
                error_name: "Enter a name of up to 60 characters.",
                terms_label: "Terms",
                privacy_label: "Privacy Policy",
                terms_title: "Terms of Service",
                terms_body: "NomiBot runs local-first on your computer. Your agents, workflows, and workspace files remain under your control and follow the permissions you assign to each crew member. Only enable remote gateway pairing or external model providers that you trust.",
                privacy_title: "Privacy Policy",
                privacy_body: "Your name, conversations, memory, and custom tools are saved in the ~/.nomibot folder on this computer. When your crew uses a model provider you connected, your messages are sent to that provider.",
                close_label: "Close",
            },
            Locale::Id => Self {
                lang_toggle: "EN",
                title: "Selamat datang di Nomi",
                edit_title: "Ganti nama Anda",
                subtitle: "Crew sebaiknya memanggil Anda siapa? Nama Anda tetap di komputer ini.",
                name_label: "Nama Anda",
                name_placeholder: "cth. Sari",
                cta: "Lanjutkan",
                save: "Simpan",
                cancel: "Batal",
                error_name: "Masukkan nama, paling banyak 60 karakter.",
                terms_label: "Ketentuan",
                privacy_label: "Kebijakan Privasi",
                terms_title: "Ketentuan Layanan",
                terms_body: "NomiBot berjalan secara lokal di komputer Anda. Agen, alur kerja, dan file workspace tetap berada di bawah kendali Anda sesuai izin yang diberikan. Aktifkan pairing jarak jauh atau penyedia model eksternal yang Anda percaya.",
                privacy_title: "Kebijakan Privasi",
                privacy_body: "Nama, percakapan, memori, dan alat kustom Anda disimpan di folder ~/.nomibot di komputer ini. Saat crew memakai penyedia model yang Anda hubungkan, pesan Anda dikirim ke penyedia tersebut.",
                close_label: "Tutup",
            },
        }
    }
}

pub struct ProfileState {
    pub profile: Option<LocalProfile>,
    /// The welcome screen is open again to change the name.
    pub editing: bool,
    pub locale: Locale,
    pub error_message: Option<&'static str>,
    pub legal_modal: Option<LegalModalKind>,
}

impl ProfileState {
    pub fn new(profile: Option<LocalProfile>, locale: Locale) -> Self {
        Self {
            profile,
            editing: false,
            locale,
            error_message: None,
            legal_modal: None,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.profile.is_some() && !self.editing
    }

    pub fn copy(&self) -> Copy {
        Copy::for_locale(self.locale)
    }

    pub fn save(&mut self, raw_name: &str, now_ms: u64) -> bool {
        let Some(display_name) = clean_name(raw_name) else {
            self.error_message = Some(self.copy().error_name);
            return false;
        };
        let created_at_ms = self.profile.as_ref().map_or(now_ms, |p| p.created_at_ms);
        self.profile = Some(LocalProfile {
            display_name,
            created_at_ms,
        });
        self.editing = false;
        self.error_message = None;
        true
    }

    pub fn start_editing(&mut self) {
        self.editing = true;
        self.error_message = None;
    }

    pub fn cancel_editing(&mut self) {
        self.editing = false;
        self.error_message = None;
    }

    pub fn toggle_locale(&mut self) {
        self.locale = match self.locale {
            Locale::En => Locale::Id,
            Locale::Id => Locale::En,
        };
        if self.error_message.is_some() {
            self.error_message = Some(self.copy().error_name);
        }
    }
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;

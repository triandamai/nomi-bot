//! What people and their devices call files, made safe.

const LONGEST_NAME: usize = 200;
const UNKNOWN: &str = "application/octet-stream";

/// Pictures every browser shows, and that can't run as a page.
const SHOWN: [&str; 4] = ["image/gif", "image/jpeg", "image/png", "image/webp"];

/// Never refuses: a name isn't worth losing a file for.
pub fn clean_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .filter(|letter| !letter.is_control())
        .map(|letter| if matches!(letter, '/' | '\\') { '_' } else { letter })
        .collect();
    let name = safe.trim();
    if name.is_empty() {
        return "file".into();
    }
    // Keeps the end, which says what kind of file it is.
    let extra = name.chars().count().saturating_sub(LONGEST_NAME);
    match name.rsplit_once('.') {
        Some((stem, end)) if extra > 0 && stem.chars().count() > extra => {
            let kept = stem.chars().count() - extra;
            format!("{}.{end}", stem.chars().take(kept).collect::<String>())
        }
        _ => name.chars().take(LONGEST_NAME).collect(),
    }
}

pub fn clean_type(kind: &str) -> String {
    let kind = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let word = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|letter| letter.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&letter))
    };
    match kind.split_once('/') {
        Some((group, name)) if kind.len() <= 100 && word(group) && word(name) => kind,
        _ => UNKNOWN.into(),
    }
}

/// How a browser should treat a file: its type and `Content-Disposition`. Only pictures open in
/// place, so nothing can run as a page.
pub fn how_to_open<'a>(name: &str, kind: &'a str) -> (&'a str, String) {
    let shown = SHOWN.contains(&kind);
    let how = if shown { "inline" } else { "attachment" };
    let encoded: String = name
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect();
    let kind = if shown { kind } else { UNKNOWN };
    (kind, format!("{how}; filename*=UTF-8''{encoded}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_safe_and_keep_their_end() {
        assert_eq!(clean_name("  Liburan 🏝 (1).jpg "), "Liburan 🏝 (1).jpg");
        assert_eq!(clean_name("../../etc/pass\0wd\n"), ".._.._etc_passwd");
        assert_eq!(clean_name(" \t"), "file");
        let long = clean_name(&format!("{}.pdf", "é".repeat(300)));
        assert_eq!(long.chars().count(), 200);
        assert!(long.ends_with("é.pdf"));
        assert_eq!(clean_name(&format!("a.{}", "b".repeat(300))).chars().count(), 200);
    }

    #[test]
    fn types_that_make_no_sense_are_unknown() {
        assert_eq!(clean_type("Text/Plain; charset=utf-8"), "text/plain");
        for wrong in ["", "image", "image/", "a b/c", "image/png\r\nX: 1"] {
            assert_eq!(clean_type(wrong), "application/octet-stream", "{wrong}");
        }
    }

    #[test]
    fn only_pictures_open_in_place() {
        let (kind, how) = how_to_open("a \"b\".png", "image/png");
        assert_eq!(
            (kind, how.as_str()),
            ("image/png", "inline; filename*=UTF-8''a%20%22b%22.png")
        );
        for page in ["text/html", "image/svg+xml", "application/pdf"] {
            let (kind, how) = how_to_open("a.html", page);
            assert_eq!(kind, "application/octet-stream");
            assert!(how.starts_with("attachment;"));
        }
    }
}

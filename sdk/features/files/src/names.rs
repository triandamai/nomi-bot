//! Names of files, made safe for a disk.

/// In bytes, since that is what most disks count.
const LONGEST: usize = 150;

/// The name a file gets on this device, so that another app sees something sensible.
pub fn on_disk(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|letter| match letter {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            letter if letter.is_control() => '_',
            letter => letter,
        })
        .collect();
    // Windows doesn't take a dot or space at the end, and a dot in front hides a file.
    let safe = safe.trim_matches(['.', ' ']);
    let (stem, end) = match safe.rsplit_once('.') {
        Some((stem, end)) if end.len() <= 20 => (stem, format!(".{end}")),
        _ => (safe, String::new()),
    };
    let mut kept = LONGEST.min(stem.len());
    while !stem.is_char_boundary(kept) {
        kept -= 1;
    }
    let stem = if stem.is_empty() { "file" } else { &stem[..kept] };
    // These mean something else on Windows, whatever follows the dot.
    let reserved = ["con", "prn", "aux", "nul"].contains(&stem.to_lowercase().as_str())
        || (stem.len() == 4 && ["com", "lpt"].iter().any(|word| stem.to_lowercase().starts_with(word)));
    format!("{}{stem}{end}", if reserved { "_" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::on_disk;

    #[test]
    fn every_name_can_be_stored() {
        for (name, expected) in [
            ("Liburan 🏝 (1).jpg", "Liburan 🏝 (1).jpg"),
            ("../../a:b?.txt", "_.._a_b_.txt"),
            ("", "file"),
            ("...", "file"),
            (".env", "env"),
            ("NUL.txt", "_NUL.txt"),
            ("COM1", "_COM1"),
            ("a.b.c ", "a.b.c"),
        ] {
            assert_eq!(on_disk(name), expected);
        }
        let long = on_disk(&format!("{}.pdf", "é".repeat(300)));
        assert!(long.len() <= 160 && long.ends_with("é.pdf"), "{long}");
    }
}

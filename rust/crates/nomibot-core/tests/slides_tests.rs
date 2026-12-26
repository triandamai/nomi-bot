//! A stored presentation can be read back as slides, so clients never have to run its HTML.

use nomibot_core::{slides_from_html, slides_to_html, SlidePart};

#[test]
fn a_presentation_reads_back_as_the_slides_it_was_made_from() {
    let html = slides_to_html(
        "Latte",
        "# Kopi & **susu** <3\nFirst line\nsecond line\n---\n## Why\n- Cheap\n- `fast`\n\n1. One\n2. Two\n> Yum\n```\nlet a = \"</p>\";\n```",
    );
    let slides = slides_from_html(&html).unwrap();
    assert_eq!(
        slides,
        [
            vec![
                SlidePart::Heading(1, "Kopi & susu <3".into()),
                SlidePart::Text("First line\nsecond line".into()),
            ],
            vec![
                SlidePart::Heading(2, "Why".into()),
                SlidePart::Item("•".into(), "Cheap".into()),
                SlidePart::Item("•".into(), "fast".into()),
                SlidePart::Item("1.".into(), "One".into()),
                SlidePart::Item("2.".into(), "Two".into()),
                SlidePart::Quote("Yum".into()),
                SlidePart::Code("let a = \"</p>\";".into()),
            ],
        ]
    );
}

#[test]
fn other_pages_are_not_mistaken_for_slides() {
    assert_eq!(slides_from_html("<h1>Hi</h1>"), None);
    assert_eq!(slides_from_html("<section><p>Hi</p></section>"), None);
    assert_eq!(slides_from_html(""), None);
}

#[test]
fn damaged_slides_and_keys_are_safe_to_show() {
    let html = slides_to_html("Deck", "# Key sk-ant-abcdefghijklmnopqrstuv");
    let slides = slides_from_html(&html).unwrap();
    assert_eq!(slides[0], [SlidePart::Heading(1, "Key [REDACTED]".into())]);
    // Cut anywhere, including inside a tag, it still ends.
    for end in (0..html.len()).filter(|end| html.is_char_boundary(*end)) {
        let _ = slides_from_html(&html[..end]);
    }
}

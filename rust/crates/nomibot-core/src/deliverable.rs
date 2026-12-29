//! Pure rules for reviewing and delivering artifacts: project roles, previews, and export formats.

use crate::error::CoreError;
use crate::model::ParticipantKind;
use crate::plugin_manifest::mask_secrets_in_text;
use serde::{Deserialize, Serialize};

pub const MAX_PREVIEW_CHARS: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactAction {
    Read,
    Write,
    RequestReview,
    Export,
    Approve,
}

/// What a project participant may do with artifacts.
///
/// Roles are free text, so any role Nomi does not recognize can contribute but not approve.
/// Agents can never approve, whatever role they hold.
pub fn role_allows(role: &str, kind: ParticipantKind, action: ArtifactAction) -> bool {
    let role = role.trim().to_ascii_lowercase();
    match action {
        ArtifactAction::Read => true,
        ArtifactAction::Write | ArtifactAction::RequestReview | ArtifactAction::Export => {
            role != "viewer"
        }
        ArtifactAction::Approve => {
            kind == ParticipantKind::OrganizationMember
                && matches!(role.as_str(), "owner" | "admin" | "lead" | "reviewer")
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactPreviewKind {
    Text,
    Image,
    Audio,
    Video,
    Pdf,
    /// Nomi cannot render this type; offer a download instead.
    Download,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactPreview {
    pub artifact_id: String,
    pub version: u64,
    pub kind: ArtifactPreviewKind,
    pub media_type: String,
    pub size_bytes: u64,
    /// Source text for text artifacts. Clients must show it as text, never run it.
    pub excerpt: Option<String>,
    pub truncated: bool,
}

pub fn preview_kind(media_type: &str) -> ArtifactPreviewKind {
    let media_type = base_media_type(media_type);
    match media_type.as_str() {
        "application/pdf" => ArtifactPreviewKind::Pdf,
        // SVG can carry scripts, so it is shown as source.
        "image/svg+xml" | "application/json" | "application/xml" => ArtifactPreviewKind::Text,
        other if other.starts_with("text/") => ArtifactPreviewKind::Text,
        other if other.starts_with("image/") => ArtifactPreviewKind::Image,
        other if other.starts_with("audio/") => ArtifactPreviewKind::Audio,
        other if other.starts_with("video/") => ArtifactPreviewKind::Video,
        _ => ArtifactPreviewKind::Download,
    }
}

/// Returns a bounded, secret-masked excerpt and whether anything was left out.
pub fn preview_excerpt(content: &[u8]) -> (String, bool) {
    let text = String::from_utf8_lossy(content);
    let masked = mask_secrets_in_text(&text);
    let mut chars = masked.chars();
    let excerpt: String = chars.by_ref().take(MAX_PREVIEW_CHARS).collect();
    (excerpt, chars.next().is_some())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactExportFormat {
    Original,
    Html,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactExport {
    pub id: String,
    pub artifact_id: String,
    pub version: u64,
    pub format: ArtifactExportFormat,
    pub file_name: String,
    pub media_type: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub exported_by: String,
    pub exported_at_ms: u64,
}

/// Converts stored content to the requested format. Returns the media type and bytes.
pub fn render_export(
    title: &str,
    media_type: &str,
    content: Vec<u8>,
    format: ArtifactExportFormat,
) -> Result<(String, Vec<u8>), CoreError> {
    match format {
        ArtifactExportFormat::Original => Ok((media_type.to_owned(), content)),
        ArtifactExportFormat::Html => {
            let base = base_media_type(media_type);
            if base == "text/html" {
                return Ok((media_type.to_owned(), content));
            }
            if base != "text/markdown" && base != "text/plain" {
                return Err(CoreError::validation(
                    Some("format"),
                    "Only text artifacts can be exported as HTML.",
                ));
            }
            let source = String::from_utf8(content).map_err(|_| {
                CoreError::validation(Some("format"), "This artifact is not valid text.")
            })?;
            let html = html_page(title, DOCUMENT_CSS, &markdown_to_html(&source));
            Ok(("text/html".into(), html.into_bytes()))
        }
    }
}

pub fn export_file_name(title: &str, media_type: &str) -> String {
    let mut slug = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            slug.extend(c.to_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.chars().count() >= 80 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "artifact" } else { slug };
    let extension = match base_media_type(media_type).as_str() {
        "text/markdown" => "md",
        "text/html" => "html",
        "text/plain" => "txt",
        "application/json" => "json",
        "application/pdf" => "pdf",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "video/mp4" => "mp4",
        _ => "bin",
    };
    format!("{slug}.{extension}")
}

fn base_media_type(media_type: &str) -> String {
    media_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn inline_html(text: &str) -> String {
    let mut out = String::new();
    // Splitting on the markers leaves emphasized runs at odd positions.
    for (code_index, run) in split_pairs(text, "`").into_iter().enumerate() {
        if code_index % 2 == 1 {
            out.push_str(&format!("<code>{}</code>", escape_html(run)));
            continue;
        }
        for (bold_index, part) in split_pairs(run, "**").into_iter().enumerate() {
            let part = escape_html(part);
            if bold_index % 2 == 1 {
                out.push_str(&format!("<strong>{part}</strong>"));
            } else {
                out.push_str(&part);
            }
        }
    }
    out
}

/// Splits on a marker only when every marker is paired; otherwise the text stays literal.
fn split_pairs<'a>(text: &'a str, marker: &str) -> Vec<&'a str> {
    let parts: Vec<&str> = text.split(marker).collect();
    if parts.len() % 2 == 1 {
        parts
    } else {
        vec![text]
    }
}

/// Renders the Markdown subset agents use: headings, lists, quotes, fenced code, bold, and
/// inline code. Raw HTML is always escaped, so output cannot carry scripts.
pub fn markdown_to_html(source: &str) -> String {
    fn close_list(out: &mut String, open: &mut Option<&'static str>) {
        if let Some(tag) = open.take() {
            out.push_str(&format!("</{tag}>\n"));
        }
    }
    fn close_paragraph(out: &mut String, lines: &mut Vec<String>) {
        if !lines.is_empty() {
            out.push_str(&format!("<p>{}</p>\n", lines.join("<br>\n")));
            lines.clear();
        }
    }

    let mut out = String::new();
    let mut list: Option<&'static str> = None;
    let mut paragraph: Vec<String> = Vec::new();
    let mut in_code = false;
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code {
                out.push_str("</code></pre>\n");
            } else {
                close_paragraph(&mut out, &mut paragraph);
                close_list(&mut out, &mut list);
                out.push_str("<pre><code>");
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            out.push_str(&escape_html(line));
            out.push('\n');
            continue;
        }
        let level = trimmed.bytes().take_while(|b| *b == b'#').count();
        let heading = (1..=6).contains(&level) && trimmed[level..].starts_with(' ');
        let bullet = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "));
        let numbered = trimmed
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .map(|(_, rest)| rest);

        let item = bullet
            .map(|text| ("ul", text))
            .or_else(|| numbered.map(|text| ("ol", text)));
        if let Some((tag, text)) = item {
            close_paragraph(&mut out, &mut paragraph);
            if list != Some(tag) {
                close_list(&mut out, &mut list);
                out.push_str(&format!("<{tag}>\n"));
                list = Some(tag);
            }
            out.push_str(&format!("<li>{}</li>\n", inline_html(text)));
            continue;
        }
        close_list(&mut out, &mut list);
        if trimmed.is_empty() {
            close_paragraph(&mut out, &mut paragraph);
        } else if heading {
            close_paragraph(&mut out, &mut paragraph);
            let text = inline_html(trimmed[level..].trim());
            out.push_str(&format!("<h{level}>{text}</h{level}>\n"));
        } else if matches!(trimmed, "---" | "***") {
            close_paragraph(&mut out, &mut paragraph);
            out.push_str("<hr>\n");
        } else if let Some(quote) = trimmed.strip_prefix("> ") {
            close_paragraph(&mut out, &mut paragraph);
            out.push_str(&format!("<blockquote>{}</blockquote>\n", inline_html(quote)));
        } else {
            paragraph.push(inline_html(trimmed));
        }
    }
    if in_code {
        out.push_str("</code></pre>\n");
    }
    close_paragraph(&mut out, &mut paragraph);
    close_list(&mut out, &mut list);
    out
}

const DOCUMENT_CSS: &str = "body{font:16px/1.6 system-ui,sans-serif;max-width:44rem;margin:3rem auto;padding:0 1.25rem;color:#1c1c1e;background:#fff}h1,h2,h3{line-height:1.25}pre{overflow:auto;padding:1rem;background:#f4f4f5;border-radius:8px}blockquote{margin:0;padding-left:1rem;border-left:3px solid #d4d4d8}";

const SLIDES_CSS: &str = "*{box-sizing:border-box}body{margin:0;font:28px/1.45 system-ui,sans-serif;color:#1c1c1e;background:#fff}section{min-height:100vh;padding:8vh 8vw;display:flex;flex-direction:column;justify-content:center;page-break-after:always}section+section{border-top:1px solid #e4e4e7}h1,h2{line-height:1.15;margin:0 0 1rem}h1{font-size:2.2em}h2{font-size:1.6em}@page{size:1280px 720px;margin:0}@media print{section{min-height:720px;height:720px;border:0}}";

fn html_page(title: &str, css: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>{}</title>\n<style>{css}</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape_html(title)
    )
}

/// Splits Markdown into slides on `---` lines, or on headings when there are none.
pub fn split_slides(source: &str) -> Vec<String> {
    let has_rules = source.lines().any(|line| line.trim() == "---");
    let mut slides = vec![String::new()];
    let mut in_code = false;
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
        }
        if has_rules && !in_code && trimmed == "---" {
            slides.push(String::new());
            continue;
        }
        let starts_slide = trimmed.starts_with("# ") || trimmed.starts_with("## ");
        if !has_rules && !in_code && starts_slide {
            slides.push(String::new());
        }
        if let Some(slide) = slides.last_mut() {
            slide.push_str(line);
            slide.push('\n');
        }
    }
    slides.retain(|slide| !slide.trim().is_empty());
    slides
}

/// Builds a self-contained, printable slide deck from Markdown.
pub fn slides_to_html(title: &str, source: &str) -> String {
    let body: String = split_slides(source)
        .iter()
        .map(|slide| format!("<section>\n{}</section>\n", markdown_to_html(slide)))
        .collect();
    html_page(title, SLIDES_CSS, &body)
}

/// One block on a slide, as plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlidePart {
    Heading(u8, String),
    Text(String),
    /// The bullet or number, then the words.
    Item(String, String),
    Quote(String),
    Code(String),
}

/// Undoes `inline_html`. The words were escaped, so every tag in here was added by Nomi.
fn plain_text(html: &str) -> String {
    let mut text = html.to_owned();
    for tag in ["<br>", "<strong>", "</strong>", "<code>", "</code>"] {
        text = text.replace(tag, "");
    }
    for (escaped, plain) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        // Last, so an escaped "&lt;" in the words stays as it was written.
        ("&amp;", "&"),
    ] {
        text = text.replace(escaped, plain);
    }
    mask_secrets_in_text(text.trim_end())
}

fn slide_parts(mut html: &str) -> Vec<SlidePart> {
    const BLOCKS: [(&str, &str); 10] = [
        ("<h1>", "</h1>"),
        ("<h2>", "</h2>"),
        ("<h3>", "</h3>"),
        ("<h4>", "</h4>"),
        ("<h5>", "</h5>"),
        ("<h6>", "</h6>"),
        ("<p>", "</p>"),
        ("<li>", "</li>"),
        ("<blockquote>", "</blockquote>"),
        ("<pre><code>", "</code></pre>"),
    ];
    let mut parts = Vec::new();
    let mut number: Option<usize> = None;
    while let Some(start) = html.find('<') {
        html = &html[start..];
        let block = BLOCKS.iter().enumerate().find_map(|(index, (open, close))| {
            let inside = html.strip_prefix(open)?;
            let end = inside.find(close)?;
            Some((index, &inside[..end], &inside[end + close.len()..]))
        });
        let Some((index, inside, rest)) = block else {
            if html.starts_with("<ol>") {
                number = Some(0);
            } else if html.starts_with("<ul>") {
                number = None;
            }
            html = &html[1..];
            continue;
        };
        html = rest;
        let text = plain_text(inside);
        parts.push(match index {
            0..=5 => SlidePart::Heading(index as u8 + 1, text),
            6 => SlidePart::Text(text),
            7 => {
                number = number.map(|n| n + 1);
                SlidePart::Item(number.map_or("•".into(), |n| format!("{n}.")), text)
            }
            8 => SlidePart::Quote(text),
            _ => SlidePart::Code(text),
        });
    }
    parts
}

/// Reads back a deck made by `slides_to_html`, so it can be drawn without running any HTML.
/// Returns nothing for other pages.
pub fn slides_from_html(html: &str) -> Option<Vec<Vec<SlidePart>>> {
    let (_, body) = html.split_once(SLIDES_CSS)?;
    let slides: Vec<_> = body
        .split("<section>")
        .skip(1)
        .map(|slide| slide_parts(slide.split("</section>").next().unwrap_or(slide)))
        .filter(|parts| !parts.is_empty())
        .collect();
    (!slides.is_empty()).then_some(slides)
}

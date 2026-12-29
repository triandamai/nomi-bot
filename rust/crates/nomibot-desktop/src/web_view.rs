//! Showing a site, a page, or a video inside the project page. See ADR 0028.

// Built everywhere so its tests run everywhere, but only macOS uses all of it.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebTarget {
    /// A program the person started, at an address on this computer.
    Address(String),
    /// The page in a project folder.
    Page { folder: PathBuf },
    /// One video or sound.
    Media { file: PathBuf, video: bool },
}

pub struct Served {
    pub status: u16,
    pub media_type: &'static str,
    /// For part of a file, which players ask for.
    pub range: Option<String>,
    pub body: Vec<u8>,
}

/// Only macOS has a view that needs no extra packages. Elsewhere the browser opens.
pub const CAN_SHOW: bool = cfg!(target_os = "macos");
/// Files for the view come through this name, so it never gets access to the disk.
pub const SCHEME: &str = "nomi";
/// Larger files are sent in parts. Players ask for the next part themselves.
const MAX_PART: u64 = 4 * 1024 * 1024;
const MAX_WHOLE: u64 = 64 * 1024 * 1024;

impl WebTarget {
    pub fn address(&self) -> String {
        match self {
            Self::Address(address) => address.clone(),
            Self::Page { .. } | Self::Media { .. } => format!("{SCHEME}://localhost/"),
        }
    }
}

/// Where the view may go. Everything else can be opened in the person's own browser.
pub fn allows(target: &WebTarget, url: &str) -> bool {
    if url == "about:blank" || url == "about:srcdoc" || url.starts_with("blob:") {
        return true;
    }
    match target {
        WebTarget::Address(_) => nomibot_engine::is_local_address(url),
        _ => url.starts_with(&target.address()),
    }
}

fn media_type(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match extension.to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// Reads `%20` and the like. Returns nothing for text that is not valid.
fn decode(path: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let mut digit = || (rest.next()? as char).to_digit(16);
        bytes.push((digit()? * 16 + digit()?) as u8);
    }
    String::from_utf8(bytes).ok()
}

/// A file in the project folder. Hidden files, `..`, and links that lead outside are refused.
fn find_file(folder: &Path, path: &str) -> Option<PathBuf> {
    let mut path = decode(path.strip_prefix('/')?)?;
    if path.is_empty() || path.ends_with('/') {
        path.push_str("index.html");
    }
    let shown = path
        .split('/')
        .all(|part| !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', '\0']));
    if !shown {
        return None;
    }
    let file = folder.join(path).canonicalize().ok()?;
    (file.starts_with(folder) && file.is_file()).then_some(file)
}

/// The first and last byte asked for, or nothing when they are not in the file.
fn read_range(range: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = range.strip_prefix("bytes=")?.split_once('-')?;
    let (first, last) = if first.is_empty() {
        let count: u64 = last.parse().ok().filter(|count| *count > 0)?;
        (size.saturating_sub(count), size.checked_sub(1)?)
    } else {
        let last = if last.is_empty() {
            u64::MAX
        } else {
            last.parse().ok()?
        };
        (first.parse().ok()?, last.min(size.checked_sub(1)?))
    };
    (first <= last).then_some((first, last.min(first + MAX_PART - 1)))
}

fn send_file(path: &Path, range: Option<&str>) -> std::io::Result<Served> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    let mut served = Served {
        status: 200,
        media_type: media_type(path),
        range: None,
        body: Vec::new(),
    };
    let Some(range) = range else {
        if size > MAX_WHOLE {
            served.status = 413;
            return Ok(served);
        }
        file.read_to_end(&mut served.body)?;
        return Ok(served);
    };
    let Some((first, last)) = read_range(range, size) else {
        served.status = 416;
        served.range = Some(format!("bytes */{size}"));
        return Ok(served);
    };
    file.seek(SeekFrom::Start(first))?;
    file.take(last - first + 1).read_to_end(&mut served.body)?;
    served.status = 206;
    served.range = Some(format!("bytes {first}-{last}/{size}"));
    Ok(served)
}

fn player(video: bool) -> Served {
    let tag = if video { "video" } else { "audio" };
    let body = format!(
        "<!DOCTYPE html><meta charset=\"utf-8\"><style>body{{margin:0;height:100vh;display:flex;background:#000}}{tag}{{margin:auto;width:100%;max-height:100vh}}</style><{tag} controls autoplay src=\"/media\"></{tag}>"
    );
    Served {
        status: 200,
        media_type: "text/html; charset=utf-8",
        range: None,
        body: body.into_bytes(),
    }
}

pub fn serve(target: &WebTarget, path: &str, range: Option<&str>) -> Served {
    let file = match target {
        WebTarget::Address(_) => None,
        WebTarget::Page { folder } => find_file(folder, path),
        WebTarget::Media { video, .. } if path == "/" => return player(*video),
        WebTarget::Media { file, .. } => (path == "/media").then(|| file.clone()),
    };
    file.and_then(|file| send_file(&file, range).ok())
        .unwrap_or(Served {
            status: 404,
            media_type: "text/plain",
            range: None,
            body: Vec::new(),
        })
}

#[cfg(target_os = "macos")]
pub mod native {
    use super::{allows, serve, WebTarget, SCHEME};
    use gpui::{App, Window};
    use gpui_component::webview::WebView;
    use gpui_component::wry::{http::Response, NewWindowResponse, WebViewBuilder};
    use std::borrow::Cow;

    pub fn open(target: &WebTarget, window: &mut Window, cx: &mut App) -> Option<WebView> {
        let (goes, serves) = (target.clone(), target.clone());
        let built = WebViewBuilder::new()
            .with_url(target.address())
            // Leaves no cookies or history behind.
            .with_incognito(true)
            .with_autoplay(true)
            .with_navigation_handler(move |url| allows(&goes, &url))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_custom_protocol(SCHEME.into(), move |_, request| {
                let range = request.headers().get("range").and_then(|r| r.to_str().ok());
                let served = serve(&serves, request.uri().path(), range);
                let mut response = Response::builder()
                    .status(served.status)
                    .header("Content-Type", served.media_type)
                    .header("Accept-Ranges", "bytes")
                    .header("Cache-Control", "no-store");
                if let Some(range) = served.range {
                    response = response.header("Content-Range", range);
                }
                response.body(Cow::from(served.body)).unwrap_or_default()
            })
            .build_as_child(window);
        match built {
            Ok(view) => Some(WebView::new(view, window, cx)),
            Err(error) => {
                tracing::warn!("web view: {error}");
                None
            }
        }
    }
}

#[cfg(test)]
#[path = "web_view_tests.rs"]
mod tests;

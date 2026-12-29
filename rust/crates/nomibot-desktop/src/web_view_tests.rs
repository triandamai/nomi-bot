use super::*;

fn page(folder: &Path) -> WebTarget {
    WebTarget::Page {
        folder: folder.canonicalize().unwrap(),
    }
}

#[test]
fn a_page_gets_its_own_files_and_nothing_else() {
    let parent = tempfile::tempdir().unwrap();
    let folder = parent.path().join("site");
    std::fs::create_dir_all(folder.join("my art/.git")).unwrap();
    std::fs::write(parent.path().join("secret.txt"), "secret").unwrap();
    std::fs::write(folder.join("index.html"), "<h1>Hi</h1>").unwrap();
    std::fs::write(folder.join("my art/index.html"), "art").unwrap();
    std::fs::write(folder.join("app.js"), "1").unwrap();
    std::fs::write(folder.join(".env"), "KEY").unwrap();
    std::fs::write(folder.join("my art/.git/config"), "x").unwrap();
    let target = page(&folder);
    let get = |path: &str| {
        let served = serve(&target, path, None);
        (served.status, served.media_type, served.body)
    };
    assert_eq!(get("/"), (200, "text/html; charset=utf-8", b"<h1>Hi</h1>".to_vec()));
    assert_eq!(get("/app.js").1, "text/javascript; charset=utf-8");
    assert_eq!(get("/my%20art/").2, b"art");
    for path in [
        "/.env", "/%2eenv", "/my%20art/.git/config", "/missing", "/my%20art",
        "/../secret.txt", "/%2e%2e/secret.txt", "/%2e%2e%2fsecret.txt", "//etc/passwd",
        "/%00", "/%zz", "/%",
    ] {
        assert_eq!(get(path), (404, "text/plain", Vec::new()), "{path}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(parent.path().join("secret.txt"), folder.join("link")).unwrap();
        assert_eq!(get("/link").0, 404);
    }
}

#[test]
fn a_player_can_ask_for_part_of_a_video() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("latte.mp4");
    std::fs::write(&file, "0123456789").unwrap();
    std::fs::write(folder.path().join("other.txt"), "no").unwrap();
    let target = WebTarget::Media { file, video: true };
    let get = |range: &str| {
        let served = serve(&target, "/media", Some(range));
        (served.status, served.range, served.body)
    };
    let part = |range: &str, body: &str| {
        (206, Some(range.to_owned()), body.as_bytes().to_vec())
    };
    assert_eq!(get("bytes=0-1"), part("bytes 0-1/10", "01"));
    assert_eq!(get("bytes=7-"), part("bytes 7-9/10", "789"));
    assert_eq!(get("bytes=-3"), part("bytes 7-9/10", "789"));
    assert_eq!(get("bytes=5-900"), part("bytes 5-9/10", "56789"));
    for wrong in ["bytes=10-", "bytes=5-2", "bytes=-0"] {
        assert_eq!(get(wrong), (416, Some("bytes */10".into()), Vec::new()));
    }
    let whole = serve(&target, "/media", None);
    assert_eq!((whole.status, whole.media_type), (200, "video/mp4"));
    assert_eq!(whole.body, b"0123456789");
    let player = serve(&target, "/", None);
    assert_eq!(player.media_type, "text/html; charset=utf-8");
    assert!(String::from_utf8(player.body).unwrap().contains("<video"));
    assert_eq!(serve(&target, "/other.txt", None).status, 404);
}

#[test]
fn the_view_stays_on_this_computer() {
    let site = WebTarget::Address("http://localhost:5173/".into());
    let page = WebTarget::Page { folder: "/x".into() };
    for url in ["http://localhost:5173/a", "http://127.0.0.1:9/", "about:blank", "blob:http://localhost:5173/1"] {
        assert!(allows(&site, url), "{url}");
    }
    for url in [
        "https://example.com/", "http://localhost.example.com/", "http://localhost@example.com/",
        "file:///etc/passwd", "nomi://localhost/", "javascript:1", "",
    ] {
        assert!(!allows(&site, url), "{url}");
    }
    assert!(allows(&page, "nomi://localhost/a.html"));
    for url in ["nomi://elsewhere/", "http://localhost:80/", "file:///x"] {
        assert!(!allows(&page, url), "{url}");
    }
}

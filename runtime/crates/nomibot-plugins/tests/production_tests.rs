use nomibot_core::CapabilityId;
use nomibot_plugins::{
    AudioApiAdapter, DocumentAdapter, FfmpegVideoAdapter, ImageApiAdapter, MediaApiConfig,
    PresentationAdapter, ProductionAdapter, ProductionInput, ProductionRequest,
};
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(capability: CapabilityId, source: &str) -> ProductionRequest {
    ProductionRequest {
        capability,
        title: "Demo".into(),
        source: source.into(),
        inputs: vec![],
    }
}

fn config(server: &MockServer) -> MediaApiConfig {
    MediaApiConfig {
        base_url: format!("{}/v1", server.uri()),
        api_key: "test-key".into(),
        model: "media-model".into(),
        voice: "alloy".into(),
    }
}

#[tokio::test]
async fn documents_keep_markdown_and_decks_escape_markup() {
    let doc = DocumentAdapter
        .produce(request(CapabilityId::DocumentCreate, "```markdown\n# Hi\n```"))
        .await
        .unwrap();
    assert_eq!(doc.content, b"# Hi", "a wrapping code fence is removed");

    let deck = PresentationAdapter
        .produce(request(
            CapabilityId::PresentationCreate,
            "# One\n---\n## Two <img onerror=x>",
        ))
        .await
        .unwrap();
    let html = String::from_utf8(deck.content).unwrap();
    assert_eq!(html.matches("<section>").count(), 2);
    assert!(!html.contains("<img"));

    assert!(DocumentAdapter
        .produce(request(CapabilityId::DocumentCreate, "  "))
        .await
        .is_err());
}

#[tokio::test]
async fn image_and_audio_requests_use_the_connected_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/images/generations"))
        .and(header("authorization", "Bearer test-key"))
        .and(body_partial_json(serde_json::json!({"model": "media-model", "prompt": "a fox"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"data": [{"b64_json": "iVBORw0KGgo="}]}),
        ))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/speech"))
        .and(body_partial_json(serde_json::json!({"voice": "alloy", "input": "hello"})))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"ID3audio".to_vec()))
        .mount(&server)
        .await;
    let http = nomibot_plugins::secret_store::build_plugin_http_client(10);
    let image = ImageApiAdapter::new(http.clone(), config(&server))
        .produce(request(CapabilityId::ImageGenerate, "a fox"))
        .await
        .unwrap();
    assert_eq!(image.media_type, "image/png");
    assert_eq!(&image.content[..4], b"\x89PNG");
    let audio = AudioApiAdapter::new(http, config(&server))
        .produce(request(CapabilityId::AudioGenerate, "hello"))
        .await
        .unwrap();
    assert_eq!(audio.media_type, "audio/mpeg");
}

#[tokio::test]
async fn media_errors_are_retryable_only_when_waiting_can_help_and_never_leak_keys() {
    for (status, retryable) in [(503, true), (429, true), (401, false)] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).set_body_string("bad test-key"))
            .mount(&server)
            .await;
        let error = ImageApiAdapter::new(nomibot_plugins::secret_store::build_plugin_http_client(10), config(&server))
            .produce(request(CapabilityId::ImageGenerate, "a fox"))
            .await
            .unwrap_err();
        assert_eq!(error.is_retryable(), retryable, "HTTP {status}");
        assert!(!format!("{error:?}").contains("test-key"));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn video_combines_every_frame_with_the_narration() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("fake-ffmpeg");
    let log = dir.path().join("args.txt");
    // Reports a duration when probed, otherwise writes its last argument as the output file.
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> '{}'\nfor last; do :; done\ncase \"$last\" in\n  *.mp4) printf video > \"$last\";;\n  *) echo '  Duration: 00:00:12.00, start: 0' >&2; exit 1;;\nesac\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let input = |media_type: &str| ProductionInput {
        title: "in".into(),
        media_type: media_type.into(),
        content: b"bytes".to_vec(),
    };
    let adapter = FfmpegVideoAdapter::new(Some(program));
    let mut job = request(CapabilityId::VideoGenerate, "assemble");
    assert!(adapter.produce(job.clone()).await.is_err(), "video needs a frame");
    job.inputs = vec![
        input("image/png"),
        input("text/markdown"),
        input("image/png"),
        input("audio/mpeg"),
    ];
    let output = adapter.produce(job).await.unwrap();
    assert_eq!(output.content, b"video");
    let args = std::fs::read_to_string(log).unwrap();
    assert!(args.contains("concat=n=2:v=1:a=0"));
    assert!(args.contains("6.000"), "12s of narration spreads over 2 frames");
    assert!(FfmpegVideoAdapter::new(None).unavailable_reason().is_some());
}

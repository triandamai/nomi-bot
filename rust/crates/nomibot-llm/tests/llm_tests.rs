use std::sync::Arc;

use futures_util::StreamExt;
use nomibot_core::{ProviderConfig, ProviderKind};
use nomibot_llm::{
    build_http_client, build_provider_from_config, collect_stream, AnthropicProvider,
    EmbeddingProvider, FakeLlmProvider, GeminiProvider, LlmContentBlock, LlmError, LlmMessage,
    LlmProvider, LlmRequest, LlmResponse, LlmRole, LlmStreamEvent, LocalHashEmbedding,
    OpenAiCompatibleProvider, StopReason, ToolDefinition,
};
use serde_json::json;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        0.0
    } else {
        dot / (norm_a * norm_b)
    }
}

fn sample_request() -> LlmRequest {
    LlmRequest {
        system: "You are a helpful assistant.".to_string(),
        messages: vec![LlmMessage::user_text("What is the weather in Tokyo?")],
        tools: vec![ToolDefinition {
            name: "get_weather".to_string(),
            description: "Fetch weather for a city".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "city": { "type": "string" }
                },
                "required": ["city"]
            }),
        }],
        max_tokens: 1024,
        reasoning: true,
    }
}

#[tokio::test]
async fn local_hash_embedding_is_deterministic_normalized_and_semantic() {
    let embedder = LocalHashEmbedding::new(256);
    assert_eq!(embedder.dim(), 256);

    let v1 = embedder.embed("rust async streaming client").await.unwrap();
    let v2 = embedder.embed("rust async streaming client").await.unwrap();
    let v_similar = embedder.embed("rust async streaming server").await.unwrap();
    let v_other = embedder
        .embed("chocolate banana pancake recipe")
        .await
        .unwrap();
    let v_empty = embedder.embed("   ").await.unwrap();

    assert_eq!(v1, v2);
    assert_eq!(v1.len(), 256);
    assert_eq!(v_empty, vec![0.0; 256]);

    let norm: f32 = v1.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!((norm - 1.0).abs() < 1e-4, "expected unit norm, got {norm}");

    let sim_close = cosine_similarity(&v1, &v_similar);
    let sim_far = cosine_similarity(&v1, &v_other);
    assert!(
        sim_close > sim_far + 0.25,
        "expected close ({sim_close}) >> far ({sim_far})"
    );
}

#[tokio::test]
async fn local_hash_embedding_handles_short_text() {
    let embedder = LocalHashEmbedding::default();
    let v = embedder.embed("hi").await.unwrap();
    assert_eq!(v.len(), embedder.dim());
    let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!((norm - 1.0).abs() < 1e-4);
}

#[tokio::test]
async fn fake_provider_streams_chunks_and_collect_stream_reassembles() {
    let scripted = LlmResponse {
        content: vec![
            LlmContentBlock::Thinking("Let me check the weather.".to_string()),
            LlmContentBlock::Text("Hello world from the fake provider!".to_string()),
            LlmContentBlock::ToolUse {
                id: "call_1".to_string(),
                name: "get_weather".to_string(),
                input: json!({"city": "Tokyo"}),
            },
        ],
        stop_reason: StopReason::ToolUse,
        input_tokens: 42,
        output_tokens: 18,
    };

    let fake = FakeLlmProvider::new(vec![scripted.clone()]).with_chunk_size(8);
    assert_eq!(fake.model_label(), "fake");
    assert!(fake.context_window() > 0);

    let mut stream = fake.complete_stream(sample_request()).await.unwrap();
    let mut events = Vec::new();
    while let Some(ev) = stream.next().await {
        events.push(ev.unwrap());
    }

    let text_deltas = events
        .iter()
        .filter(|e| matches!(e, LlmStreamEvent::TextDelta(_)))
        .count();
    let thinking_deltas = events
        .iter()
        .filter(|e| matches!(e, LlmStreamEvent::ThinkingDelta(_)))
        .count();
    assert!(text_deltas >= 2, "expected chunked text deltas");
    assert!(thinking_deltas >= 2, "expected chunked thinking deltas");

    // Verify recorded request
    assert_eq!(fake.requests().len(), 1);
    assert_eq!(fake.requests()[0].max_tokens, 1024);

    // Exhausted queue returns non-retryable error
    let err = fake
        .complete_stream(sample_request())
        .await
        .err()
        .expect("expected exhaustion error");
    assert!(!err.retryable);
    assert!(err.status.is_none());

    // Now verify collect_stream round-trip
    let fake2 = FakeLlmProvider::new(vec![scripted.clone()]).with_chunk_size(5);
    let collected = collect_stream(fake2.complete_stream(sample_request()).await.unwrap())
        .await
        .unwrap();
    assert_eq!(collected, scripted);
}

#[tokio::test]
async fn openai_compatible_streams_text_reasoning_tool_calls_and_usage() {
    let server = MockServer::start().await;

    let sse_body = concat!(
        ": keep-alive\n\n",
        "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"Thinking...\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"Checking \"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"Tokyo.\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_abc\",\"type\":\"function\",\"function\":{\"name\":\"get_weather\",\"arguments\":\"{\\\"ci\"}}]}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"ty\\\":\\\"Tokyo\\\"}\"}}]}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":25}}\n\n",
        "data: [DONE]\n\n"
    );

    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer test-openai-key"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(sse_body),
        )
        .expect(1)
        .mount(&server)
        .await;

    let provider = OpenAiCompatibleProvider::new(
        format!("{}/v1", server.uri()),
        "gpt-4o-mini",
        Some("test-openai-key".to_string()),
    )
    .unwrap();

    let stream = provider.complete_stream(sample_request()).await.unwrap();
    let resp = collect_stream(stream).await.unwrap();

    assert_eq!(resp.stop_reason, StopReason::ToolUse);
    assert_eq!(resp.input_tokens, 100);
    assert_eq!(resp.output_tokens, 25);
    assert_eq!(
        resp.content,
        vec![
            LlmContentBlock::Thinking("Thinking...".to_string()),
            LlmContentBlock::Text("Checking Tokyo.".to_string()),
            LlmContentBlock::ToolUse {
                id: "call_abc".to_string(),
                name: "get_weather".to_string(),
                input: json!({"city": "Tokyo"}),
            },
        ]
    );
}

#[tokio::test]
async fn openai_compatible_sends_tool_result_history_and_handles_no_key() {
    let server = MockServer::start().await;

    let sse_body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Sunny, 22C.\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n"
    );

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(sse_body),
        )
        .expect(1)
        .mount(&server)
        .await;

    let provider = OpenAiCompatibleProvider::new(server.uri(), "llama3.2", None).unwrap();
    let req = LlmRequest {
        system: "Be concise.".to_string(),
        messages: vec![
            LlmMessage::user_text("Weather?"),
            LlmMessage {
                role: LlmRole::Assistant,
                content: vec![LlmContentBlock::ToolUse {
                    id: "call_1".to_string(),
                    name: "get_weather".to_string(),
                    input: json!({"city": "Tokyo"}),
                }],
            },
            LlmMessage::tool_result("call_1", "22C sunny", false),
        ],
        tools: vec![],
        max_tokens: 256,
        reasoning: false,
    };

    let resp = collect_stream(provider.complete_stream(req).await.unwrap())
        .await
        .unwrap();
    assert_eq!(resp.stop_reason, StopReason::EndTurn);
    assert_eq!(resp.text(), "Sunny, 22C.");
}

#[tokio::test]
async fn anthropic_streams_thinking_text_tool_use_and_usage() {
    let server = MockServer::start().await;

    let sse_body = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":77,\"output_tokens\":0}}}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Step 1. \"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Step 2.\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Looking it \"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"up.\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_01\",\"name\":\"get_weather\",\"input\":{}}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"city\\\": \"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"\\\"Kyoto\\\"}\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":33}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n"
    );

    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "test-anthropic-key"))
        .and(header("anthropic-version", "2023-06-01"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(sse_body),
        )
        .expect(1)
        .mount(&server)
        .await;

    let provider =
        AnthropicProvider::new(server.uri(), "claude-sonnet-4-5", "test-anthropic-key").unwrap();
    let resp = collect_stream(provider.complete_stream(sample_request()).await.unwrap())
        .await
        .unwrap();

    assert_eq!(resp.stop_reason, StopReason::ToolUse);
    assert_eq!(resp.input_tokens, 77);
    assert_eq!(resp.output_tokens, 33);
    assert_eq!(
        resp.content,
        vec![
            LlmContentBlock::Thinking("Step 1. Step 2.".to_string()),
            LlmContentBlock::Text("Looking it up.".to_string()),
            LlmContentBlock::ToolUse {
                id: "toolu_01".to_string(),
                name: "get_weather".to_string(),
                input: json!({"city": "Kyoto"}),
            },
        ]
    );
}

#[tokio::test]
async fn gemini_streams_text_function_call_and_usage() {
    let server = MockServer::start().await;

    let sse_body = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Checking \"},{\"thought\":true,\"text\":\"reasoning\"}]}}]}\r\n\r\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Osaka.\"},{\"functionCall\":{\"name\":\"get_weather\",\"args\":{\"city\":\"Osaka\"}}}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":55,\"candidatesTokenCount\":14}}\r\n\r\n"
    );

    Mock::given(method("POST"))
        .and(path(
            "/v1beta/models/gemini-2.5-flash:streamGenerateContent",
        ))
        .and(query_param("alt", "sse"))
        .and(header("x-goog-api-key", "test-gemini-key"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(sse_body),
        )
        .expect(1)
        .mount(&server)
        .await;

    let provider =
        GeminiProvider::new(server.uri(), "gemini-2.5-flash", "test-gemini-key").unwrap();
    let resp = collect_stream(provider.complete_stream(sample_request()).await.unwrap())
        .await
        .unwrap();

    assert_eq!(resp.stop_reason, StopReason::ToolUse);
    assert_eq!(resp.input_tokens, 55);
    assert_eq!(resp.output_tokens, 14);
    assert!(resp
        .content
        .contains(&LlmContentBlock::Thinking("reasoning".to_string())));
    assert!(resp
        .content
        .contains(&LlmContentBlock::Text("Checking ".to_string())));
    assert!(resp
        .content
        .contains(&LlmContentBlock::Text("Osaka.".to_string())));
    let tool_calls = resp.tool_uses();
    assert_eq!(tool_calls.len(), 1);
    assert_eq!(tool_calls[0].1, "get_weather");
    assert_eq!(tool_calls[0].2, &json!({"city": "Osaka"}));
}

#[tokio::test]
async fn provider_factory_routes_ollama_and_lm_studio_to_local_compatible_endpoint() {
    for (id, label, kind) in [
        ("ollama", "Ollama", ProviderKind::Ollama),
        ("lm-studio", "LM Studio", ProviderKind::OpenAiCompatible),
    ] {
        let server = MockServer::start().await;
        let sse_body =
            "data: {\"choices\":[{\"delta\":{\"content\":\"local ok\"},\"finish_reason\":\"stop\"}]}\n\n\
             data: [DONE]\n\n";
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string(sse_body),
            )
            .expect(1)
            .mount(&server)
            .await;

        let config = ProviderConfig {
            id: id.to_owned(),
            label: label.to_owned(),
            kind,
            base_url: format!("{}/v1", server.uri()),
            default_model: "local-model".to_owned(),
            api_key_secret: None,
            api_key_inline: None,
            enabled: true,
        };
        let provider = build_provider_from_config(&config, None).unwrap();
        let response = collect_stream(provider.complete_stream(sample_request()).await.unwrap())
            .await
            .unwrap();
        assert_eq!(
            response.content,
            vec![LlmContentBlock::Text("local ok".to_owned())],
            "{label} should use its configured local endpoint without an API key"
        );
    }
}

#[tokio::test]
async fn retryable_and_non_retryable_http_errors_are_classified() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/429/chat/completions"))
        .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/500/chat/completions"))
        .respond_with(ResponseTemplate::new(500).set_body_string("internal error"))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/401/v1/messages"))
        .respond_with(ResponseTemplate::new(401).set_body_string("invalid key"))
        .mount(&server)
        .await;

    let p429 = OpenAiCompatibleProvider::new(format!("{}/429", server.uri()), "m", None).unwrap();
    let err429: LlmError = p429.complete_stream(sample_request()).await.err().unwrap();
    assert_eq!(err429.status, Some(429));
    assert!(err429.retryable);

    let p500 = OpenAiCompatibleProvider::new(format!("{}/500", server.uri()), "m", None).unwrap();
    let err500: LlmError = p500.complete_stream(sample_request()).await.err().unwrap();
    assert_eq!(err500.status, Some(500));
    assert!(err500.retryable);

    let p401 = AnthropicProvider::new(format!("{}/401", server.uri()), "m", "bad").unwrap();
    let err401: LlmError = p401.complete_stream(sample_request()).await.err().unwrap();
    assert_eq!(err401.status, Some(401));
    assert!(!err401.retryable);
}

#[test]
fn build_http_client_and_factory_work() {
    let _client = build_http_client().expect("rustls ring client should build");

    let cfg_openai = ProviderConfig {
        id: "p1".to_string(),
        label: "Local Ollama".to_string(),
        kind: ProviderKind::Ollama,
        base_url: "http://127.0.0.1:11434/v1".to_string(),
        default_model: "llama3.2".to_string(),
        api_key_secret: None,
        api_key_inline: None,
        enabled: true,
    };
    let p: Arc<dyn LlmProvider> = build_provider_from_config(&cfg_openai, None).unwrap();
    assert_eq!(p.model_label(), "Local Ollama");

    let cfg_anthropic_missing = ProviderConfig {
        id: "p2".to_string(),
        label: "Anthropic".to_string(),
        kind: ProviderKind::Anthropic,
        base_url: String::new(),
        default_model: "claude-sonnet-4-5".to_string(),
        api_key_secret: None,
        api_key_inline: None,
        enabled: true,
    };
    assert!(build_provider_from_config(&cfg_anthropic_missing, None).is_err());

    let cfg_anthropic_ok = ProviderConfig {
        api_key_inline: Some("sk-ant-inline".to_string()),
        ..cfg_anthropic_missing
    };
    let pa = build_provider_from_config(&cfg_anthropic_ok, None).unwrap();
    assert_eq!(pa.model_label(), "Anthropic");

    let cfg_gemini = ProviderConfig {
        id: "p3".to_string(),
        label: "Gemini".to_string(),
        kind: ProviderKind::Gemini,
        base_url: String::new(),
        default_model: "gemini-2.5-flash".to_string(),
        api_key_secret: None,
        api_key_inline: None,
        enabled: true,
    };
    let pg = build_provider_from_config(&cfg_gemini, Some("gem-key".to_string())).unwrap();
    assert_eq!(pg.model_label(), "Gemini");

    let cfg_fake = ProviderConfig {
        id: "p4".to_string(),
        label: "Fake".to_string(),
        kind: ProviderKind::Fake,
        base_url: String::new(),
        default_model: "fake".to_string(),
        api_key_secret: None,
        api_key_inline: None,
        enabled: true,
    };
    let pf = build_provider_from_config(&cfg_fake, None).unwrap();
    assert_eq!(pf.model_label(), "fake");
}

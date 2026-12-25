//! BYOK unit tests: SSE framing, the three wire-protocol decoders,
//! the shared stream accumulator, catalog lookups, and provider/engine
//! persistence. No network — every test runs on canned payloads.

use std::sync::Arc;

use anyhow::Result;
use futures_util::stream;
use serde_json::json;
use tokio::sync::Mutex as TokioMutex;

use super::catalog::{auth_style_for, preset_by_slug, AuthStyle};
use super::openai::decode_chunk as decode_openai;
use super::anthropic::AnthropicDecoder;
use super::gemini::GeminiDecoder;
use super::stream::{consume_events, NormalizedEvent, SseFramer};
use super::types::*;
use crate::core::{GenerationEndReason, GenerationStats};

fn test_db() -> crate::core::database::Database {
    let path = std::env::temp_dir().join(format!(
        "auralyne_byok_test_{}.db",
        uuid::Uuid::new_v4()
    ));
    crate::core::database::Database::new(path).unwrap()
}

fn provider(id: &str, key: &str) -> ProviderConnection {
    ProviderConnection {
        id: id.to_string(),
        name: format!("Provider {}", id),
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://api.example.com/v1".to_string(),
        enabled: true,
        api_key: key.to_string(),
        has_key: !key.is_empty(),
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn api_model(provider_id: &str, model_id: &str) -> ApiModelInfo {
    ApiModelInfo {
        provider_id: provider_id.to_string(),
        provider_name: "P".to_string(),
        model_id: model_id.to_string(),
        display_name: model_id.to_string(),
        protocol: ApiProtocol::OpenAiCompat,
        capabilities: ApiModelCapabilities::default(),
        fetched_at: String::new(),
    }
}

// ---------- Catalog ----------

#[test]
fn catalog_presets_lookup() {
    assert!(preset_by_slug("openai").is_some());
    assert!(preset_by_slug("anthropic").is_some());
    assert!(preset_by_slug("gemini").is_some());
    assert!(preset_by_slug("openrouter").is_some());
    assert!(preset_by_slug("custom").is_some());
    assert!(preset_by_slug("does-not-exist").is_none());
}

#[test]
fn catalog_auth_styles() {
    // Preset slugs pick their own auth style.
    assert_eq!(
        auth_style_for(ApiProtocol::Anthropic, Some("anthropic")),
        AuthStyle::Anthropic
    );
    assert_eq!(
        auth_style_for(ApiProtocol::Gemini, Some("gemini")),
        AuthStyle::GeminiHeader
    );
    // Protocol defaults when no preset matches.
    assert_eq!(
        auth_style_for(ApiProtocol::OpenAiCompat, None),
        AuthStyle::Bearer
    );
    assert_eq!(
        auth_style_for(ApiProtocol::Anthropic, Some("bogus")),
        AuthStyle::Anthropic
    );
    assert_eq!(
        auth_style_for(ApiProtocol::Gemini, None),
        AuthStyle::GeminiHeader
    );
}

#[test]
fn protocol_parse_roundtrip() {
    for (s, p) in [
        ("openai_compat", ApiProtocol::OpenAiCompat),
        ("openai", ApiProtocol::OpenAiCompat),
        ("anthropic", ApiProtocol::Anthropic),
        ("gemini", ApiProtocol::Gemini),
    ] {
        assert_eq!(ApiProtocol::parse(s), Some(p));
        assert_eq!(ApiProtocol::parse(p.as_str()), Some(p));
    }
    assert_eq!(ApiProtocol::parse("bogus"), None);
}

// ---------- Types / serde ----------

#[test]
fn engine_selection_defaults_and_roundtrip() {
    let sel = EngineSelection::default();
    assert_eq!(sel.kind, EngineKind::Local);
    let json = serde_json::to_string(&sel).unwrap();
    let back: EngineSelection = serde_json::from_str(&json).unwrap();
    assert_eq!(back.kind, EngineKind::Local);

    let api = EngineSelection {
        kind: EngineKind::Api,
        provider_id: Some("openai".into()),
        model_id: Some("gpt-4o".into()),
        local_model: None,
    };
    let back: EngineSelection =
        serde_json::from_str(&serde_json::to_string(&api).unwrap()).unwrap();
    assert_eq!(back.kind, EngineKind::Api);
    assert_eq!(back.provider_id.as_deref(), Some("openai"));
    assert_eq!(back.model_id.as_deref(), Some("gpt-4o"));

    // Empty JSON must not panic — defaults to Local.
    let back: EngineSelection = serde_json::from_str("{}").unwrap();
    assert_eq!(back.kind, EngineKind::Local);
}

#[test]
fn api_model_picker_key() {
    let m = api_model("prov1", "gpt-4o");
    assert_eq!(m.picker_key(), "prov1::gpt-4o");
}

// ---------- SSE framing ----------

#[test]
fn sse_framer_handles_chunk_boundaries() {
    let mut f = SseFramer::new();
    // Split a data line mid-payload across two feeds.
    let part1 = b"data: {\"a\":1}\nda";
    let part2 = b"ta: {\"b\":2}\n\ndata: [DONE]\n";
    assert_eq!(f.feed(part1), vec!["{\"a\":1}".to_string()]);
    let out = f.feed(part2);
    assert_eq!(out, vec!["{\"b\":2}".to_string()]);
    assert!(f.is_done());
}

#[test]
fn sse_framer_skips_comments_and_events() {
    let mut f = SseFramer::new();
    let out = f.feed(b": keep-alive\nevent: message\ndata: {\"x\":1}\n\n");
    assert_eq!(out, vec!["{\"x\":1}".to_string()]);
    assert!(!f.is_done());
}

#[test]
fn sse_framer_named_pairs_events() {
    let mut f = SseFramer::new();
    let out = f.feed_named(b"event: content_block_delta\ndata: {\"t\":1}\n");
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].0, "__event__:content_block_delta");
    assert_eq!(out[1], (String::new(), "{\"t\":1}".to_string()));
}

#[test]
fn sse_framer_finish_flushes_trailing_line() {
    let mut f = SseFramer::new();
    f.feed(b"data: {\"complete\":true}"); // no trailing newline
    let out = f.finish();
    assert_eq!(out, vec!["{\"complete\":true}".to_string()]);
}

// ---------- OpenAI-compatible decoder ----------

#[test]
fn openai_decodes_content_and_reasoning() {
    let events = decode_openai(
        &json!({"choices": [{"delta": {
            "reasoning_content": "thinking...",
            "content": "Hello"
        }}]})
        .to_string(),
    );
    assert!(events.iter().any(|e| matches!(e, NormalizedEvent::Reasoning(r) if r == "thinking...")));
    assert!(events.iter().any(|e| matches!(e, NormalizedEvent::Content(c) if c == "Hello")));
}

#[test]
fn openai_decodes_reasoning_details_and_reasoning_alias() {
    // `reasoning` alias alone works (OpenRouter-style).
    let events = decode_openai(
        &json!({"choices": [{"delta": {"reasoning": "via reasoning key"}}]}).to_string(),
    );
    assert!(events.iter().any(|e| matches!(e, NormalizedEvent::Reasoning(r) if r == "via reasoning key")));

    // `reasoning_details` alone works (structured-reasoning providers).
    let events = decode_openai(
        &json!({"choices": [{"delta": {
            "reasoning_details": [{"text": "via details"}]
        }}]})
        .to_string(),
    );
    assert!(events.iter().any(|e| matches!(e, NormalizedEvent::Reasoning(r) if r == "via details")));
}

#[test]
fn openai_reasoning_sources_are_not_duplicated() {
    // OpenRouter sends `reasoning` AND `reasoning_details[].text` with the
    // SAME delta — only one source may emit or every thought streams twice.
    let events = decode_openai(
        &json!({"choices": [{"delta": {
            "reasoning": "same text",
            "reasoning_details": [{"text": "same text"}]
        }}]})
        .to_string(),
    );
    let count = events
        .iter()
        .filter(|e| matches!(e, NormalizedEvent::Reasoning(r) if r == "same text"))
        .count();
    assert_eq!(count, 1);

    // reasoning_content wins over reasoning when both are present —
    // emitting both would stream every thought twice.
    let events = decode_openai(
        &json!({"choices": [{"delta": {
            "reasoning_content": "deepseek style",
            "reasoning": "other"
        }}]})
        .to_string(),
    );
    let texts: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            NormalizedEvent::Reasoning(r) => Some(r.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, vec!["deepseek style"]);
}

#[test]
fn openai_decodes_tool_call_deltas() {
    let payload = json!({"choices": [{"delta": {"tool_calls": [
        {"index": 0, "id": "call_1", "function": {"name": "read_file", "arguments": "{\"pa"}},
        {"index": 0, "function": {"arguments": "th\":\"a.rs\"}"}}
    ]}}]})
    .to_string();
    let events = decode_openai(&payload);
    let deltas: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            NormalizedEvent::ToolCallDelta { index, id, name, args_delta } => {
                Some((*index, id.clone(), name.clone(), args_delta.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(deltas.len(), 2);
    assert_eq!(deltas[0].0, 0);
    assert_eq!(deltas[0].1.as_deref(), Some("call_1"));
    assert_eq!(deltas[0].2.as_deref(), Some("read_file"));
    assert_eq!(deltas[0].3.as_deref(), Some("{\"pa"));
    assert_eq!(deltas[1].3.as_deref(), Some("th\":\"a.rs\"}"));
}

#[test]
fn openai_maps_finish_reasons() {
    for (wire, expected) in [
        ("stop", GenerationEndReason::StopSequence),
        ("length", GenerationEndReason::MaxTokens),
        ("max_tokens", GenerationEndReason::MaxTokens),
        ("tool_calls", GenerationEndReason::ToolCall),
        ("function_call", GenerationEndReason::ToolCall),
    ] {
        let events = decode_openai(
            &json!({"choices": [{"finish_reason": wire}]}).to_string(),
        );
        assert!(
            events.iter().any(|e| matches!(e, NormalizedEvent::Finish(r) if std::mem::discriminant(r) == std::mem::discriminant(&expected))),
            "finish_reason {} not mapped",
            wire
        );
    }
    // content_filter surfaces as an error, not a silent stop.
    let events = decode_openai(
        &json!({"choices": [{"finish_reason": "content_filter"}]}).to_string(),
    );
    assert!(events.iter().any(|e| matches!(e, NormalizedEvent::Finish(GenerationEndReason::Error(_)))));
}

#[test]
fn openai_decodes_usage_and_error() {
    let usage_events = decode_openai(
        &json!({"usage": {"prompt_tokens": 10, "completion_tokens": 5},
                "choices": []})
        .to_string(),
    );
    assert!(usage_events.iter().any(|e| matches!(
        e,
        NormalizedEvent::Usage(u) if u.prompt_tokens == 10 && u.generated_tokens == 5
    )));

    let err_events = decode_openai(
        &json!({"error": {"message": "rate limited"}}).to_string(),
    );
    assert!(err_events.iter().any(|e| matches!(
        e,
        NormalizedEvent::Error(m) if m == "rate limited"
    )));

    // Malformed payloads produce no events rather than panicking.
    assert!(decode_openai("not json").is_empty());
    assert!(decode_openai("{}").is_empty());
}

// ---------- Anthropic decoder ----------

#[test]
fn anthropic_full_stream_lifecycle() {
    let mut d = AnthropicDecoder::new();

    // message_start carries input usage (incl. cache tokens).
    let ev = d.decode(
        "message_start",
        &json!({"type": "message_start", "message": {"usage": {
            "input_tokens": 100,
            "cache_read_input_tokens": 20,
            "cache_creation_input_tokens": 5,
            "output_tokens": 1
        }}})
        .to_string(),
    );
    assert!(ev.is_empty());

    // Thinking block + deltas → Reasoning.
    d.decode(
        "content_block_start",
        &json!({"type": "content_block_start", "index": 0,
                "content_block": {"type": "thinking", "thinking": ""}})
        .to_string(),
    );
    let ev = d.decode(
        "content_block_delta",
        &json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "thinking_delta", "thinking": "hmm"}})
        .to_string(),
    );
    assert!(ev.iter().any(|e| matches!(e, NormalizedEvent::Reasoning(r) if r == "hmm")));

    // Text block + deltas → Content.
    d.decode(
        "content_block_start",
        &json!({"type": "content_block_start", "index": 1,
                "content_block": {"type": "text", "text": ""}})
        .to_string(),
    );
    let ev = d.decode(
        "content_block_delta",
        &json!({"type": "content_block_delta", "index": 1,
                "delta": {"type": "text_delta", "text": "Hi"}})
        .to_string(),
    );
    assert!(ev.iter().any(|e| matches!(e, NormalizedEvent::Content(c) if c == "Hi")));

    // message_delta stop_reason + usage, then message_stop → Usage+Finish.
    d.decode(
        "message_delta",
        &json!({"type": "message_delta",
                "delta": {"stop_reason": "end_turn"},
                "usage": {"output_tokens": 42}})
        .to_string(),
    );
    let ev = d.decode("message_stop", &json!({"type": "message_stop"}).to_string());
    assert!(ev.iter().any(|e| matches!(e, NormalizedEvent::Usage(u) if u.prompt_tokens == 125 && u.generated_tokens == 42)));
    assert!(ev.iter().any(|e| matches!(e, NormalizedEvent::Finish(GenerationEndReason::Normal))));
}

#[test]
fn anthropic_tool_use_block() {
    let mut d = AnthropicDecoder::new();
    let ev = d.decode(
        "content_block_start",
        &json!({"type": "content_block_start", "index": 2,
                "content_block": {"type": "tool_use", "id": "toolu_1", "name": "bash"}})
        .to_string(),
    );
    assert!(ev.iter().any(|e| matches!(
        e,
        NormalizedEvent::ToolCallDelta { index: 2, id: Some(id), name: Some(n), .. }
            if id == "toolu_1" && n == "bash"
    )));

    let ev = d.decode(
        "content_block_delta",
        &json!({"type": "content_block_delta", "index": 2,
                "delta": {"type": "input_json_delta", "partial_json": "{\"cmd\":"}})
        .to_string(),
    );
    assert!(ev.iter().any(|e| matches!(
        e,
        NormalizedEvent::ToolCallDelta { index: 2, args_delta: Some(a), .. } if a == "{\"cmd\":"
    )));

    // tool_use stop_reason maps to ToolCall.
    d.decode(
        "message_delta",
        &json!({"type": "message_delta",
                "delta": {"stop_reason": "tool_use"}})
        .to_string(),
    );
}

#[test]
fn anthropic_error_and_refusal() {
    let mut d = AnthropicDecoder::new();
    let ev = d.decode(
        "error",
        &json!({"type": "error", "error": {"message": "overloaded"}}).to_string(),
    );
    assert!(ev.iter().any(|e| matches!(e, NormalizedEvent::Error(m) if m == "overloaded")));

    // Event name may be empty — the data's own `type` drives decoding.
    let ev = d.decode(
        "",
        &json!({"type": "message_delta", "delta": {"stop_reason": "refusal"}}).to_string(),
    );
    assert!(ev.iter().any(|e| matches!(e, NormalizedEvent::Finish(GenerationEndReason::Error(_)))));
}

// ---------- Gemini decoder ----------

#[test]
fn gemini_decodes_text_thoughts_and_calls() {
    let mut d = GeminiDecoder::new();
    let payload = json!({
        "candidates": [{
            "content": {"parts": [
                {"text": "let me think", "thought": true},
                {"text": "answer"},
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}
            ]},
            "finishReason": "STOP"
        }],
        "usageMetadata": {"promptTokenCount": 30, "candidatesTokenCount": 7, "thoughtsTokenCount": 11}
    })
    .to_string();
    let events = d.decode(&payload);

    assert!(events.iter().any(|e| matches!(e, NormalizedEvent::Reasoning(r) if r == "let me think")));
    assert!(events.iter().any(|e| matches!(e, NormalizedEvent::Content(c) if c == "answer")));
    assert!(events.iter().any(|e| matches!(
        e,
        NormalizedEvent::ToolCallDelta { name: Some(n), args_delta: Some(a), .. }
            if n == "get_weather" && a.contains("Paris")
    )));
    // thoughtsTokenCount counts toward generated tokens.
    assert!(events.iter().any(|e| matches!(
        e,
        NormalizedEvent::Usage(u) if u.prompt_tokens == 30 && u.generated_tokens == 18
    )));
    assert!(events.iter().any(|e| matches!(e, NormalizedEvent::Finish(GenerationEndReason::Normal))));
}

#[test]
fn gemini_maps_finish_reasons() {
    let mut d = GeminiDecoder::new();
    for (wire, is_err) in [
        ("MAX_TOKENS", false),
        ("SAFETY", true),
        ("RECITATION", true),
        ("OTHER", true),
    ] {
        let ev = d.decode(
            &json!({"candidates": [{"content": {"parts": [{"text": "x"}]}, "finishReason": wire}]})
                .to_string(),
        );
        let has_finish = ev.iter().any(|e| matches!(e, NormalizedEvent::Finish(_)));
        assert!(has_finish, "finishReason {} produced no Finish", wire);
        if is_err {
            assert!(ev.iter().any(|e| matches!(e, NormalizedEvent::Finish(GenerationEndReason::Error(_)))),
                "finishReason {} should be an error", wire);
        }
    }
}

#[test]
fn gemini_malformed_payloads_are_safe() {
    let mut d = GeminiDecoder::new();
    assert!(d.decode("not json").is_empty());
    assert!(d.decode("{}").is_empty());
}

// ---------- Shared accumulator ----------

async fn run_events(
    events: Vec<NormalizedEvent>,
    cancelled: Arc<TokioMutex<bool>>,
) -> Result<(
    String,
    Option<String>,
    Vec<crate::core::StreamingToolCall>,
    u32,
    bool,
    GenerationEndReason,
)> {
    let stats = Arc::new(TokioMutex::new(None::<GenerationStats>));
    consume_events(
        stream::iter(events.into_iter().map(Ok::<_, anyhow::Error>)),
        &cancelled,
        |_chunk, _is_reasoning| {},
        0,
        false,
        None,
        &stats,
    )
    .await
}

#[tokio::test]
async fn consume_events_content_and_reasoning() {
    let cancelled = Arc::new(TokioMutex::new(false));
    let (content, reasoning, tools, _ep, _lwr, end) = run_events(
        vec![
            NormalizedEvent::Reasoning("think".into()),
            NormalizedEvent::Content("answer".into()),
            NormalizedEvent::Finish(GenerationEndReason::Normal),
        ],
        cancelled,
    )
    .await
    .unwrap();
    assert_eq!(content, "answer");
    assert!(reasoning.unwrap().contains("EPISODE_1:think"));
    assert!(tools.is_empty());
    assert_eq!(end, GenerationEndReason::Normal);
}

#[tokio::test]
async fn consume_events_tool_calls_force_toolcall_end() {
    let cancelled = Arc::new(TokioMutex::new(false));
    let (_c, _r, tools, _ep, _lwr, end) = run_events(
        vec![
            NormalizedEvent::ToolCallDelta {
                index: 0,
                id: Some("call_1".into()),
                name: Some("read_file".into()),
                args_delta: Some("{\"path\":".into()),
            },
            NormalizedEvent::ToolCallDelta {
                index: 0,
                id: None,
                name: None,
                args_delta: Some("\"a.rs\"}".into()),
            },
            NormalizedEvent::Finish(GenerationEndReason::Normal),
        ],
        cancelled,
    )
    .await
    .unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "read_file");
    assert_eq!(tools[0].arguments, "{\"path\":\"a.rs\"}");
    // Any collected tool call upgrades the end reason — same rule as local.
    assert_eq!(end, GenerationEndReason::ToolCall);
}

#[tokio::test]
async fn consume_events_cancellation_and_errors() {
    // Cancelled flag → Cancelled end reason.
    let cancelled = Arc::new(TokioMutex::new(true));
    let (_c, _r, _t, _ep, _lwr, end) = run_events(
        vec![NormalizedEvent::Content("never".into())],
        cancelled,
    )
    .await
    .unwrap();
    assert_eq!(end, GenerationEndReason::Cancelled);

    // Provider Error event → Error end reason.
    let cancelled = Arc::new(TokioMutex::new(false));
    let (_c, _r, _t, _ep, _lwr, end) = run_events(
        vec![
            NormalizedEvent::Content("partial".into()),
            NormalizedEvent::Error("rate limited".into()),
        ],
        cancelled,
    )
    .await
    .unwrap();
    assert!(matches!(end, GenerationEndReason::Error(m) if m == "rate limited"));

    // Stream-level Err → Error end reason.
    let stats = Arc::new(TokioMutex::new(None::<GenerationStats>));
    let cancelled = Arc::new(TokioMutex::new(false));
    let result = consume_events(
        stream::iter(vec![
            Ok(NormalizedEvent::Content("x".into())),
            Err(anyhow::anyhow!("connection reset")),
        ]),
        &cancelled,
        |_c, _r| {},
        0,
        false,
        None,
        &stats,
    )
    .await
    .unwrap();
    assert!(matches!(result.5, GenerationEndReason::Error(_)));
}

#[tokio::test]
async fn consume_events_usage_updates_stats() {
    let cancelled = Arc::new(TokioMutex::new(false));
    let stats = Arc::new(TokioMutex::new(None::<GenerationStats>));
    consume_events(
        stream::iter(vec![
            Ok(NormalizedEvent::Usage(Box::new(super::stream::StreamUsage {
                prompt_tokens: 11,
                generated_tokens: 22,
                tokens_per_second: 30.0,
                prefill_tokens_per_second: 0.0,
                prompt_eval_time_ms: 0.0,
                eval_time_ms: 0.0,
                total_time_ms: 0.0,
            }))),
            Ok(NormalizedEvent::Finish(GenerationEndReason::Normal)),
        ]),
        &cancelled,
        |_c, _r| {},
        0,
        false,
        None,
        &stats,
    )
    .await
    .unwrap();
    let s = stats.lock().await.clone().unwrap();
    assert_eq!(s.prompt_tokens, 11);
    assert_eq!(s.generated_tokens, 22);
    assert_eq!(s.tokens_per_second, 30.0);
}

// ---------- Store / persistence ----------

#[test]
fn store_provider_crud_and_sealed_key() {
    let db = test_db();

    // Insert with a key.
    db.upsert_api_provider(&provider("p1", "sk-secret-123")).unwrap();
    let got = db.get_api_provider("p1").unwrap().unwrap();
    assert_eq!(got.api_key, "sk-secret-123");
    assert!(got.has_key);
    assert_eq!(got.protocol, ApiProtocol::OpenAiCompat);

    // The raw DB column must hold the sealed form, never plaintext.
    {
        let conn = db.conn.lock().unwrap();
        let sealed: String = conn
            .query_row(
                "SELECT api_key_sealed FROM api_providers WHERE id = 'p1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(crate::secrets::is_sealed(&sealed));
        assert!(!sealed.contains("sk-secret-123"));
    }

    // Upsert with an empty key keeps the stored one.
    let mut p = provider("p1", "");
    p.name = "Renamed".into();
    db.upsert_api_provider(&p).unwrap();
    let got = db.get_api_provider("p1").unwrap().unwrap();
    assert_eq!(got.name, "Renamed");
    assert_eq!(got.api_key, "sk-secret-123");

    // set_api_provider_key rotates the key.
    db.set_api_provider_key("p1", "sk-new-456").unwrap();
    assert_eq!(db.get_api_provider("p1").unwrap().unwrap().api_key, "sk-new-456");

    // rename + disable + delete.
    db.rename_api_provider("p1", "Final name").unwrap();
    assert_eq!(db.get_api_provider("p1").unwrap().unwrap().name, "Final name");
    db.set_api_provider_enabled("p1", false).unwrap();
    assert!(!db.get_api_provider("p1").unwrap().unwrap().enabled);
    db.delete_api_provider("p1").unwrap();
    assert!(db.get_api_provider("p1").unwrap().is_none());
}

#[test]
fn store_provider_infos_never_expose_key() {
    let db = test_db();
    db.upsert_api_provider(&provider("p1", "sk-hidden")).unwrap();
    let infos = db.list_api_provider_infos().unwrap();
    assert_eq!(infos.len(), 1);
    // ProviderInfo has no key field by construction; serialize and check.
    let json = serde_json::to_string(&infos[0]).unwrap();
    assert!(!json.contains("sk-hidden"));
    assert!(json.contains("\"has_key\":true"));
}

#[test]
fn store_models_cache_roundtrip() {
    let db = test_db();
    db.upsert_api_provider(&provider("p1", "k")).unwrap();
    let mut m = api_model("p1", "gpt-4o");
    m.display_name = "GPT-4o".into();
    m.capabilities.context_length = Some(128000);
    db.replace_api_provider_models("p1", "Provider p1", &[m.clone(), api_model("p1", "gpt-4o-mini")])
        .unwrap();

    let models = db.list_api_provider_models("p1").unwrap();
    assert_eq!(models.len(), 2);
    let gpt4o = db.get_api_model("p1", "gpt-4o").unwrap().unwrap();
    assert_eq!(gpt4o.display_name, "GPT-4o");
    assert_eq!(gpt4o.capabilities.context_length, Some(128000));
    assert_eq!(gpt4o.provider_name, "Provider p1");

    // list_all only includes enabled providers.
    db.set_api_provider_enabled("p1", false).unwrap();
    assert!(db.list_all_api_models().unwrap().is_empty());
    db.set_api_provider_enabled("p1", true).unwrap();
    assert_eq!(db.list_all_api_models().unwrap().len(), 2);

    // Refresh replaces (not appends) the catalog.
    db.replace_api_provider_models("p1", "Provider p1", &[api_model("p1", "only-one")])
        .unwrap();
    assert_eq!(db.list_api_provider_models("p1").unwrap().len(), 1);
}

// ---------- Live provider smoke test (opt-in, never committed keys) ----------

/// End-to-end check against a REAL provider. Skipped by default; run with:
///   AURALYNE_LIVE_PROVIDER_KEY=sk-or-... cargo test live_openrouter -- --ignored
/// The key comes from the environment only — never hardcode it here.
#[tokio::test]
#[ignore]
async fn live_openrouter_smoke() {
    let key = std::env::var("AURALYNE_LIVE_PROVIDER_KEY")
        .expect("set AURALYNE_LIVE_PROVIDER_KEY to run the live smoke test");

    let conn = ProviderConnection {
        id: "openrouter".to_string(), // preset slug → OpenRouter headers
        name: "OpenRouter".to_string(),
        protocol: ApiProtocol::OpenAiCompat,
        base_url: "https://openrouter.ai/api/v1".to_string(),
        enabled: true,
        api_key: key,
        has_key: true,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let model = ApiModelInfo {
        provider_id: "openrouter".to_string(),
        provider_name: "OpenRouter".to_string(),
        model_id: std::env::var("AURALYNE_LIVE_MODEL")
            .unwrap_or_else(|_| "openrouter/free".to_string()),
        display_name: String::new(),
        protocol: ApiProtocol::OpenAiCompat,
        capabilities: ApiModelCapabilities::default(),
        fetched_at: String::new(),
    };
    let registry = Arc::new(std::sync::Mutex::new(crate::core::ToolRegistry::new()));
    let client = super::client::ApiClient::new(
        &conn,
        Some(&model),
        registry,
        crate::core::InferenceParams::default(),
        false,
    );

    // 1) Catalog fetch must succeed and return a non-trivial model list.
    let models = client.fetch_models().await.expect("fetch_models failed");
    assert!(models.len() > 100, "expected OpenRouter catalog, got {}", models.len());
    println!("[LIVE] catalog: {} models", models.len());

    // 2) Streaming generation end-to-end.
    let cancelled = Arc::new(TokioMutex::new(false));
    let (content, reasoning, tools, _ep, _lwr, end) = client
        .generate_stream(
            vec![json!({"role": "user", "content": "Reply with exactly: PONG"})],
            false,
            cancelled,
            |_chunk, _is_reasoning| {},
            false, // no tools — pure text path
            crate::core::OperationMode::Ask,
            &[],
            false,
            0,
            false,
            false,
            None,
        )
        .await
        .expect("generate_stream failed");

    println!("[LIVE] content={:?} reasoning_len={} end={:?}",
        content.chars().take(80).collect::<String>(),
        reasoning.as_ref().map(|r| r.len()).unwrap_or(0),
        end);
    assert!(content.to_uppercase().contains("PONG"), "unexpected content: {}", content);
    assert!(tools.is_empty());
    assert!(matches!(end, GenerationEndReason::Normal | GenerationEndReason::StopSequence));
}

#[test]
fn store_engine_selection_persists() {
    let db = test_db();
    // Default is Local.
    assert_eq!(db.get_engine_selection().unwrap().kind, EngineKind::Local);

    let sel = EngineSelection {
        kind: EngineKind::Api,
        provider_id: Some("openai".into()),
        model_id: Some("gpt-4o".into()),
        local_model: None,
    };
    db.set_engine_selection(&sel).unwrap();
    let back = db.get_engine_selection().unwrap();
    assert_eq!(back.kind, EngineKind::Api);
    assert_eq!(back.provider_id.as_deref(), Some("openai"));
    assert_eq!(back.model_id.as_deref(), Some("gpt-4o"));

    // Switching back to local keeps the last local model name.
    let local = EngineSelection {
        kind: EngineKind::Local,
        provider_id: None,
        model_id: None,
        local_model: Some("Qwen3-4B.gguf".into()),
    };
    db.set_engine_selection(&local).unwrap();
    let back = db.get_engine_selection().unwrap();
    assert_eq!(back.kind, EngineKind::Local);
    assert_eq!(back.local_model.as_deref(), Some("Qwen3-4B.gguf"));
}

#[test]
fn gemini3_uses_thinking_level_not_budget() {
    use super::gemini::build_chat_body;
    let params = crate::core::InferenceParams {
        reasoning_effort: "high".to_string(),
        ..Default::default()
    };
    let msgs = vec![json!({"role": "user", "content": "hi"})];

    // Gemini 3 Pro: thinkingLevel HIGH, NO thinkingBudget (400s on Gemini 4,
    // intermittent 400s on Gemini 3).
    let body = build_chat_body(
        "gemini-3-pro-preview", &msgs, &[], false, false, &params,
        crate::core::OperationMode::Ask, true, 8192,
    );
    let tc = &body["generationConfig"]["thinkingConfig"];
    assert_eq!(tc["thinkingLevel"], "HIGH");
    assert!(tc.get("thinkingBudget").is_none(), "thinkingBudget must not be sent to Gemini 3+");
    assert_eq!(tc["includeThoughts"], true);

    // Disabled thinking on Gemini 3 → LOW (MINIMAL unsupported on Pro/4).
    let body = build_chat_body(
        "gemini-3-flash-preview", &msgs, &[], false, false, &params,
        crate::core::OperationMode::Ask, false, 8192,
    );
    let tc = &body["generationConfig"]["thinkingConfig"];
    assert_eq!(tc["thinkingLevel"], "LOW");
    assert_eq!(tc["includeThoughts"], false);

    // Auto effort on Gemini 3 → dynamic thinking (no level key at all).
    let params_auto = crate::core::InferenceParams::default();
    let body = build_chat_body(
        "gemini-3.1-flash-lite", &msgs, &[], false, false, &params_auto,
        crate::core::OperationMode::Ask, true, 8192,
    );
    let tc = &body["generationConfig"]["thinkingConfig"];
    assert!(tc.get("thinkingLevel").is_none());
    assert_eq!(tc["includeThoughts"], true);

    // Gemini 2.5 keeps thinkingBudget path.
    let body = build_chat_body(
        "gemini-2.5-flash", &msgs, &[], false, false, &params,
        crate::core::OperationMode::Ask, true, 8192,
    );
    let tc = &body["generationConfig"]["thinkingConfig"];
    assert_eq!(tc["thinkingBudget"], 16384);
    assert!(tc.get("thinkingLevel").is_none());
}

#[test]
fn openai_caps_pricing_and_non_chat() {
    use super::openai::capabilities_for;

    // OpenRouter-style free model: zero pricing + :free suffix.
    let raw = json!({
        "id": "openrouter/free",
        "pricing": {"prompt": "0", "completion": "0"},
        "architecture": {"input_modalities": ["text"]},
    });
    let caps = capabilities_for("openrouter/free", &raw);
    assert_eq!(caps.is_free, Some(true));
    assert!(!caps.non_chat);

    // Paid model with nonzero pricing.
    let raw = json!({
        "id": "openai/gpt-4o",
        "pricing": {"prompt": "0.0000025", "completion": "0.00001"},
    });
    let caps = capabilities_for("openai/gpt-4o", &raw);
    assert_eq!(caps.is_free, Some(false));
    assert!(!caps.non_chat);

    // No pricing info (plain OpenAI /models) → unknown, treated paid.
    let caps = capabilities_for("gpt-4o-mini", &json!({"id": "gpt-4o-mini"}));
    assert_eq!(caps.is_free, None);

    // Non-chat endpoints are flagged and lose tool support.
    for id in ["openai/text-embedding-3-large", "openai/whisper-1", "google/imagen-4"] {
        let caps = capabilities_for(id, &json!({"id": id}));
        assert!(caps.non_chat, "{} should be non_chat", id);
        assert_eq!(caps.tools, crate::core::CapabilityStatus::Unsupported);
    }
}

#[test]
fn api_key_is_sanitized_and_hint_masked() {
    let db = test_db();
    let messy = "  Bearer \"sk-or-v1-abcdef1234567890\"  ";
    db.upsert_api_provider(&provider("p1", messy)).unwrap();

    let loaded = db.get_api_provider("p1").unwrap().unwrap();
    assert_eq!(loaded.api_key, "sk-or-v1-abcdef1234567890");

    let infos = db.list_api_provider_infos().unwrap();
    let hint = infos[0].key_hint.clone().expect("key_hint");
    assert!(hint.starts_with("sk-or-v1-"), "hint={}", hint);
    assert!(hint.ends_with("7890"), "hint={}", hint);
    assert!(!hint.contains("abcdef"), "hint leaks secret: {}", hint);
}

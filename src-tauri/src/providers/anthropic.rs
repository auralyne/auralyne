//! Anthropic Messages protocol: POST {base}/v1/messages, SSE `event:` +
//! `data:` pairs. Handles the structural differences vs OpenAI format:
//! system is a top-level param, tool results are `tool_result` content
//! blocks inside user turns, tool calls are `tool_use` blocks with object
//! inputs, and thinking arrives as `thinking`/`thinking_delta` blocks.

use anyhow::Result;
use serde_json::{json, Value};
use std::collections::HashMap;

use super::stream::{NormalizedEvent, StreamUsage};
use super::types::ApiModelCapabilities;
use crate::core::{CapabilityStatus, GenerationEndReason};

pub const ANTHROPIC_VERSION: &str = "2023-06-01";
/// Required for interleaved thinking between tool calls — exactly the
/// behavior users expect from the Thinking UI.
pub const INTERLEAVED_THINKING_BETA: &str = "interleaved-thinking-2025-05-14";

/// Messages endpoint: base may be `https://api.anthropic.com` or already
/// include `/v1` for compatible gateways.
pub fn messages_url(base_url: &str) -> String {
    let b = base_url.trim_end_matches('/');
    if b.ends_with("/v1") {
        format!("{}/messages", b)
    } else {
        format!("{}/v1/messages", b)
    }
}

pub fn models_url(base_url: &str) -> String {
    let b = base_url.trim_end_matches('/');
    if b.ends_with("/v1") {
        format!("{}/models", b)
    } else {
        format!("{}/v1/models", b)
    }
}

// ---------- Message translation ----------

/// Parse a `data:image/...;base64,....` URL into (media_type, data).
fn parse_data_image_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let media_type = meta.split(';').next().unwrap_or("image/png").to_string();
    if !media_type.starts_with("image/") {
        return None;
    }
    Some((media_type, data.to_string()))
}

fn text_of_content(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| {
                if p.get("type").and_then(|t| t.as_str()) == Some("text") {
                    p.get("text").and_then(|t| t.as_str()).map(String::from)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Convert one OpenAI-ish content value into Anthropic content blocks.
fn content_to_blocks(content: &Value) -> Vec<Value> {
    match content {
        Value::String(s) => {
            if s.is_empty() {
                vec![]
            } else {
                vec![json!({"type": "text", "text": s})]
            }
        }
        Value::Array(parts) => {
            let mut blocks = Vec::new();
            for part in parts {
                match part.get("type").and_then(|t| t.as_str()) {
                    Some("text") => {
                        if let Some(t) = part.get("text").and_then(|t| t.as_str()) {
                            if !t.is_empty() {
                                blocks.push(json!({"type": "text", "text": t}));
                            }
                        }
                    }
                    Some("image_url") => {
                        let url = part
                            .pointer("/image_url/url")
                            .and_then(|u| u.as_str())
                            .unwrap_or("");
                        if let Some((media_type, data)) = parse_data_image_url(url) {
                            blocks.push(json!({
                                "type": "image",
                                "source": {"type": "base64", "media_type": media_type, "data": data}
                            }));
                        } else if url.starts_with("http://") || url.starts_with("https://") {
                            blocks.push(json!({
                                "type": "image",
                                "source": {"type": "url", "url": url}
                            }));
                        }
                    }
                    _ => {}
                }
            }
            blocks
        }
        _ => vec![],
    }
}

/// Build the Anthropic request parts: (system_prompt, messages).
/// Internal `role:"tool"` messages become `tool_result` blocks inside a
/// user turn; consecutive tool results are grouped into one user message
/// as the API requires.
pub fn translate_messages(messages: &[Value], continuation: bool) -> (String, Vec<Value>) {
    let mut system_parts: Vec<String> = Vec::new();
    // Anthropic messages: Vec<{role, content: [blocks]}>
    let mut out: Vec<Value> = Vec::new();

    let mut pending_tool_results: Vec<Value> = Vec::new();

    let flush_tool_results = |out: &mut Vec<Value>, pending: &mut Vec<Value>| {
        if pending.is_empty() {
            return;
        }
        // Merge with a preceding user message if present.
        let blocks = std::mem::take(pending);
        if let Some(last) = out.last_mut() {
            if last.get("role").and_then(|r| r.as_str()) == Some("user") {
                if let Some(arr) = last.get_mut("content").and_then(|c| c.as_array_mut()) {
                    arr.extend(blocks);
                    return;
                }
            }
        }
        out.push(json!({"role": "user", "content": blocks}));
    };

    for msg in messages {
        let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");
        match role {
            "system" | "developer" => {
                flush_tool_results(&mut out, &mut pending_tool_results);
                let text = text_of_content(msg.get("content").unwrap_or(&Value::Null));
                if !text.is_empty() {
                    system_parts.push(text);
                }
            }
            "user" => {
                flush_tool_results(&mut out, &mut pending_tool_results);
                let mut blocks = content_to_blocks(msg.get("content").unwrap_or(&Value::Null));
                if blocks.is_empty() {
                    blocks.push(json!({"type": "text", "text": " "}));
                }
                // Merge consecutive user messages (Anthropic requires
                // strict alternation).
                if let Some(last) = out.last_mut() {
                    if last.get("role").and_then(|r| r.as_str()) == Some("user") {
                        if let Some(arr) = last.get_mut("content").and_then(|c| c.as_array_mut()) {
                            arr.append(&mut blocks);
                            continue;
                        }
                    }
                }
                out.push(json!({"role": "user", "content": blocks}));
            }
            "assistant" => {
                flush_tool_results(&mut out, &mut pending_tool_results);
                let mut blocks: Vec<Value> = Vec::new();
                // Reasoning content is NOT replayed: Anthropic thinking
                // blocks require a signature we do not store, and sending
                // unsigned thinking is rejected. The model simply reasons
                // again on the next turn.
                let text = text_of_content(msg.get("content").unwrap_or(&Value::Null));
                if !text.is_empty() {
                    blocks.push(json!({"type": "text", "text": text}));
                }
                if let Some(tcs) = msg.get("tool_calls").and_then(|t| t.as_array()) {
                    for tc in tcs {
                        let id = tc.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let name = tc
                            .pointer("/function/name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let args_str = tc
                            .pointer("/function/arguments")
                            .and_then(|v| v.as_str())
                            .unwrap_or("{}");
                        let input: Value =
                            serde_json::from_str(args_str).unwrap_or_else(|_| json!({}));
                        blocks.push(json!({
                            "type": "tool_use",
                            "id": id,
                            "name": name,
                            "input": input
                        }));
                    }
                }
                if blocks.is_empty() {
                    blocks.push(json!({"type": "text", "text": " "}));
                }
                // Merge consecutive assistant messages.
                if let Some(last) = out.last_mut() {
                    if last.get("role").and_then(|r| r.as_str()) == Some("assistant") {
                        if let Some(arr) = last.get_mut("content").and_then(|c| c.as_array_mut()) {
                            arr.append(&mut blocks);
                            continue;
                        }
                    }
                }
                out.push(json!({"role": "assistant", "content": blocks}));
            }
            "tool" => {
                // tool_result block inside a user turn. Multimodal results
                // (e.g. capture_screen screenshots) keep their image parts:
                // content becomes an array of Anthropic content blocks.
                let tool_use_id = msg
                    .get("tool_call_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let raw_content = msg.get("content").unwrap_or(&Value::Null);
                let content = if raw_content.is_array() {
                    let blocks = content_to_blocks(raw_content);
                    if blocks.is_empty() {
                        json!("")
                    } else {
                        json!(blocks)
                    }
                } else {
                    json!(text_of_content(raw_content))
                };
                pending_tool_results.push(json!({
                    "type": "tool_result",
                    "tool_use_id": tool_use_id,
                    "content": content
                }));
            }
            _ => {}
        }
    }
    flush_tool_results(&mut out, &mut pending_tool_results);

    if continuation {
        out.push(json!({
            "role": "user",
            "content": [{"type": "text", "text": "Continue your previous response exactly where it was cut off. Do not repeat any text already written."}]
        }));
    }

    // Anthropic requires the first message to be from the user; if history
    // starts with assistant (edge case), prepend an empty user turn.
    if out.first().map(|m| m.get("role").and_then(|r| r.as_str())) != Some(Some("user")) {
        out.insert(0, json!({"role": "user", "content": [{"type": "text", "text": " "}]}));
    }

    (system_parts.join("\n\n"), out)
}

/// Convert serialized OpenAI-shaped tool JSON into Anthropic tools.
pub fn translate_tools(tools_json: &[Value]) -> Vec<Value> {
    tools_json
        .iter()
        .filter_map(|t| {
            let f = t.get("function")?;
            Some(json!({
                "name": f.get("name")?,
                "description": f.get("description").cloned().unwrap_or(json!("")),
                "input_schema": f.get("parameters").cloned().unwrap_or(json!({"type":"object"}))
            }))
        })
        .collect()
}

/// Thinking budget in tokens from Auralyne's effort vocabulary.
fn thinking_budget(effort: &str) -> i64 {
    match effort {
        "low" | "minimal" => 1024,
        "medium" => 4096,
        "high" => 8192,
        "xhigh" => 16384,
        _ => 4096,
    }
}

/// Build the Messages API request body.
#[allow(clippy::too_many_arguments)]
pub fn build_chat_body(
    model_id: &str,
    messages: &[Value],
    tools_json: &[Value],
    forced_tool_call: bool,
    continuation: bool,
    params: &crate::core::InferenceParams,
    _operation_mode: crate::core::OperationMode,
    enable_thinking: bool,
    effective_ctx: usize,
) -> Value {
    let (system, translated) = translate_messages(messages, continuation);

    // max_tokens is REQUIRED. Bound it by context headroom and the user's
    // own cap; keep headroom for the thinking budget when enabled.
    let thinking_on = enable_thinking;
    let budget = if thinking_on { thinking_budget(&params.reasoning_effort) } else { 0 };
    let mut max_tokens: i64 = if params.max_tokens > 0 {
        params.max_tokens as i64
    } else {
        (effective_ctx as i64 / 4).clamp(1024, 16384)
    };
    // Anthropic requires max_tokens > thinking.budget_tokens.
    if thinking_on && max_tokens <= budget + 256 {
        max_tokens = budget + 2048;
    }

    let mut body = json!({
        "model": model_id,
        "max_tokens": max_tokens.max(256),
        "messages": translated,
        "stream": true,
    });
    if !system.is_empty() {
        body["system"] = json!(system);
    }

    let tools_attached = !tools_json.is_empty() || forced_tool_call;
    let effective_temperature = if tools_attached {
        params.temperature.min(0.3)
    } else {
        params.temperature
    };
    body["temperature"] = json!(effective_temperature.clamp(0.0, 1.0));
    body["top_p"] = json!(params.top_p);
    if params.top_k > 0 {
        body["top_k"] = json!(params.top_k);
    }
    if let Some(ref stops) = params.stop_sequences {
        let stops_vec: Vec<String> = if stops.trim_start().starts_with('[') {
            serde_json::from_str::<Vec<String>>(stops)
                .unwrap_or_else(|_| vec![stops.clone()])
        } else {
            stops
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        if !stops_vec.is_empty() {
            body["stop_sequences"] = json!(stops_vec);
        }
    }

    if thinking_on {
        body["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
    }

    let tools = translate_tools(tools_json);
    if !tools.is_empty() {
        body["tools"] = json!(tools);
        body["tool_choice"] = if forced_tool_call {
            json!({"type": "any"})
        } else {
            json!({"type": "auto"})
        };
    }

    body
}

// ---------- Streaming decoder ----------

/// Per-request decoder state: maps Anthropic content-block indexes to
/// their kind so deltas route to content vs reasoning vs tool args.
#[derive(Default)]
pub struct AnthropicDecoder {
    /// index -> "text" | "thinking" | "tool_use"
    block_kinds: HashMap<i64, String>,
    /// tool_use block index -> (id, name)
    tool_meta: HashMap<i64, (String, String)>,
    input_tokens: i32,
    output_tokens: i32,
}

impl AnthropicDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one SSE event (name, data-json-string). `event` may be empty
    /// when the server omits event lines — the data's `type` field then
    /// carries the same information.
    pub fn decode(&mut self, event: &str, data: &str) -> Vec<NormalizedEvent> {
        let json: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let ty = if event.is_empty() {
            json.get("type").and_then(|t| t.as_str()).unwrap_or("").to_string()
        } else {
            event.to_string()
        };
        let mut events = Vec::new();
        match ty.as_str() {
            "message_start" => {
                if let Some(u) = json.pointer("/message/usage") {
                    self.input_tokens = u
                        .get("input_tokens")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0) as i32;
                    // cache_read/cache_creation count toward prompt cost.
                    let cache_read = u
                        .get("cache_read_input_tokens")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0) as i32;
                    let cache_create = u
                        .get("cache_creation_input_tokens")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0) as i32;
                    self.input_tokens += cache_read + cache_create;
                }
            }
            "content_block_start" => {
                let index = json.get("index").and_then(|v| v.as_i64()).unwrap_or(0);
                if let Some(block) = json.get("content_block") {
                    let btype = block.get("type").and_then(|t| t.as_str()).unwrap_or("");
                    match btype {
                        "thinking" => {
                            self.block_kinds.insert(index, "thinking".into());
                        }
                        "tool_use" => {
                            self.block_kinds.insert(index, "tool_use".into());
                            let id = block.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            let name = block.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            self.tool_meta.insert(
                                index,
                                (id.to_string(), name.to_string()),
                            );
                            events.push(NormalizedEvent::ToolCallDelta {
                                index: index as i32,
                                id: Some(id.to_string()),
                                name: Some(name.to_string()),
                                args_delta: Some(String::new()),
                            });
                        }
                        _ => {
                            self.block_kinds.insert(index, "text".into());
                        }
                    }
                }
            }
            "content_block_delta" => {
                let index = json.get("index").and_then(|v| v.as_i64()).unwrap_or(0);
                let kind = self
                    .block_kinds
                    .get(&index)
                    .cloned()
                    .unwrap_or_else(|| "text".into());
                if let Some(delta) = json.get("delta") {
                    let dtype = delta.get("type").and_then(|t| t.as_str()).unwrap_or("");
                    match dtype {
                        "text_delta" => {
                            if let Some(t) = delta.get("text").and_then(|v| v.as_str()) {
                                if !t.is_empty() {
                                    events.push(NormalizedEvent::Content(t.to_string()));
                                }
                            }
                        }
                        "thinking_delta" => {
                            if let Some(t) = delta.get("thinking").and_then(|v| v.as_str()) {
                                if !t.is_empty() {
                                    events.push(NormalizedEvent::Reasoning(t.to_string()));
                                }
                            }
                        }
                        "input_json_delta" => {
                            if let Some(pj) =
                                delta.get("partial_json").and_then(|v| v.as_str())
                            {
                                events.push(NormalizedEvent::ToolCallDelta {
                                    index: index as i32,
                                    id: None,
                                    name: None,
                                    args_delta: Some(pj.to_string()),
                                });
                            }
                        }
                        _ => {
                            let _ = kind;
                        }
                    }
                }
            }
            "content_block_stop" => {
                let index = json.get("index").and_then(|v| v.as_i64()).unwrap_or(0);
                self.block_kinds.remove(&index);
            }
            "message_delta" => {
                if let Some(stop) = json
                    .pointer("/delta/stop_reason")
                    .and_then(|v| v.as_str())
                {
                    let reason = match stop {
                        "end_turn" => GenerationEndReason::Normal,
                        "max_tokens" => GenerationEndReason::MaxTokens,
                        "tool_use" => GenerationEndReason::ToolCall,
                        "stop_sequence" => GenerationEndReason::StopSequence,
                        "refusal" | "pause_turn" => {
                            GenerationEndReason::Error(format!("anthropic stop_reason: {}", stop))
                        }
                        _ => GenerationEndReason::Normal,
                    };
                    events.push(NormalizedEvent::Finish(reason));
                }
                if let Some(u) = json.get("usage") {
                    self.output_tokens = u
                        .get("output_tokens")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0) as i32;
                }
            }
            "message_stop" => {
                events.push(NormalizedEvent::Usage(Box::new(StreamUsage {
                    prompt_tokens: self.input_tokens,
                    generated_tokens: self.output_tokens,
                    tokens_per_second: 0.0,
                    prefill_tokens_per_second: 0.0,
                    prompt_eval_time_ms: 0.0,
                    eval_time_ms: 0.0,
                    total_time_ms: 0.0,
                })));
                events.push(NormalizedEvent::Finish(GenerationEndReason::Normal));
            }
            "error" => {
                let msg = json
                    .pointer("/error/message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("anthropic stream error")
                    .to_string();
                events.push(NormalizedEvent::Error(msg));
            }
            _ => {}
        }
        events
    }
}

// ---------- Non-streaming + model listing ----------

/// Simple non-streaming completion for auxiliary calls.
pub async fn simple_completion(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    model_id: &str,
    system: &str,
    user: &str,
    max_tokens: i32,
) -> Result<String> {
    let body = json!({
        "model": model_id,
        "max_tokens": max_tokens.max(256),
        "system": system,
        "messages": [{"role": "user", "content": [{"type": "text", "text": user}]}],
        "stream": false
    });
    let req = client
        .post(messages_url(base_url))
        .header("Content-Type", "application/json")
        .header("x-api-key", api_key)
        .header("anthropic-version", ANTHROPIC_VERSION);
    let resp = req
        .json(&body)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("request failed: {}", e))?;
    let status = resp.status();
    let text = crate::web::read_body_capped(resp, 4 * 1024 * 1024)
        .await
        .unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow::anyhow!(
            "{} — {}",
            super::client::status_hint(status.as_u16()),
            &text[..text.len().min(400)]
        ));
    }
    let json: Value = serde_json::from_str(&text)
        .map_err(|e| anyhow::anyhow!("invalid JSON response: {}", e))?;
    // content is an array of blocks; concatenate text blocks.
    let mut out = String::new();
    if let Some(blocks) = json.get("content").and_then(|c| c.as_array()) {
        for b in blocks {
            if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                if let Some(t) = b.get("text").and_then(|t| t.as_str()) {
                    out.push_str(t);
                }
            }
        }
    }
    Ok(out)
}

/// GET {base}/v1/models with pagination (single page of 1000 is enough
/// for the picker; Anthropic catalogs are small).
pub async fn list_models(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<(String, Value)>> {
    let resp = client
        .get(format!("{}?limit=1000", models_url(base_url)))
        .header("x-api-key", api_key)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("models request failed: {}", e))?;
    let status = resp.status();
    let text = crate::web::read_body_capped(resp, 4 * 1024 * 1024)
        .await
        .unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow::anyhow!(
            "{} — {}",
            super::client::status_hint(status.as_u16()),
            &text[..text.len().min(300)]
        ));
    }
    let json: Value = serde_json::from_str(&text)
        .map_err(|e| anyhow::anyhow!("invalid models JSON: {}", e))?;
    let mut out = Vec::new();
    if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
        for m in data {
            if let Some(id) = m.get("id").and_then(|v| v.as_str()) {
                out.push((id.to_string(), m.clone()));
            }
        }
    }
    Ok(out)
}

/// Capability heuristics for Claude models (the /v1/models endpoint does
/// not advertise context or modalities).
pub fn capabilities_for(model_id: &str) -> ApiModelCapabilities {
    let mut caps = ApiModelCapabilities::default();
    let m = model_id.to_lowercase();

    caps.context_length = if m.contains("claude") {
        // Claude 4.x / 3.7+: 200k standard (1M beta on some).
        Some(200_000)
    } else {
        None
    };
    caps.max_output_tokens = Some(64_000);

    caps.vision = if [
        "claude-3", "claude-sonnet-4", "claude-opus-4", "claude-haiku-4",
        "claude-instant", "claude-2",
    ]
    .iter()
    .any(|f| m.contains(f))
    {
        CapabilityStatus::Supported
    } else {
        CapabilityStatus::Unknown
    };

    caps.thinking = if [
        "claude-3-7", "claude-sonnet-4", "claude-opus-4", "claude-haiku-4",
        "thinking",
    ]
    .iter()
    .any(|f| m.contains(f))
    {
        CapabilityStatus::Supported
    } else {
        CapabilityStatus::Unsupported
    };

    caps.tools = CapabilityStatus::Supported;
    caps
}

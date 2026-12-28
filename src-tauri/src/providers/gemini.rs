//! Google Gemini protocol: POST {base}/models/{model}:streamGenerateContent
//! with `alt=sse`. Handles contents/parts translation (roles are
//! user/model, tool calls are functionCall parts, tool results are
//! functionResponse parts) and thought parts for thinking models.

use anyhow::Result;
use serde_json::{json, Value};
use std::collections::HashMap;

use super::stream::{NormalizedEvent, StreamUsage};
use super::types::ApiModelCapabilities;
use crate::core::{CapabilityStatus, GenerationEndReason};

/// Streaming endpoint for a model. `model_id` may be "gemini-2.0-flash"
/// or the fully-qualified "models/gemini-2.0-flash".
pub fn stream_url(base_url: &str, model_id: &str) -> String {
    let model = model_id
        .strip_prefix("models/")
        .unwrap_or(model_id);
    format!(
        "{}/models/{}:streamGenerateContent?alt=sse",
        base_url.trim_end_matches('/'),
        model
    )
}

pub fn generate_url(base_url: &str, model_id: &str) -> String {
    let model = model_id
        .strip_prefix("models/")
        .unwrap_or(model_id);
    format!(
        "{}/models/{}:generateContent",
        base_url.trim_end_matches('/'),
        model
    )
}

pub fn models_url(base_url: &str) -> String {
    format!("{}/models", base_url.trim_end_matches('/'))
}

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

/// Build Gemini contents + systemInstruction from internal messages.
/// Returns (system_text, contents).
pub fn translate_messages(messages: &[Value], continuation: bool) -> (String, Vec<Value>) {
    let mut system_parts: Vec<String> = Vec::new();
    let mut contents: Vec<Value> = Vec::new();
    // tool_call_id -> function name, learned from assistant tool_calls.
    let mut call_names: HashMap<String, String> = HashMap::new();

    for msg in messages {
        let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");
        match role {
            "system" | "developer" => {
                let text = text_of_content(msg.get("content").unwrap_or(&Value::Null));
                if !text.is_empty() {
                    system_parts.push(text);
                }
            }
            "user" => {
                let mut parts: Vec<Value> = Vec::new();
                match msg.get("content") {
                    Some(Value::String(s)) => {
                        if !s.is_empty() {
                            parts.push(json!({"text": s}));
                        }
                    }
                    Some(Value::Array(arr)) => {
                        for part in arr {
                            match part.get("type").and_then(|t| t.as_str()) {
                                Some("text") => {
                                    if let Some(t) =
                                        part.get("text").and_then(|t| t.as_str())
                                    {
                                        if !t.is_empty() {
                                            parts.push(json!({"text": t}));
                                        }
                                    }
                                }
                                Some("image_url") => {
                                    let url = part
                                        .pointer("/image_url/url")
                                        .and_then(|u| u.as_str())
                                        .unwrap_or("");
                                    if let Some((mime, data)) = parse_data_image_url(url) {
                                        parts.push(json!({
                                            "inlineData": {"mimeType": mime, "data": data}
                                        }));
                                    }
                                    // http(s) image URLs cannot be inlined;
                                    // Gemini has no URL image source — skipped.
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                if parts.is_empty() {
                    parts.push(json!({"text": " "}));
                }
                push_content(&mut contents, "user", parts);
            }
            "assistant" => {
                let mut parts: Vec<Value> = Vec::new();
                let text = text_of_content(msg.get("content").unwrap_or(&Value::Null));
                if !text.is_empty() {
                    parts.push(json!({"text": text}));
                }
                if let Some(tcs) = msg.get("tool_calls").and_then(|t| t.as_array()) {
                    for tc in tcs {
                        let id = tc.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let name = tc
                            .pointer("/function/name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        if !id.is_empty() && !name.is_empty() {
                            call_names.insert(id.to_string(), name.to_string());
                        }
                        let args_str = tc
                            .pointer("/function/arguments")
                            .and_then(|v| v.as_str())
                            .unwrap_or("{}");
                        let args: Value =
                            serde_json::from_str(args_str).unwrap_or_else(|_| json!({}));
                        parts.push(json!({
                            "functionCall": {"name": name, "args": args}
                        }));
                    }
                }
                if parts.is_empty() {
                    parts.push(json!({"text": " "}));
                }
                push_content(&mut contents, "model", parts);
            }
            "tool" => {
                let tool_call_id = msg
                    .get("tool_call_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let name = call_names
                    .get(tool_call_id)
                    .cloned()
                    .unwrap_or_else(|| "tool_result".to_string());
                let raw_content = msg.get("content").unwrap_or(&Value::Null);
                let content = text_of_content(raw_content);
                let mut parts = vec![json!({
                    "functionResponse": {
                        "name": name,
                        "response": {"result": content}
                    }
                })];
                // Multimodal tool results (capture_screen): Gemini cannot
                // inline images inside functionResponse, but the user turn
                // accepts inlineData parts alongside it.
                if let Value::Array(arr) = raw_content {
                    for part in arr {
                        if part.get("type").and_then(|t| t.as_str()) == Some("image_url") {
                            let url = part
                                .pointer("/image_url/url")
                                .and_then(|u| u.as_str())
                                .unwrap_or("");
                            if let Some((mime, data)) = parse_data_image_url(url) {
                                parts.push(json!({
                                    "inlineData": {"mimeType": mime, "data": data}
                                }));
                            }
                        }
                    }
                }
                // Gemini wants the functionResponse in a user turn.
                push_content(&mut contents, "user", parts);
            }
            _ => {}
        }
    }

    if continuation {
        push_content(
            &mut contents,
            "user",
            vec![json!({"text": "Continue your previous response exactly where it was cut off. Do not repeat any text already written."})],
        );
    }

    // First turn must be user.
    if contents
        .first()
        .and_then(|c| c.get("role"))
        .and_then(|r| r.as_str())
        != Some("user")
    {
        contents.insert(
            0,
            json!({"role": "user", "parts": [{"text": " "}]}),
        );
    }

    (system_parts.join("\n\n"), contents)
}

/// Append parts to the last content if the role matches (Gemini wants
/// alternating roles), else push a new content entry.
fn push_content(contents: &mut Vec<Value>, role: &str, parts: Vec<Value>) {
    if let Some(last) = contents.last_mut() {
        if last.get("role").and_then(|r| r.as_str()) == Some(role) {
            if let Some(arr) = last.get_mut("parts").and_then(|p| p.as_array_mut()) {
                arr.extend(parts);
                return;
            }
        }
    }
    contents.push(json!({"role": role, "parts": parts}));
}

/// Convert OpenAI-shaped tool JSON to Gemini functionDeclarations.
pub fn translate_tools(tools_json: &[Value]) -> Vec<Value> {
    tools_json
        .iter()
        .filter_map(|t| {
            let f = t.get("function")?;
            Some(json!({
                "name": f.get("name")?,
                "description": f.get("description").cloned().unwrap_or(json!("")),
                "parameters": f.get("parameters").cloned().unwrap_or(json!({"type":"object"}))
            }))
        })
        .collect()
}

fn is_thinking_model(model_id: &str) -> bool {
    let m = model_id.to_lowercase();
    m.contains("gemini-2.5") || m.contains("gemini-3") || m.contains("gemini-2.0-flash-thinking")
}

/// Thinking budget in tokens (Gemini 2.5 range: 128–32768).
fn thinking_budget(effort: &str, _model_id: &str) -> i64 {
    match effort {
        "low" | "minimal" => 1024,
        "medium" => 8192,
        "high" => 16384,
        "xhigh" => 24576,
        _ => 8192,
    }
    .clamp(128, 32768)
}

/// Gemini 3+ replaced `thinkingBudget` with discrete `thinkingLevel`
/// values — and `thinkingBudget` now returns 400 on Gemini 4 and can
/// 400 intermittently on Gemini 3. Returns the level to send, or None
/// for "let the model pick dynamically" (the Gemini 3 default).
fn thinking_level_for(model_id: &str, effort: &str, enable_thinking: bool) -> Option<&'static str> {
    let m = model_id.to_lowercase();
    if !(m.contains("gemini-3") || m.contains("gemini-4")) {
        return None; // caller uses thinkingBudget for 2.5 and earlier
    }
    if !enable_thinking {
        // MINIMAL is not supported on Gemini 3 Pro / Gemini 4 — LOW is
        // the closest broadly-supported "barely think" tier.
        return Some("LOW");
    }
    match effort {
        "low" | "minimal" => Some("LOW"),
        "medium" => Some("MEDIUM"),
        "high" | "xhigh" => Some("HIGH"),
        _ => None, // auto: dynamic thinking (provider default)
    }
}

/// Build the generateContent request body.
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
    let (system, contents) = translate_messages(messages, continuation);

    let tools_attached = !tools_json.is_empty() || forced_tool_call;
    let effective_temperature = if tools_attached {
        params.temperature.min(0.3)
    } else {
        params.temperature
    };
    let mut generation_config = json!({
        "temperature": effective_temperature,
        "topP": params.top_p,
        "candidateCount": 1,
    });
    if params.top_k > 0 {
        generation_config["topK"] = json!(params.top_k);
    }
    let max_out = if params.max_tokens > 0 {
        params.max_tokens as i64
    } else {
        (effective_ctx as i64 / 4).clamp(1024, 65536)
    };
    generation_config["maxOutputTokens"] = json!(max_out);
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
            generation_config["stopSequences"] = json!(stops_vec);
        }
    }

    // Thinking config: Gemini 3+ uses thinkingLevel (thinkingBudget is
    // deprecated and errors on Gemini 4); 2.5 and earlier use
    // thinkingBudget.
    if is_thinking_model(model_id) {
        let is_gemini3plus = {
            let m = model_id.to_lowercase();
            m.contains("gemini-3") || m.contains("gemini-4")
        };
        if is_gemini3plus {
            let mut tc = json!({ "includeThoughts": enable_thinking });
            if let Some(level) = thinking_level_for(model_id, &params.reasoning_effort, enable_thinking) {
                tc["thinkingLevel"] = json!(level);
            }
            generation_config["thinkingConfig"] = tc;
        } else if enable_thinking {
            generation_config["thinkingConfig"] = json!({
                "thinkingBudget": thinking_budget(&params.reasoning_effort, model_id),
                "includeThoughts": true
            });
        } else {
            // 0 disables thinking on flash; pro models require >=128.
            let budget = if model_id.to_lowercase().contains("pro") { 128 } else { 0 };
            generation_config["thinkingConfig"] = json!({
                "thinkingBudget": budget,
                "includeThoughts": false
            });
        }
    }

    let mut body = json!({
        "contents": contents,
        "generationConfig": generation_config,
    });
    let system = system.trim();
    if !system.is_empty() {
        body["systemInstruction"] = json!({"parts": [{"text": system}]});
    }

    let tools = translate_tools(tools_json);
    if !tools.is_empty() {
        body["tools"] = json!([{"functionDeclarations": tools}]);
        body["toolConfig"] = json!({
            "functionCallingConfig": {
                "mode": if forced_tool_call { "ANY" } else { "AUTO" }
            }
        });
    }

    body
}

// ---------- Streaming decoder ----------

/// Per-request state: assigns stable ids to functionCall parts (Gemini
/// does not provide call ids) and tracks usage.
#[derive(Default)]
pub struct GeminiDecoder {
    call_counter: i32,
    prompt_tokens: i32,
    generated_tokens: i32,
}

impl GeminiDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn decode(&mut self, data: &str) -> Vec<NormalizedEvent> {
        let json: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };
        let mut events = Vec::new();

        // Usage metadata (present on the last chunk and sometimes every chunk).
        if let Some(u) = json.get("usageMetadata") {
            self.prompt_tokens = u
                .get("promptTokenCount")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;
            self.generated_tokens = u
                .get("candidatesTokenCount")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32
                + u.get("thoughtsTokenCount")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32;
            events.push(NormalizedEvent::Usage(Box::new(StreamUsage {
                prompt_tokens: self.prompt_tokens,
                generated_tokens: self.generated_tokens,
                tokens_per_second: 0.0,
                prefill_tokens_per_second: 0.0,
                prompt_eval_time_ms: 0.0,
                eval_time_ms: 0.0,
                total_time_ms: 0.0,
            })));
        }

        if let Some(candidates) = json.get("candidates").and_then(|c| c.as_array()) {
            for cand in candidates {
                if let Some(content) = cand.get("content") {
                    if let Some(parts) = content.get("parts").and_then(|p| p.as_array()) {
                        for part in parts {
                            // Thought parts carry {"thought": true, "text": ...}
                            let is_thought = part
                                .get("thought")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false);
                            if let Some(text) = part.get("text").and_then(|v| v.as_str()) {
                                if !text.is_empty() {
                                    if is_thought {
                                        events.push(NormalizedEvent::Reasoning(
                                            text.to_string(),
                                        ));
                                    } else {
                                        events.push(NormalizedEvent::Content(
                                            text.to_string(),
                                        ));
                                    }
                                }
                            }
                            if let Some(fc) = part.get("functionCall") {
                                let name = fc
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let args = fc.get("args").cloned().unwrap_or(json!({}));
                                self.call_counter += 1;
                                let id = format!("call_{}", self.call_counter);
                                events.push(NormalizedEvent::ToolCallDelta {
                                    index: self.call_counter,
                                    id: Some(id),
                                    name: Some(name),
                                    args_delta: Some(
                                        serde_json::to_string(&args).unwrap_or_default(),
                                    ),
                                });
                            }
                        }
                    }
                }
                if let Some(finish) = cand.get("finishReason").and_then(|v| v.as_str()) {
                    let reason = match finish {
                        "STOP" => GenerationEndReason::Normal,
                        "MAX_TOKENS" => GenerationEndReason::MaxTokens,
                        "SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT"
                        | "SPII" | "OTHER" => {
                            GenerationEndReason::Error(format!("gemini finishReason: {}", finish))
                        }
                        _ => GenerationEndReason::Normal,
                    };
                    events.push(NormalizedEvent::Finish(reason));
                }
            }
        }
        events
    }
}

// ---------- Non-streaming + model listing ----------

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
        "systemInstruction": {"parts": [{"text": system}]},
        "contents": [{"role": "user", "parts": [{"text": user}]}],
        "generationConfig": {"maxOutputTokens": max_tokens.max(256)}
    });
    let resp = client
        .post(generate_url(base_url, model_id))
        .header("Content-Type", "application/json")
        .header("x-goog-api-key", api_key)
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
    let mut out = String::new();
    if let Some(parts) = json
        .pointer("/candidates/0/content/parts")
        .and_then(|p| p.as_array())
    {
        for p in parts {
            if let Some(t) = p.get("text").and_then(|t| t.as_str()) {
                out.push_str(t);
            }
        }
    }
    Ok(out)
}

/// GET {base}/models — returns (model_id_without_prefix, raw_metadata).
pub async fn list_models(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<(String, Value)>> {
    let resp = client
        .get(models_url(base_url))
        .header("x-goog-api-key", api_key)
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
    if let Some(models) = json.get("models").and_then(|m| m.as_array()) {
        for m in models {
            let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
            // Only chat-capable models.
            let methods = m
                .get("supportedGenerationMethods")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if !methods.iter().any(|x| *x == "generateContent") {
                continue;
            }
            // Store the bare id; stream_url re-adds the models/ prefix.
            let bare = name.strip_prefix("models/").unwrap_or(name).to_string();
            out.push((bare, m.clone()));
        }
    }
    Ok(out)
}

/// Capability heuristics from the /models metadata (inputTokenLimit,
/// supportedGenerationMethods) plus family knowledge.
pub fn capabilities_for(model_id: &str, raw: &Value) -> ApiModelCapabilities {
    let mut caps = ApiModelCapabilities::default();
    let m = model_id.to_lowercase();

    caps.context_length = raw
        .get("inputTokenLimit")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize);
    caps.max_output_tokens = raw
        .get("outputTokenLimit")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize);

    // Embeddings and TTS cannot serve chat completions.
    caps.non_chat = m.contains("embedding") || m.contains("tts");

    // All current Gemini chat models are natively multimodal except the
    // explicit text/embedding/tts families.
    let text_only = caps.non_chat
        || (m.contains("image") && !m.contains("flash") && !m.contains("pro"));
    caps.vision = if text_only {
        CapabilityStatus::Unsupported
    } else {
        CapabilityStatus::Supported
    };

    caps.thinking = if is_thinking_model(model_id) {
        CapabilityStatus::Supported
    } else {
        CapabilityStatus::Unsupported
    };

    caps.tools = CapabilityStatus::Supported;
    caps
}

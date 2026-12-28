//! OpenAI-compatible protocol: POST {base}/chat/completions with SSE
//! `data:` chunks. Covers OpenAI, OpenRouter, Mistral, DeepSeek, Groq,
//! Cerebras, Together, xAI, NVIDIA NIM and custom endpoints.
//!
//! Message history arrives in Auralyne's internal OpenAI-ish shape; this
//! module strips fields providers would reject (reasoning_content,
//! llama.cpp-only flags never reach here) and maps sampling params to the
//! subset the OpenAI chat API actually accepts.

use anyhow::Result;
use serde_json::{json, Value};

use super::stream::{NormalizedEvent, StreamUsage};
use super::types::ApiModelCapabilities;
use crate::core::{CapabilityStatus, GenerationEndReason};

/// Chat completions endpoint for a base URL.
pub fn chat_url(base_url: &str) -> String {
    format!("{}/chat/completions", base_url.trim_end_matches('/'))
}

/// Model catalog endpoint.
pub fn models_url(base_url: &str) -> String {
    format!("{}/models", base_url.trim_end_matches('/'))
}

/// Whether this model id belongs to a family that requires
/// `max_completion_tokens` instead of `max_tokens` (o-series, gpt-5*).
fn uses_max_completion_tokens(model_id: &str) -> bool {
    let m = model_id.to_lowercase();
    m.starts_with("o1")
        || m.starts_with("o3")
        || m.starts_with("o4")
        || m.contains("gpt-5")
        || m.contains("gpt-oss")
}

/// Whether the model family exposes a reasoning-effort knob.
fn is_reasoning_model(model_id: &str) -> bool {
    let m = model_id.to_lowercase();
    m.starts_with("o1")
        || m.starts_with("o3")
        || m.starts_with("o4")
        || m.contains("gpt-5")
        || m.contains("gpt-oss")
        || m.contains("deepseek-r")
        || m.contains("deepseek-reasoner")
        || m.contains("magistral")
        || m.contains("reasoning")
        || m.contains("r1")
}

/// Map Auralyne's reasoning effort vocabulary onto OpenAI's
/// minimal/low/medium/high scale. Returns None when the provider should
/// receive no effort field at all.
pub fn reasoning_effort_for(
    model_id: &str,
    enable_thinking: bool,
    effort: &str,
) -> Option<String> {
    if !is_reasoning_model(model_id) {
        return None;
    }
    let m = model_id.to_lowercase();
    if !enable_thinking {
        // gpt-5 accepts "minimal"; o-series cannot disable reasoning so we
        // simply don't send the field (provider default applies).
        if m.contains("gpt-5") {
            return Some("minimal".to_string());
        }
        return None;
    }
    let mapped = match effort {
        "low" | "minimal" => "low",
        "medium" => "medium",
        "high" => "high",
        "xhigh" => "high", // OpenAI caps at high
        "" | "auto" => "medium",
        _ => "medium",
    };
    Some(mapped.to_string())
}

/// Translate internal messages into OpenAI chat format.
///
/// - `reasoning_content` / `reasoning` fields on assistant messages are
///   stripped: providers do not accept reasoning back and strict endpoints
///   reject unknown fields.
/// - Image parts keep their `image_url` shape (already OpenAI-native).
/// - When `continuation` is set, a synthetic user nudge is appended so the
///   model resumes instead of repeating (API providers have no
///   continue_final_message equivalent).
pub fn translate_messages(
    messages: &[Value],
    continuation: bool,
) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(messages.len() + 1);
    for msg in messages {
        let mut m = msg.clone();
        if let Some(obj) = m.as_object_mut() {
            obj.remove("reasoning_content");
            obj.remove("reasoning");
            // llama.cpp-only flags must never reach a remote provider.
            obj.remove("continue_final_message");
            obj.remove("add_generation_prompt");
        }
        // OpenAI tool messages accept only text content parts — image_url
        // parts (capture_screen results) would 400 the whole request.
        // Keep the text parts, drop the images.
        if m.get("role").and_then(|r| r.as_str()) == Some("tool") {
            if let Some(Value::Array(parts)) = m.get("content") {
                let text_parts: Vec<Value> = parts
                    .iter()
                    .filter(|p| p.get("type").and_then(|t| t.as_str()) == Some("text"))
                    .cloned()
                    .collect();
                m["content"] = if text_parts.is_empty() {
                    Value::String(String::new())
                } else if text_parts.len() == 1 {
                    text_parts[0]["text"].clone()
                } else {
                    Value::Array(text_parts)
                };
            }
        }
        // Drop effectively-empty assistant turns (cancelled generations,
        // reasoning-only turns whose reasoning was just stripped): strict
        // providers 400 on content-less messages, and they carry no signal
        // for the model anyway. Messages with tool_calls are kept — the
        // calls are the content.
        if m.get("role").and_then(|r| r.as_str()) == Some("assistant") {
            let has_tool_calls = m
                .get("tool_calls")
                .and_then(|t| t.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            let content_empty = match m.get("content") {
                None | Some(Value::Null) => true,
                Some(Value::String(s)) => s.trim().is_empty(),
                Some(Value::Array(a)) => a.is_empty(),
                _ => false,
            };
            if content_empty && !has_tool_calls {
                continue;
            }
        }
        out.push(m);
    }
    if continuation {
        out.push(json!({
            "role": "user",
            "content": "Continue your previous response exactly where it was cut off. Do not repeat any text already written."
        }));
    }
    out
}

/// Build the chat-completions request body.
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
    let translated = translate_messages(messages, continuation);

    let mut body = json!({
        "model": model_id,
        "messages": translated,
        "stream": true,
        "stream_options": { "include_usage": true },
    });

    // Sampling: only params the OpenAI chat API understands. Tool-capable
    // turns get a deterministic cap; plain chat keeps the user setting.
    let tools_attached = !tools_json.is_empty() || forced_tool_call;
    let effective_temperature = if tools_attached {
        params.temperature.min(0.3)
    } else {
        params.temperature
    };
    body["temperature"] = json!(effective_temperature);
    body["top_p"] = json!(params.top_p);
    if params.presence_penalty != 0.0 {
        body["presence_penalty"] = json!(params.presence_penalty);
    }
    if params.seed >= 0 {
        body["seed"] = json!(params.seed);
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
            body["stop"] = json!(stops_vec);
        }
    }

    // max_tokens: user cap when set, else bounded by context headroom.
    // o-series / gpt-5 require max_completion_tokens.
    let max_key = if uses_max_completion_tokens(model_id) {
        "max_completion_tokens"
    } else {
        "max_tokens"
    };
    let mut gen_budget: i64 = if params.max_tokens > 0 {
        params.max_tokens as i64
    } else {
        // No user cap: give the model room but stay inside the context
        // window estimate (prompt ~ 3/4 of ctx at most).
        (effective_ctx as i64 / 4).clamp(1024, 16384)
    };
    if gen_budget > 0 {
        body[max_key] = json!(gen_budget);
    } else {
        gen_budget = 0;
    }
    let _ = gen_budget;

    // Tools in native OpenAI shape (already produced by
    // serialize_tool_definitions).
    if !tools_json.is_empty() {
        body["tools"] = json!(tools_json);
        if forced_tool_call {
            body["tool_choice"] = json!("required");
        }
    }

    // Reasoning effort for supported families.
    if let Some(effort) = reasoning_effort_for(model_id, enable_thinking, &params.reasoning_effort) {
        body["reasoning_effort"] = json!(effort);
    }

    body
}

/// Decode one SSE `data:` payload into normalized events.
pub fn decode_chunk(payload: &str) -> Vec<NormalizedEvent> {
    let json: Value = match serde_json::from_str(payload) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let mut events = Vec::new();

    // Provider-level error payloads (OpenRouter, some gateways).
    if let Some(err) = json.get("error") {
        let msg = err
            .get("message")
            .and_then(|m| m.as_str())
            .or_else(|| err.as_str())
            .unwrap_or("provider error")
            .to_string();
        events.push(NormalizedEvent::Error(msg));
        return events;
    }

    // Usage block (arrives on the final chunk when include_usage is set,
    // or on every chunk for some providers).
    if let Some(usage) = json.get("usage") {
        let prompt = usage.get("prompt_tokens").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let completion = usage
            .get("completion_tokens")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32;
        let tps = usage
            .get("completion_tokens_details")
            .and_then(|d| d.get("reasoning_tokens"))
            .map(|_| 0.0)
            .unwrap_or(0.0);
        let _ = tps;
        // tokens_per_second is not reported by OpenAI; estimate later.
        events.push(NormalizedEvent::Usage(Box::new(StreamUsage {
            prompt_tokens: prompt,
            generated_tokens: completion,
            tokens_per_second: 0.0,
            prefill_tokens_per_second: 0.0,
            prompt_eval_time_ms: 0.0,
            eval_time_ms: 0.0,
            total_time_ms: 0.0,
        })));
    }

    if let Some(choices) = json.get("choices").and_then(|c| c.as_array()) {
        for choice in choices {
            if let Some(delta) = choice.get("delta") {
                // Reasoning: providers use reasoning_content (DeepSeek),
                // reasoning (OpenRouter), or reasoning_details summaries.
                // OpenRouter sends `reasoning` AND `reasoning_details[].text`
                // carrying the SAME deltas — take the first non-empty source
                // only, otherwise every thought would stream twice.
                let mut reasoning_hit = false;
                for key in ["reasoning_content", "reasoning"] {
                    if let Some(r) = delta.get(key).and_then(|v| v.as_str()) {
                        if !r.is_empty() {
                            events.push(NormalizedEvent::Reasoning(r.to_string()));
                            reasoning_hit = true;
                            break;
                        }
                    }
                }
                if !reasoning_hit {
                    if let Some(details) = delta.get("reasoning_details").and_then(|d| d.as_array()) {
                        for d in details {
                            if let Some(t) = d.get("text").and_then(|v| v.as_str()) {
                                if !t.is_empty() {
                                    events.push(NormalizedEvent::Reasoning(t.to_string()));
                                }
                            }
                        }
                    }
                }
                if let Some(content) = delta.get("content").and_then(|v| v.as_str()) {
                    if !content.is_empty() {
                        events.push(NormalizedEvent::Content(content.to_string()));
                    }
                }
                if let Some(tcs) = delta.get("tool_calls").and_then(|t| t.as_array()) {
                    for (i, tc) in tcs.iter().enumerate() {
                        let index = tc
                            .get("index")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(i as i64) as i32;
                        let id = tc.get("id").and_then(|v| v.as_str()).map(String::from);
                        let function = tc.get("function");
                        let name = function
                            .and_then(|f| f.get("name"))
                            .and_then(|v| v.as_str())
                            .map(String::from);
                        // `arguments` is a string per spec, but some
                        // OpenAI-compatible providers emit a JSON object —
                        // serialize it instead of dropping the args.
                        let args_delta = function
                            .and_then(|f| f.get("arguments"))
                            .and_then(|v| match v {
                                Value::String(s) => Some(s.clone()),
                                Value::Null => None,
                                other => serde_json::to_string(other).ok(),
                            });
                        if id.is_some() || name.is_some() || args_delta.is_some() {
                            events.push(NormalizedEvent::ToolCallDelta {
                                index,
                                id,
                                name,
                                args_delta,
                            });
                        }
                    }
                }
            }
            if let Some(finish) = choice.get("finish_reason").and_then(|f| f.as_str()) {
                let reason = match finish {
                    "stop" => GenerationEndReason::StopSequence,
                    "length" | "max_tokens" => GenerationEndReason::MaxTokens,
                    "tool_calls" | "function_call" => GenerationEndReason::ToolCall,
                    "content_filter" => {
                        GenerationEndReason::Error("content_filter".to_string())
                    }
                    _ => GenerationEndReason::Normal,
                };
                events.push(NormalizedEvent::Finish(reason));
            }
        }
    }
    events
}

/// Parse a non-streaming chat completion (used by auxiliary calls like
/// title generation and connection tests that need a tiny completion).
pub async fn simple_completion(
    client: &reqwest::Client,
    url: &str,
    api_key: &str,
    body: &Value,
    extra_headers: &[(String, String)],
) -> Result<String> {
    let mut req = client
        .post(url)
        .header("Content-Type", "application/json");
    for (k, v) in extra_headers {
        req = req.header(k.as_str(), v.as_str());
    }
    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", api_key));
    }
    let resp = req
        .json(body)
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
            truncate(&text, 400)
        ));
    }
    let json: Value = serde_json::from_str(&text)
        .map_err(|e| anyhow::anyhow!("invalid JSON response: {}", e))?;
    Ok(json
        .pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .to_string())
}

/// List available models (GET {base}/models). Returns raw (id, metadata)
/// pairs; capability enrichment happens in the caller.
pub async fn list_models(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    extra_headers: &[(String, String)],
) -> Result<Vec<(String, Value)>> {
    let mut req = client.get(models_url(base_url));
    for (k, v) in extra_headers {
        req = req.header(k.as_str(), v.as_str());
    }
    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", api_key));
    }
    let resp = req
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
            truncate(&text, 300)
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

/// Enrich raw model entries with capabilities heuristics. Provider-reported
/// fields win; otherwise curated knowledge by model family.
pub fn capabilities_for(model_id: &str, raw: &Value) -> ApiModelCapabilities {
    let mut caps = ApiModelCapabilities::default();
    let m = model_id.to_lowercase();

    // Context length: OpenRouter reports context_length; OpenAI doesn't.
    caps.context_length = raw
        .get("context_length")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .or_else(|| raw.pointer("/top_provider/context_length").and_then(|v| v.as_u64()).map(|v| v as usize));
    caps.max_output_tokens = raw
        .get("top_provider")
        .and_then(|t| t.get("max_completion_tokens"))
        .and_then(|v| v.as_u64())
        .map(|v| v as usize);

    // Vision: OpenRouter architecture.input_modalities contains "image".
    let modalities_image = raw
        .pointer("/architecture/input_modalities")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().any(|x| x.as_str() == Some("image")))
        .unwrap_or(false);
    let supported_params = raw
        .get("supported_parameters")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let vision_family = [
        "gpt-4o", "gpt-4.1", "gpt-5", "chatgpt-4o", "o1", "o3", "o4",
        "claude-3", "claude-sonnet-4", "claude-opus-4", "claude-haiku-4",
        "gemini", "pixtral", "llava", "vision", "-vl", "vl-",
        "qwen-vl", "qwen2-vl", "qwen2.5-vl", "internvl", "minicpm-v",
        "grok-2-vision", "grok-4", "llama-4", "llama-3.2-11b",
        "llama-3.2-90b", "mistral-small-3", "magistral",
    ];
    caps.vision = if modalities_image
        || supported_params.iter().any(|p| *p == "image" || *p == "vision")
        || vision_family.iter().any(|f| m.contains(f))
    {
        CapabilityStatus::Supported
    } else if m.contains("embed") || m.contains("tts") || m.contains("whisper") || m.contains("moderation") {
        CapabilityStatus::Unsupported
    } else {
        CapabilityStatus::Unknown
    };

    // Thinking: reasoning families.
    let thinking_family = [
        "o1", "o3", "o4", "gpt-5", "gpt-oss", "deepseek-r", "deepseek-reasoner",
        "magistral", "r1", "qwq", "reasoning", "think",
    ];
    caps.thinking = if thinking_family.iter().any(|f| m.contains(f)) {
        CapabilityStatus::Supported
    } else {
        CapabilityStatus::Unsupported
    };

    // Non-chat endpoints: embeddings, speech, image/audio generation,
    // moderation, rerankers — they cannot serve chat completions.
    const NON_CHAT_FAMILIES: &[&str] = &[
        "embed", "tts", "whisper", "moderation", "dall-e", "imagen",
        "rerank", "guard", "lyria", "stable-diffusion", "sora", "veo",
        "flux", "music",
    ];
    caps.non_chat = NON_CHAT_FAMILIES.iter().any(|f| m.contains(f));

    // Tools: assume supported unless the model is obviously non-chat.
    caps.tools = if caps.non_chat {
        CapabilityStatus::Unsupported
    } else {
        CapabilityStatus::Supported
    };

    // Pricing: OpenRouter reports `pricing.prompt` / `pricing.completion`
    // as per-token USD strings ("0" = free). `:free` suffixed ids are
    // free regardless. Other OpenAI-compatible providers don't report
    // pricing → is_free stays None (treated as paid).
    let price_is_zero = |key: &str| -> Option<bool> {
        let v = raw.pointer(&format!("/pricing/{}", key))?;
        if let Some(s) = v.as_str() {
            s.parse::<f64>().ok().map(|p| p == 0.0)
        } else {
            v.as_f64().map(|p| p == 0.0)
        }
    };
    caps.is_free = if m.ends_with(":free") {
        Some(true)
    } else if raw.get("pricing").is_some() {
        match (price_is_zero("prompt"), price_is_zero("completion")) {
            (Some(true), Some(true)) => Some(true),
            (Some(_), Some(_)) => Some(false),
            _ => None, // pricing present but unparseable
        }
    } else {
        None
    };

    caps
}

fn truncate(s: &str, n: usize) -> String {
    if s.len() <= n {
        s.to_string()
    } else {
        let mut end = n;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &s[..end])
    }
}

use super::*;

/// Estimate token count for a string. ASCII runs ~4 chars/token; CJK,
/// emoji and other non-ASCII text tokenize near 1 token/char, so they
/// are counted separately instead of divided by 4 (which undercounted
/// them ~4x and could skip needed compaction).
pub(crate) fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    let mut ascii = 0usize;
    let mut non_ascii = 0usize;
    for c in text.chars() {
        if c.is_ascii() {
            ascii += 1;
        } else {
            non_ascii += 1;
        }
    }
    (ascii + 3) / 4 + non_ascii
}

/// Estimate total tokens in a message array
pub(crate) fn estimate_message_tokens(messages: &[serde_json::Value]) -> usize {
    let mut total = 0;
    for msg in messages {
        match msg.get("content") {
            Some(serde_json::Value::String(s)) => total += estimate_tokens(s),
            Some(serde_json::Value::Array(parts)) => {
                // Multimodal content: [{type:"text",text:...},
                // {type:"image_url",...}]. The base64 payload itself is not
                // tokenized as text, but each image costs roughly
                // (w*h)/750 tokens in llama.cpp's mmproj — ~1500 for a
                // typical screenshot, more for photos. Count text parts
                // exactly and a conservative flat cost per image so the
                // estimate never undercounts vision prompts.
                for part in parts {
                    match part.get("type").and_then(|t| t.as_str()) {
                        Some("text") => {
                            if let Some(t) = part.get("text").and_then(|t| t.as_str()) {
                                total += estimate_tokens(t);
                            }
                        }
                        Some("image_url") | Some("image") => total += 1600,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        if let Some(reasoning) = msg.get("reasoning_content").and_then(|r| r.as_str()) {
            total += estimate_tokens(reasoning);
        }
        if let Some(tool_calls) = msg.get("tool_calls").and_then(|t| t.as_array()) {
            for call in tool_calls {
                if let Some(id) = call.get("id").and_then(|v| v.as_str()) {
                    total += estimate_tokens(id) + 5;
                }
                if let Some(name) = call.pointer("/function/name").and_then(|v| v.as_str()) {
                    total += estimate_tokens(name) + 5;
                }
                if let Some(arguments) = call.pointer("/function/arguments") {
                    if let Some(arguments_str) = arguments.as_str() {
                        total += estimate_tokens(arguments_str);
                    } else if !arguments.is_null() {
                        total += estimate_tokens(&arguments.to_string());
                    }
                }
            }
        }
        if let Some(tool_call_id) = msg.get("tool_call_id").and_then(|v| v.as_str()) {
            total += estimate_tokens(tool_call_id) + 5;
        }
        if let Some(name) = msg.get("name").and_then(|v| v.as_str()) {
            total += estimate_tokens(name) + 5;
        }
        total += 10;
    }
    total
}

/// Build a request body for token counting (without sending to model)
pub(crate) fn build_token_count_request_body(messages: &[serde_json::Value]) -> serde_json::Value {
    serde_json::json!({
        "messages": messages,
        "stream": false
    })
}

/// Count tokens exactly via llama-server's chat input_tokens endpoint,
/// falling back to the local estimate when the server is unreachable.
/// `server_online` lets callers skip the HTTP attempt entirely when the
/// server is known to be stopped: llama-server lazy-starts inside
/// generate_stream, so context budgeting runs while it is still down, and
/// each dead request can stall for seconds (e.g. when a system proxy
/// intercepts localhost) before the model even begins loading.
pub(crate) async fn count_tokens_exact(
    engine: &crate::core::EngineGuard<'_>,
    messages: &[serde_json::Value],
    server_online: bool,
) -> usize {
    if !server_online {
        return estimate_message_tokens(messages);
    }
    let request_body = build_token_count_request_body(messages);
    match engine.count_chat_input_tokens(&request_body).await {
        Ok(tokens) => tokens,
        Err(e) => {
            println!(
                "[CONTEXT] Token count failed ({}), using estimate",
                e
            );
            estimate_message_tokens(messages)
        }
    }
}

/// Estimate the token cost of the tool definitions sent with the request,
/// using the same JSON shape as the generation call.
pub(crate) fn estimate_tools_tokens(
    engine: &crate::core::EngineGuard<'_>,
    operation_mode: &OperationMode,
    include_workspace_tools: bool,
) -> usize {
    let tools = engine.get_filtered_tools(operation_mode);
    let tools: Vec<crate::core::ToolDefinition> = if include_workspace_tools {
        tools
    } else {
        tools
            .into_iter()
            .filter(|t| !crate::core::WORKSPACE_TOOL_NAMES.contains(&t.name.as_str()))
            .collect()
    };
    // Use the same compaction-aware serialization as the request builder so
    // the budget math matches what is actually sent to the model.
    let (tools_json, _) = crate::core::serialize_tool_definitions(
        &tools,
        crate::core::tool_schema_budget_for_ctx(engine.effective_ctx()),
    );
    estimate_tokens(&serde_json::Value::Array(tools_json).to_string())
}

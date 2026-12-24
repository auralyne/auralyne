use super::*;

pub(crate) const AUTO_OPEN_MAX_URLS: usize = 5;
pub(crate) const AUTO_OPEN_MIN_USABLE_CHARS: usize = 200;
pub(crate) const AUTO_OPEN_CONTENT_CHARS: usize = 800;
pub(crate) const AUTO_OPEN_MAX_SECTIONS: usize = 12;

pub(crate) fn select_auto_open_urls(search_result: &str) -> Vec<String> {
    let parsed = match serde_json::from_str::<serde_json::Value>(search_result) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let query = parsed
        .get("query")
        .and_then(|q| q.as_str())
        .unwrap_or("")
        .to_lowercase();
    let terms: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| term.len() > 2)
        .take(8)
        .map(|term| term.to_string())
        .collect();

    let mut scored: Vec<(i64, String)> = Vec::new();
    if let Some(results) = parsed.get("results").and_then(|r| r.as_array()) {
        for (index, result) in results.iter().enumerate() {
            let url = result
                .get("url")
                .and_then(|u| u.as_str())
                .unwrap_or("")
                .to_string();
            if url.is_empty() {
                continue;
            }
            let position = result
                .get("position")
                .and_then(|p| p.as_i64())
                .unwrap_or(index as i64 + 1);
            let haystack = format!(
                "{} {} {} {}",
                result.get("title").and_then(|t| t.as_str()).unwrap_or(""),
                result.get("domain").and_then(|d| d.as_str()).unwrap_or(""),
                result
                    .get("description")
                    .and_then(|d| d.as_str())
                    .unwrap_or(""),
                url
            )
            .to_lowercase();
            let mut score = 100 - position.saturating_mul(5);
            for term in &terms {
                if haystack.contains(term) {
                    score += 10;
                }
            }
            scored.push((score, url));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen = std::collections::HashSet::new();
    scored
        .into_iter()
        .filter_map(|(_, url)| {
            if seen.insert(url.clone()) {
                Some(url)
            } else {
                None
            }
        })
        .take(AUTO_OPEN_MAX_URLS)
        .collect()
}

pub(crate) async fn prefetch_web_sources_from_search(
    search_result: &str,
    state: State<'_, AppState>,
    conv_id: i64,
    message_id: Option<i64>,
    window: &tauri::Window,
    chat_messages: &mut Vec<serde_json::Value>,
    max_tool_result_tokens: usize,
) -> bool {
    let urls = select_auto_open_urls(search_result);
    if urls.is_empty() {
        return false;
    }

    // The backend auto-opens the top search results on the model's behalf.
    // Persist and announce this implicit open_webpage call so it shows up in
    // the tool timeline like a regular tool call (live and after reload).
    let tool_started = std::time::Instant::now();
    let tool_call_id = format!("auto_web_{}", uuid::Uuid::new_v4());
    let arguments = serde_json::to_string(&serde_json::json!({ "urls": urls }))
        .unwrap_or_else(|_| "{}".to_string());
    let args_json: Option<serde_json::Value> = serde_json::from_str(&arguments).ok();
    let description = "Auto-opened web sources after search".to_string();

    if let Err(e) = state.db.as_ref().add_tool_call_simple(
        conv_id,
        message_id,
        &tool_call_id,
        "open_webpage",
        &description,
        args_json.as_ref(),
        "Running",
        None,
        None,
    ) {
        eprintln!(
            "[DB ERROR] Failed to save auto tool call {}: {}",
            tool_call_id, e
        );
    }
    // TaskFlow: the implicit open counts as plan work like any other call.
    let taskflow_step =
        crate::taskflow::tag_tool_call(state.db.as_ref(), conv_id, &tool_call_id);
    let _ = window.emit(
        "tool_call_detected",
        serde_json::json!({
            "id": tool_call_id,
            "tool_name": "open_webpage",
            "description": description,
            "arguments": args_json,
            "state": "Running",
            "conversation_id": conv_id,
            "taskflow_step": taskflow_step
        }),
    );

    let mut sources = Vec::new();
    let mut failed_attempts = Vec::new();
    for url in &urls {
        match crate::commands::web::open_webpage(vec![url.clone()], true, state.clone()).await {
            Ok(pages) => {
                for page in pages {
                    let usable = page.usable_chars >= AUTO_OPEN_MIN_USABLE_CHARS
                        && page.extraction_status != "empty";
                    if !usable {
                        continue;
                    }
                    let content_preview: String =
                        page.content.chars().take(AUTO_OPEN_CONTENT_CHARS).collect();
                    let sections_meta: Vec<serde_json::Value> = page
                        .sections
                        .iter()
                        .take(AUTO_OPEN_MAX_SECTIONS)
                        .map(|section| {
                            serde_json::json!({
                                "section_id": section.section_id,
                                "title": section.title,
                            })
                        })
                        .collect();
                    sources.push(serde_json::json!({
                        "url": page.url,
                        "document_id": page.document_id,
                        "title": page.title,
                        "author": page.author,
                        "published_date": page.published_date,
                        "modified_date": page.modified_date,
                        "extraction_status": page.extraction_status,
                        "quality_score": page.quality_score,
                        "usable_chars": page.usable_chars,
                        "warnings": page.warnings,
                        "sections": sections_meta,
                        "section_count": page.sections.len(),
                        "sections_truncated": page.sections.len() > AUTO_OPEN_MAX_SECTIONS,
                        "content_preview": content_preview,
                    }));
                }
            }
            Err(error) => {
                failed_attempts.push(serde_json::json!({
                    "url": url,
                    "error": error,
                }));
            }
        }
    }

    let has_sources = !sources.is_empty();
    let note = if has_sources {
        "Backend pre-opened the top DuckDuckGo results and extracted usable content. Cite only sources listed here or opened later with open_webpage."
    } else {
        "Backend pre-opened the top DuckDuckGo results but no usable source content was extracted. Do not treat snippets as read sources; state this limitation."
    };
    let payload = serde_json::json!({
        "auto_source_prefetch": true,
        "selected_urls": urls.clone(),
        "sources": sources,
        "failed_attempts": failed_attempts,
        "note": note,
    });
    let payload_text = serde_json::to_string_pretty(&payload)
        .unwrap_or_else(|_| "{\"auto_source_prefetch\":true}".to_string());
    let truncated = truncate_tool_result(&payload_text, max_tool_result_tokens);
    let tool_duration_ms = tool_started.elapsed().as_millis() as u64;

    if let Err(e) = state.db.as_ref().update_tool_call_state(
        &tool_call_id,
        "Completed",
        Some(&payload_text),
        None,
    ) {
        eprintln!(
            "[DB ERROR] Failed to update auto tool call {}: {}",
            tool_call_id, e
        );
    }
    let _ = window.emit(
        "tool_call_completed",
        serde_json::json!({
            "id": tool_call_id,
            "tool_name": "open_webpage",
            "result": payload_text,
            "duration_ms": tool_duration_ms,
            "is_error": false,
            "conversation_id": conv_id
        }),
    );

    chat_messages.push(serde_json::json!({
        "role": "assistant",
        "content": serde_json::Value::Null,
        "tool_calls": [{
            "id": tool_call_id,
            "type": "function",
            "function": {
                "name": "open_webpage",
                "arguments": arguments,
            }
        }]
    }));
    chat_messages.push(serde_json::json!({
        "role": "tool",
        "content": truncated,
        "tool_call_id": tool_call_id,
        "name": "open_webpage",
    }));

    has_sources
}

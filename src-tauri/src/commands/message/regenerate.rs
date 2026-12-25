use super::*;

/// Regenerate the last assistant response for a conversation.
///
/// Additive regenerate: nothing is deleted. The user prompt that produced
/// the last assistant answer is replayed through the normal `send_message`
/// pipeline as a NEW user message, and the previous answer (plus anything
/// after that prompt) is excluded from the model context via
/// `context_horizon_id` — the model answers fresh without seeing its own
/// previous take, while the old exchange stays visible in the UI and DB.
#[tauri::command]
pub async fn regenerate_message(
    conversation_id: i64,
    thinking_mode: bool,
    operation_mode: Option<String>,
    state: State<'_, AppState>,
    window: tauri::Window,
) -> Result<crate::core::LlamaResponse, String> {
    let messages = state
        .db
        .as_ref()
        .get_messages(conversation_id)
        .map_err(|e| e.to_string())?;

    // The prompt to replay is the last user message that precedes the last
    // assistant answer (tool results may sit between them).
    let last_assistant_pos = messages.iter().rposition(|m| m.role == "assistant");
    let last_user = match last_assistant_pos {
        Some(pos) => messages[..pos].iter().rev().find(|m| m.role == "user"),
        None => messages.iter().rev().find(|m| m.role == "user"),
    }
    .ok_or_else(|| "Nothing to regenerate: no user message found".to_string())?;

    let content = last_user.content.clone();
    let horizon = last_user.id;

    println!(
        "[REGENERATE] Replaying user message id={} ({} chars), context horizon id={} (previous answer hidden from model)",
        horizon,
        content.len(),
        horizon
    );

    // Force a random seed for the replay so the regenerated response actually
    // differs, even if the model settings pin a fixed seed.
    // seed = -1 tells llama.cpp to draw a fresh random seed per request.
    // The configured seed is restored once generation completes.
    // Routed through the engine so the override lands on whichever
    // backend (local or API) is active.
    let previous_seed = {
        let mut engine = state.engine_guard().await;
        let prev = engine.params().seed;
        engine.params_mut().seed = -1;
        prev
    };
    println!(
        "[REGENERATE] seed {} -> -1 (random) for replay",
        previous_seed
    );

    // `state` is moved into send_message below; keep a reference for the
    // seed restore afterwards.
    let app_state = state.inner();
    let result = send_message(
        Some(conversation_id),
        content,
        String::new(),
        0,
        0.0,
        0.0,
        thinking_mode,
        None,
        None, // paste_ids: recovered from the stored reference block instead
        operation_mode,
        Some(horizon),
        state,
        window,
    )
    .await;

    {
        let mut engine = app_state.engine_guard().await;
        engine.params_mut().seed = previous_seed;
    }

    result
}

pub(crate) fn clean_tool_result_artifacts(content: &str) -> String {
    let mut cleaned = content.to_string();

    // Remove large JSON arrays that look like tool results
    // Pattern: starts with [ { and contains "id":, "project_id":, etc.
    let lines: Vec<&str> = cleaned.lines().collect();
    let mut filtered_lines = Vec::new();
    let mut skip_line = false;

    for line in lines {
        let trimmed = line.trim();

        // Skip lines that are large JSON arrays (likely tool results)
        if trimmed.starts_with('[') && trimmed.contains("\"id\":") && trimmed.len() > 100 {
            skip_line = true;
            continue;
        }

        // If we're skipping, continue until we see a non-JSON line
        if skip_line {
            // Stop skipping if line doesn't look like JSON continuation
            if !trimmed.starts_with('{')
                && !trimmed.starts_with('[')
                && !trimmed.starts_with(']')
                && !trimmed.starts_with(',')
            {
                skip_line = false;
            } else {
                continue;
            }
        }

        filtered_lines.push(line);
    }

    cleaned = filtered_lines.join("\n");

    // Remove "Error reading file:" messages that are tool errors
    cleaned = cleaned.replace("Error reading file: File not found in project index", "");
    cleaned = cleaned.replace("Error reading file:", "");

    // Clean up excessive whitespace
    while cleaned.contains("\n\n\n") {
        cleaned = cleaned.replace("\n\n\n", "\n\n");
    }

    cleaned.trim().to_string()
}

#[tauri::command]
pub async fn save_assistant_message(
    conversation_id: i64,
    content: String,
    reasoning_content: Option<String>,
    state: State<'_, AppState>,
    window: tauri::Window,
) -> Result<(), String> {
    let id = state
        .db
        .as_ref()
        .add_message(
            conversation_id,
            "assistant",
            &content,
            reasoning_content.as_deref(),
        )
        .map_err(|e| e.to_string())?;
    let _ = window.emit(
        "assistant_message_saved",
        serde_json::json!({
            "conversation_id": conversation_id,
            "message_id": id,
        }),
    );
    Ok(())
}

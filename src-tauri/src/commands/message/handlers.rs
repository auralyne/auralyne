use super::*;

#[tauri::command]
pub async fn set_thinking_mode(enabled: bool, state: State<'_, AppState>) -> Result<(), String> {
    println!("[Thinking] Backend state updated: {}", enabled);
    // Store the thinking mode state in AppState for immediate access
    // This allows the backend to know the current thinking mode without waiting for a message
    *state.current_thinking_mode.lock().await = enabled;
    Ok(())
}

/// Set the reasoning effort (low/medium/high) sent to models whose chat
/// template supports `reasoning_effort` (gpt-oss harmony, deepseek-style).
/// Stored on the live LlamaClient params — same hot path as sampling
/// settings — and mirrored into current_params for the next model switch.
#[tauri::command]
pub async fn set_thinking_effort(
    effort: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let effort = match effort.as_str() {
        "auto" => String::new(), // "standard": let the template pick its default
        "low" | "medium" | "high" | "xhigh" => effort.to_string(),
        _ => "low".to_string(),
    };
    println!("[Thinking] Reasoning effort set to: {}", effort);
    {
        let mut engine = state.engine_guard().await;
        engine.params_mut().reasoning_effort = effort.clone();
    }
    let mut current_params = state.current_params.lock().await;
    current_params.reasoning_effort = effort;
    Ok(())
}

#[tauri::command]
pub async fn get_messages(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<crate::core::Message>, String> {
    state
        .db
        .as_ref()
        .get_messages(conversation_id)
        .map_err(|e| e.to_string())
}

/// Persist a thumbs up/down rating on a message.
/// rating: 1 = up, -1 = down, 0 = clear.
/// When message_id is None the rating targets the latest assistant message
/// of the conversation — used for live bubbles that don't know their DB id.
#[tauri::command]
pub async fn rate_message(
    conversation_id: i64,
    message_id: Option<i64>,
    rating: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.as_ref();
    let id = match message_id {
        Some(id) => id,
        None => db
            .last_assistant_message_id(conversation_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "No assistant message to rate".to_string())?,
    };
    db.rate_message(id, rating).map_err(|e| e.to_string())
}

/// Delete a single message (tool_calls cascade). Used by the per-message
/// delete action in the chat UI.
#[tauri::command]
pub async fn delete_message(
    message_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .delete_message(message_id)
        .map_err(|e| e.to_string())
}

/// Delete a message and all later messages in its conversation — the
/// "delete from here" action on user bubbles.
#[tauri::command]
pub async fn delete_messages_from(
    message_id: i64,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    state
        .db
        .as_ref()
        .delete_messages_from(message_id)
        .map_err(|e| e.to_string())
}

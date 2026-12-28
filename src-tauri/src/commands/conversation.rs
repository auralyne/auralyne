// Conversation commands - Tauri command handlers for conversation operations
use crate::core::AppState;
use tauri::State;

#[tauri::command]
pub async fn get_conversations(
    state: State<'_, AppState>,
) -> Result<Vec<crate::core::Conversation>, String> {
    state
        .db
        .as_ref()
        .get_conversations()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn create_conversation(
    title: String,
    model: String,
    state: State<'_, AppState>,
) -> Result<i64, String> {
    state
        .db
        .as_ref()
        .create_conversation(&title, &model)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_conversation(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<crate::core::Conversation, String> {
    state
        .db
        .as_ref()
        .get_conversation(conversation_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Conversation not found".to_string())
}

#[tauri::command]
pub async fn delete_conversation(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .delete_conversation(conversation_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_conversation_title(
    conversation_id: i64,
    title: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .update_conversation_title(conversation_id, &title)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_conversation_model(
    conversation_id: i64,
    model: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .update_conversation_model(conversation_id, &model)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn duplicate_conversation(
    conversation_id: i64,
    title: String,
    state: State<'_, AppState>,
) -> Result<i64, String> {
    state
        .db
        .as_ref()
        .duplicate_conversation(conversation_id, &title)
        .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
pub struct ConversationStats {
    pub messages: i64,
    pub runs: i64,
    pub prompt_tokens: i64,
    pub generated_tokens: i64,
}

#[tauri::command]
pub async fn get_conversation_stats(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<ConversationStats, String> {
    let db = state.db.as_ref();
    let conv = db
        .get_conversation(conversation_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Conversation not found".to_string())?;
    let (runs, prompt_tokens, generated_tokens) = db
        .conversation_token_stats(conversation_id)
        .map_err(|e| e.to_string())?;
    Ok(ConversationStats {
        messages: conv.message_count,
        runs,
        prompt_tokens,
        generated_tokens,
    })
}

#[tauri::command]
pub async fn set_conversation_pinned(
    conversation_id: i64,
    pinned: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .set_conversation_pinned(conversation_id, pinned)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_conversation_tools_enabled(
    conversation_id: i64,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .set_tools_enabled(conversation_id, enabled)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_all_conversations(
    state: State<'_, AppState>,
) -> Result<usize, String> {
    state
        .db
        .as_ref()
        .delete_all_conversations()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn purge_old_conversations(
    retention_days: i32,
    except_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    state
        .db
        .as_ref()
        .purge_old_conversations(retention_days, except_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn generate_conversation_title(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let messages = state
        .db
        .as_ref()
        .get_messages(conversation_id)
        .map_err(|e| e.to_string())?;

    // Get last user message for title generation
    let last_user_message = messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.clone());

    if let Some(content) = last_user_message {
        // Remove any injected metadata block and keep a short excerpt.
        let cleaned = content
            .split("[CURRENT DATETIME]")
            .next()
            .unwrap_or("")
            .trim();
        if cleaned.is_empty() {
            return Ok("New Chat".to_string());
        }
        let excerpt: String = cleaned.chars().take(400).collect();

        let engine = state.engine_guard().await;
        let raw = engine
            .generate_chat_response(
                "You name chat conversations. Output ONLY a short title: 3 to 6 words, same language as the user's message, no final punctuation, no quotes, no prefix.",
                &excerpt,
                200,
            )
            .await
            .map_err(|e| e.to_string())?;

        let title = sanitize_title(&raw);
        println!(
            "[TITLE] conv {} raw={:?} -> {:?}",
            conversation_id, raw, title
        );
        Ok(title)
    } else {
        Ok("New Chat".to_string())
    }
}

/// Turn raw model output into a clean one-line chat title.
fn sanitize_title(raw: &str) -> String {
    let first_line = raw.lines().next().unwrap_or("").trim();
    // Strip common prefixes the model may add.
    let mut title = first_line
        .trim_start_matches(|c: char| c == '"' || c == '\'' || c == '`' || c == '*')
        .to_string();
    let lower = title.to_lowercase();
    for prefix in ["titre:", "title:", "titre :", "title :", "nom:", "chat:"] {
        if lower.starts_with(prefix) {
            title = title[prefix.len()..].trim().to_string();
            break;
        }
    }
    let title = title
        .trim_end_matches(|c: char| c == '"' || c == '\'' || c == '`' || c == '*' || c == '.' || c == '!' || c == '?' || c == ':' || c == ' ')
        .trim();
    if title.is_empty() {
        return "New Chat".to_string();
    }
    let mut out: String = title.chars().take(60).collect();
    out = out.trim().to_string();
    if out.is_empty() {
        "New Chat".to_string()
    } else {
        out
    }
}

#[tauri::command]
pub async fn search_conversations(
    query: String,
    state: State<'_, AppState>,
) -> Result<Vec<crate::core::Conversation>, String> {
    state
        .db
        .as_ref()
        .search_conversations(&query, 200)
        .map_err(|e| e.to_string())
}

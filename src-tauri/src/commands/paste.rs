// Paste Vault commands — Tauri handlers for the large-paste document store.
use crate::paste_vault::{PasteDocument, PasteVault};
use crate::core::AppState;
use tauri::State;

fn vault() -> &'static PasteVault {
    PasteVault::global()
}

/// Persist a large pasted text as a vault document. The frontend calls this
/// when the composer paste exceeds the configured threshold; the document is
/// only linked to a conversation when the message is actually sent.
#[tauri::command]
pub async fn save_paste(
    conversation_id: Option<i64>,
    content: String,
    state: State<'_, AppState>,
) -> Result<PasteDocument, String> {
    println!(
        "[PasteVault] save_paste: {} chars, conv={:?}",
        content.chars().count(),
        conversation_id
    );
    vault()
        .save(state.db.as_ref(), conversation_id, &content)
        .map_err(|e| e.to_string())
}

/// List vault documents visible to a conversation (referenced + pending).
/// `conversation_id = null` lists unassigned pending documents (welcome
/// screen, before the first conversation exists).
#[tauri::command]
pub async fn list_pastes(
    conversation_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<PasteDocument>, String> {
    vault()
        .list_for_conversation(state.db.as_ref(), conversation_id)
        .map_err(|e| e.to_string())
}

/// Metadata for one document (access-checked).
#[tauri::command]
pub async fn get_paste(
    paste_id: String,
    conversation_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<PasteDocument, String> {
    vault()
        .get_accessible(state.db.as_ref(), &paste_id, conversation_id)
        .map_err(|e| e.to_string())
}

/// Read a slice of a document for UI preview. Does NOT count as a model
/// read — read ranges are only recorded through the read_paste tool.
#[tauri::command]
pub async fn read_paste_content(
    paste_id: String,
    conversation_id: Option<i64>,
    line_start: Option<usize>,
    line_end: Option<usize>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    vault()
        .read_for_display(
            state.db.as_ref(),
            &paste_id,
            conversation_id,
            line_start,
            line_end,
        )
        .map_err(|e| e.to_string())
}

/// Move a document to the secure trash (restorable via the FileSafety
/// trash UI / restore_paste).
#[tauri::command]
pub async fn delete_paste(
    paste_id: String,
    conversation_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    vault()
        .delete(state.db.as_ref(), &paste_id, conversation_id)
        .map_err(|e| e.to_string())
}

/// Restore an expired/trashed document and renew its TTL.
#[tauri::command]
pub async fn restore_paste(paste_id: String, state: State<'_, AppState>) -> Result<(), String> {
    vault()
        .restore(state.db.as_ref(), &paste_id)
        .map_err(|e| e.to_string())
}

/// Assign pending (unassigned) documents to a conversation — e.g. pasted on
/// the welcome screen before the conversation existed.
#[tauri::command]
pub async fn assign_pastes(
    conversation_id: i64,
    paste_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    vault()
        .assign_pending(state.db.as_ref(), &paste_ids, conversation_id)
        .map_err(|e| e.to_string())
}

/// Manual cleanup: expire overdue documents into the trash. Also runs
/// automatically at startup and hourly.
#[tauri::command]
pub async fn cleanup_pastes(state: State<'_, AppState>) -> Result<usize, String> {
    vault()
        .expire_overdue(state.db.as_ref())
        .map_err(|e| e.to_string())
}

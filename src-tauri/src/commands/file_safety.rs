// Tauri commands exposing the file-safety layer to the UI.
// History, diffs, undo, trash restore — and the ONLY path to permanent
// deletion (purge), which is user-initiated by definition.

use crate::file_safety::{FileDiff, FileOpMeta, FileOperation, TrashItem};
use crate::core::AppState;
use tauri::State;

fn safety() -> std::sync::MutexGuard<'static, crate::file_safety::FileSafety> {
    crate::file_safety::FileSafety::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Build a FileOpMeta for a user-initiated undo, resolving the project root.
fn user_meta(
    state: &State<'_, AppState>,
    project_id: i64,
    conversation_id: Option<i64>,
) -> Result<FileOpMeta, String> {
    let projects = state.db.get_all_projects().map_err(err)?;
    let project = projects
        .into_iter()
        .find(|p| p.id == project_id)
        .ok_or_else(|| format!("Project {} not found", project_id))?;
    Ok(FileOpMeta {
        project_id,
        project_root: project.root_path,
        conversation_id,
        tool_name: "ui".to_string(),
        author: "user".to_string(),
        reason: None,
    })
}

#[tauri::command]
pub async fn list_file_operations(
    project_id: Option<i64>,
    conversation_id: Option<i64>,
    limit: Option<usize>,
    _state: State<'_, AppState>,
) -> Result<Vec<FileOperation>, String> {
    safety()
        .list_operations(project_id, conversation_id, limit.unwrap_or(200))
        .map_err(err)
}

#[tauri::command]
pub async fn get_file_operation_diff(op_id: String) -> Result<FileDiff, String> {
    safety().get_diff(&op_id).map_err(err)
}

#[tauri::command]
pub async fn undo_file_operation(
    op_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    // Look up the op first to get project/conversation context.
    let op = safety().get_operation(&op_id).map_err(err)?;
    let meta = user_meta(&state, op.project_id, op.conversation_id)?;
    safety().undo_operation(&op_id, &meta).map_err(err)
}

#[tauri::command]
pub async fn list_trash_items() -> Result<Vec<TrashItem>, String> {
    safety().list_trash().map_err(err)
}

#[tauri::command]
pub async fn restore_trash_item(op_id: String) -> Result<String, String> {
    safety().restore_trash(&op_id).map_err(err)?;
    Ok("File restored".to_string())
}

/// Permanently delete a trash item. Only reachable from the UI — AI tools
/// have no path to this command.
#[tauri::command]
pub async fn purge_trash_item(op_id: String) -> Result<String, String> {
    safety().purge_trash(&op_id).map_err(err)?;
    Ok("Item permanently deleted".to_string())
}

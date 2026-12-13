// Workspace commands - Tauri command handlers for workspace management
use crate::core::{
    AppState, AttachmentStatus, Conversation, TempAttachment, Workspace, WorkspaceFile,
    WorkspaceMemory, WorkspaceMemoryProposal, WorkspaceSearchHit,
};
use tauri::State;

fn ws_err(e: anyhow::Error) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn create_workspace(
    name: String,
    description: Option<String>,
    instructions: Option<String>,
    icon: Option<String>,
    color: Option<String>,
    state: State<'_, AppState>,
) -> Result<Workspace, String> {
    let db = state.db.as_ref();
    let id = db
        .create_workspace(
            &name,
            description.as_deref().unwrap_or(""),
            instructions.as_deref().unwrap_or(""),
            icon.as_deref().unwrap_or(""),
            color.as_deref().unwrap_or(""),
        )
        .map_err(ws_err)?;
    db.get_workspace(id)
        .map_err(ws_err)?
        .ok_or_else(|| "Workspace creation failed".to_string())
}

#[tauri::command]
pub async fn get_workspace(
    workspace_id: i64,
    state: State<'_, AppState>,
) -> Result<Workspace, String> {
    state
        .db
        .as_ref()
        .get_workspace(workspace_id)
        .map_err(ws_err)?
        .ok_or_else(|| "Workspace not found".to_string())
}

#[tauri::command]
pub async fn get_all_workspaces(
    include_archived: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Vec<Workspace>, String> {
    state
        .db
        .as_ref()
        .get_all_workspaces(include_archived.unwrap_or(false))
        .map_err(ws_err)
}

#[tauri::command]
pub async fn update_workspace(
    workspace_id: i64,
    name: Option<String>,
    description: Option<String>,
    instructions: Option<String>,
    icon: Option<String>,
    color: Option<String>,
    default_model: Option<String>,
    state: State<'_, AppState>,
) -> Result<Workspace, String> {
    let db = state.db.as_ref();
    db.update_workspace(
        workspace_id,
        name.as_deref(),
        description.as_deref(),
        instructions.as_deref(),
        icon.as_deref(),
        color.as_deref(),
        default_model.as_deref(),
    )
    .map_err(ws_err)?;
    // A non-empty default model applies to every chat of the workspace so
    // it really runs "all the time"; clearing it leaves chats untouched.
    if let Some(model) = default_model.as_deref().filter(|m| !m.is_empty()) {
        db.update_workspace_chats_model(workspace_id, model)
            .map_err(ws_err)?;
    }
    db.get_workspace(workspace_id)
        .map_err(ws_err)?
        .ok_or_else(|| "Workspace not found".to_string())
}

#[tauri::command]
pub async fn archive_workspace(
    workspace_id: i64,
    archived: bool,
    state: State<'_, AppState>,
) -> Result<Workspace, String> {
    let db = state.db.as_ref();
    db.archive_workspace(workspace_id, archived).map_err(ws_err)?;
    db.get_workspace(workspace_id)
        .map_err(ws_err)?
        .ok_or_else(|| "Workspace not found".to_string())
}

/// Deletes the workspace AND all its conversations (messages, attachments
/// and tool calls included). Shared-folder links, workspace files and
/// workspace memory/proposals are removed. Transactional.
#[tauri::command]
pub async fn delete_workspace(
    workspace_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .delete_workspace(workspace_id)
        .map_err(ws_err)
}

#[tauri::command]
pub async fn create_workspace_chat(
    workspace_id: i64,
    title: String,
    model: String,
    state: State<'_, AppState>,
) -> Result<i64, String> {
    state
        .db
        .as_ref()
        .create_workspace_chat(workspace_id, &title, &model)
        .map_err(ws_err)
}

#[tauri::command]
pub async fn get_workspace_chats(
    workspace_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<Conversation>, String> {
    state
        .db
        .as_ref()
        .get_workspace_chats(workspace_id)
        .map_err(ws_err)
}

#[tauri::command]
pub async fn get_conversation_workspace(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<Option<Workspace>, String> {
    state
        .db
        .as_ref()
        .get_workspace_for_conversation(conversation_id)
        .map_err(ws_err)
}

/// Attach a conversation to a workspace, or detach it with `workspace_id = null`.
#[tauri::command]
pub async fn move_conversation_to_workspace(
    conversation_id: i64,
    workspace_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .move_conversation_to_workspace(conversation_id, workspace_id)
        .map_err(ws_err)
}

#[tauri::command]
pub async fn update_workspace_instructions(
    workspace_id: i64,
    instructions: String,
    state: State<'_, AppState>,
) -> Result<Workspace, String> {
    let db = state.db.as_ref();
    db.update_workspace_instructions(workspace_id, &instructions)
        .map_err(ws_err)?;
    db.get_workspace(workspace_id)
        .map_err(ws_err)?
        .ok_or_else(|| "Workspace not found".to_string())
}

// ----- Workspace folders -----

#[tauri::command]
pub async fn link_workspace_project(
    workspace_id: i64,
    project_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .link_workspace_project(workspace_id, project_id)
        .map_err(ws_err)
}

#[tauri::command]
pub async fn unlink_workspace_project(
    workspace_id: i64,
    project_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .unlink_workspace_project(workspace_id, project_id)
        .map_err(ws_err)
}

#[tauri::command]
pub async fn get_workspace_projects(
    workspace_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    let db = state.db.as_ref();
    let projects = db
        .get_workspace_projects(workspace_id)
        .map_err(ws_err)?;
    let mut result = Vec::with_capacity(projects.len());
    for p in projects {
        let file_count = db.count_project_files(p.id).unwrap_or(0);
        result.push(serde_json::json!({
            "id": p.id,
            "name": p.name,
            "root_path": p.root_path,
            "file_count": file_count,
        }));
    }
    Ok(result)
}

// ----- Workspace memory -----

#[tauri::command]
pub async fn get_workspace_memory(
    workspace_id: i64,
    include_obsolete: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Vec<WorkspaceMemory>, String> {
    state
        .db
        .as_ref()
        .list_workspace_memory(workspace_id, include_obsolete.unwrap_or(false))
        .map_err(ws_err)
}

#[tauri::command]
pub async fn upsert_workspace_memory(
    workspace_id: i64,
    memory_key: String,
    category: Option<String>,
    content: String,
    confidence: Option<String>,
    source_conversation_id: Option<i64>,
    source_message_id: Option<i64>,
    status: Option<String>,
    state: State<'_, AppState>,
) -> Result<i64, String> {
    state
        .db
        .as_ref()
        .upsert_workspace_memory(
            workspace_id,
            &memory_key,
            category.as_deref().unwrap_or("fact"),
            &content,
            confidence.as_deref().unwrap_or("medium"),
            source_conversation_id,
            source_message_id,
            status.as_deref().unwrap_or("proposed"),
        )
        .map_err(ws_err)
}

#[tauri::command]
pub async fn set_workspace_memory_status(
    memory_id: i64,
    status: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if !["confirmed", "proposed", "obsolete"].contains(&status.as_str()) {
        return Err("Invalid memory status".to_string());
    }
    state
        .db
        .as_ref()
        .set_workspace_memory_status(memory_id, &status)
        .map_err(ws_err)
}

#[tauri::command]
pub async fn delete_workspace_memory(
    memory_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .delete_workspace_memory(memory_id)
        .map_err(ws_err)
}

// ----- Memory proposals -----

#[tauri::command]
pub async fn propose_workspace_memory(
    workspace_id: i64,
    memory_key: Option<String>,
    category: Option<String>,
    content: String,
    source_conversation_id: Option<i64>,
    source_message_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<i64, String> {
    state
        .db
        .as_ref()
        .add_workspace_memory_proposal(
            workspace_id,
            memory_key.as_deref(),
            category.as_deref().unwrap_or("fact"),
            &content,
            source_conversation_id,
            source_message_id,
        )
        .map_err(ws_err)
}

#[tauri::command]
pub async fn get_workspace_memory_proposals(
    workspace_id: i64,
    pending_only: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Vec<WorkspaceMemoryProposal>, String> {
    state
        .db
        .as_ref()
        .list_workspace_memory_proposals(workspace_id, pending_only.unwrap_or(true))
        .map_err(ws_err)
}

/// User validation of an AI memory proposal: approve promotes it to a
/// confirmed memory entry, reject discards it.
#[tauri::command]
pub async fn resolve_workspace_memory_proposal(
    proposal_id: i64,
    approve: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .resolve_workspace_memory_proposal(proposal_id, approve)
        .map_err(ws_err)
}

// ----- Cross-conversation search -----

#[tauri::command]
pub async fn search_workspace_messages(
    workspace_id: i64,
    query: String,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<WorkspaceSearchHit>, String> {
    state
        .db
        .as_ref()
        .search_workspace_messages(workspace_id, &query, limit.unwrap_or(20).min(100))
        .map_err(ws_err)
}

/// Rebuild the whole messages_fts index (maintenance / desync recovery).
#[tauri::command]
pub async fn rebuild_messages_fts(state: State<'_, AppState>) -> Result<(), String> {
    state.db.as_ref().rebuild_messages_fts().map_err(ws_err)
}

// ----- Workspace files (shared documents) -----

const MAX_WORKSPACE_FILE_SIZE: u64 = 50 * 1024 * 1024; // 50 MB, same as attachments

fn mime_for_extension(extension: &str) -> Option<String> {
    Some(match extension {
        "pdf" => "application/pdf",
        "txt" | "md" | "csv" | "log" => "text/plain",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "py" => "text/x-python",
        "rs" => "text/x-rust",
        "js" | "jsx" | "mjs" | "cjs" => "text/javascript",
        "ts" | "tsx" => "text/typescript",
        "go" => "text/x-go",
        "java" => "text/x-java-source",
        "cpp" | "cc" | "cxx" | "c" | "h" | "hpp" => "text/x-c++src",
        "docx" | "docm" | "dotx" | "dotm" => {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        }
        "pptx" | "ppsx" | "potx" | "pptm" => {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        }
        "xlsx" | "xlsm" | "xltx" | "xltm" => {
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        }
        "odt" | "ods" | "odp" | "odg" | "odf" => {
            "application/vnd.oasis.opendocument.text"
        }
        "epub" => "application/epub+zip",
        "eml" => "message/rfc822",
        "rtf" => "application/rtf",
        "sqlite" | "sqlite3" | "db" | "db3" => "application/vnd.sqlite3",
        _ => "text/plain",
    }
    .to_string())
}

/// Attach a file to a workspace: every chat of the workspace can then read
/// it through the read_workspace_file tool. The original path is stored
/// (files are not copied), same convention as conversation attachments.
#[tauri::command]
pub async fn add_workspace_file(
    workspace_id: i64,
    file_path: String,
    state: State<'_, AppState>,
) -> Result<WorkspaceFile, String> {
    let db = state.db.as_ref();
    if db
        .get_workspace(workspace_id)
        .map_err(ws_err)?
        .is_none()
    {
        return Err("Workspace not found".to_string());
    }

    let path = std::path::PathBuf::from(&file_path);
    let metadata = std::fs::metadata(&path).map_err(|e| format!("Cannot read file: {}", e))?;
    if !metadata.is_file() {
        return Err("Path is not a file".to_string());
    }
    if metadata.len() > MAX_WORKSPACE_FILE_SIZE {
        return Err(format!(
            "File exceeds maximum size of {} MB",
            MAX_WORKSPACE_FILE_SIZE / 1024 / 1024
        ));
    }
    if metadata.len() == 0 {
        return Err("File is empty".to_string());
    }

    let original_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    // Same supported-format rules as conversation attachments.
    let ext = extension.as_str();
    if !crate::core::TEXT_EXTENSIONS.contains(&ext)
        && !crate::core::PDF_EXTENSIONS.contains(&ext)
        && !crate::documents::is_document_extension(ext)
    {
        return Err(format!(
            "File type '.{}' is not supported. Supported: text, code, PDF, Office \
             (docx/pptx/xlsx), LibreOffice (odt/ods/odp), EPUB, EML, RTF, SQLite",
            ext
        ));
    }

    // SHA256 on the blocking pool (same as add_attachment).
    let hash_path = file_path.clone();
    let sha256 = tokio::task::spawn_blocking(move || -> Result<String, String> {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        let mut file = std::fs::File::open(&hash_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut file, &mut hasher).map_err(|e| e.to_string())?;
        Ok(format!("{:x}", hasher.finalize()))
    })
    .await
    .map_err(|e| e.to_string())??;

    let id = format!(
        "wsf_{}_{}",
        chrono::Utc::now().timestamp_millis(),
        &sha256[..8]
    );

    let file = WorkspaceFile {
        id,
        workspace_id,
        original_name,
        file_path: file_path.clone(),
        mime_type: mime_for_extension(&extension),
        extension,
        size_bytes: metadata.len() as i64,
        sha256,
        created_at: chrono::Utc::now(),
    };
    db.add_workspace_file(&file).map_err(ws_err)?;
    Ok(file)
}

#[tauri::command]
pub async fn get_workspace_files(
    workspace_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<WorkspaceFile>, String> {
    state
        .db
        .as_ref()
        .get_workspace_files(workspace_id)
        .map_err(ws_err)
}

#[tauri::command]
pub async fn delete_workspace_file(
    file_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .delete_workspace_file(&file_id)
        .map_err(ws_err)
}

/// Extract and return the text content of a workspace file. `file` accepts
/// the file id or its name (unique match required).
#[tauri::command]
pub async fn read_workspace_file(
    workspace_id: i64,
    file: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let db = state.db.clone();
    let file_ref = file.clone();
    let extracted = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        tokio::task::spawn_blocking(move || -> Result<String, String> {
            let ws_file = db
                .as_ref()
                .find_workspace_file(workspace_id, &file_ref)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("No workspace file matching '{}'", file_ref))?;

            let temp = TempAttachment {
                id: ws_file.id.clone(),
                original_path: ws_file.file_path.clone(),
                original_name: ws_file.original_name.clone(),
                size_bytes: ws_file.size_bytes.max(0) as u64,
                mime_type: ws_file.mime_type.clone(),
                extension: ws_file.extension.clone(),
                status: AttachmentStatus::Ready,
            };
            let content = db
                .as_ref()
                .extract_file_content(&temp)
                .map_err(|e| format!("Extraction failed: {}", e))?;

            let text = content.extracted_text.unwrap_or_default();
            // Bound the result for the tool/prompt budget.
            const MAX_CHARS: usize = 20_000;
            let bounded = if text.chars().count() > MAX_CHARS {
                let mut t: String = text.chars().take(MAX_CHARS).collect();
                t.push_str("\n\n[... content truncated ...]");
                t
            } else {
                text
            };
            Ok(format!(
                "File: {} ({}, {} bytes)\n\n{}",
                ws_file.original_name, ws_file.extension, ws_file.size_bytes, bounded
            ))
        }),
    )
    .await
    .map_err(|_| "Reading the file timed out".to_string())?
    .map_err(|e| e.to_string())??;
    Ok(extracted)
}

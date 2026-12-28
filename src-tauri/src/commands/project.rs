// Project commands - Tauri command handlers for project mode
use crate::core::AppState;
use std::collections::HashSet;
use std::path::PathBuf;
use tauri::api::dialog::FileDialogBuilder;
use tauri::State;

#[derive(serde::Serialize)]
pub struct ProjectInfo {
    pub id: i64,
    pub name: String,
    pub root_path: String,
    pub file_count: usize,
}

// Default exclusions for project scanning. Only noisy build/dependency
// DIRECTORIES are skipped — every file is indexed, binaries included, so
// find_files/list_files see the real tree (an .exe must be discoverable
// even though read_file will refuse its bytes as non-UTF8).
pub(crate) const DEFAULT_EXCLUSIONS: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".git",
    ".svn",
    ".hg",
    "bin",
    "obj",
    "vendor",
    "coverage",
    ".pytest_cache",
    "__pycache__",
    ".venv",
    "venv",
    "env",
    ".idea",
    ".vscode",
];

#[tauri::command]
pub async fn open_project_dialog() -> Result<String, String> {
    // Use a channel to get the folder path asynchronously
    let (tx, rx) = std::sync::mpsc::channel();

    // Open folder dialog
    FileDialogBuilder::new()
        .set_title("Select project folder")
        .pick_folder(move |folder_path| {
            let _ = tx.send(folder_path);
        });

    // Wait for the dialog result
    let folder_path = rx.recv().map_err(|e| e.to_string())?;

    match folder_path {
        Some(path) => Ok(path.to_string_lossy().to_string()),
        None => Err("No folder selected".to_string()),
    }
}

#[tauri::command]
pub async fn create_project(
    root_path: String,
    conversation_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<ProjectInfo, String> {
    let path_buf = PathBuf::from(&root_path);

    // Validate path exists and is a directory
    if !path_buf.exists() {
        return Err("Path does not exist".to_string());
    }

    if !path_buf.is_dir() {
        return Err("Path is not a directory".to_string());
    }

    let db = state.db.as_ref();

    // Check if project already exists
    let projects = db
        .get_all_projects()
        .map_err(|e| format!("Failed to get projects: {}", e))?;

    let existing_project = projects.iter().find(|p| p.root_path == root_path);

    if let Some(project) = existing_project {
        // Reactivate existing project
        db.set_active_project(project.id)
            .map_err(|e| format!("Failed to set active project: {}", e))?;

        // Link project to conversation if conversation_id is provided
        if let Some(conv_id) = conversation_id {
            db.link_project_to_conversation(conv_id, project.id)
                .map_err(|e| format!("Failed to link project to conversation: {}", e))?;
            db.set_tools_enabled(conv_id, true)
                .map_err(|e| format!("Failed to enable tools: {}", e))?;
            println!(
                "[PROJECT] Linked project {} to conversation {} and enabled tools",
                project.id, conv_id
            );
        }

        let files = db
            .get_project_files(project.id)
            .map_err(|e| format!("Failed to get project files: {}", e))?;

        println!(
            "[PROJECT] Reactivated project {} with {} files in index",
            project.id,
            files.len()
        );

        // If no files, scan the project
        let file_count = if files.is_empty() {
            let mut count = 0;
            let exclusions: HashSet<String> =
                DEFAULT_EXCLUSIONS.iter().map(|s| s.to_string()).collect();
            println!("[PROJECT] Project has no files, starting scan...");
            match scan_directory_recursive(
                &path_buf,
                &path_buf,
                project.id,
                db,
                &exclusions,
                &mut count,
            ) {
                Ok(_) => println!("[PROJECT] Scan completed: {} files indexed", count),
                Err(e) => println!("[PROJECT] Scan failed: {}", e),
            }
            count
        } else {
            files.len()
        };

        return Ok(ProjectInfo {
            id: project.id,
            name: project.name.clone(),
            root_path,
            file_count,
        });
    }

    // Extract project name from path
    let project_name = path_buf
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Unnamed Project")
        .to_string();

    // Create new project in database
    let project_id = db
        .create_project(&project_name, &root_path)
        .map_err(|e| format!("Failed to create project: {}", e))?;

    // Link project to conversation if conversation_id is provided
    if let Some(conv_id) = conversation_id {
        db.link_project_to_conversation(conv_id, project_id)
            .map_err(|e| format!("Failed to link project to conversation: {}", e))?;
        db.set_tools_enabled(conv_id, true)
            .map_err(|e| format!("Failed to enable tools: {}", e))?;
        println!(
            "[PROJECT] Linked project {} to conversation {} and enabled tools",
            project_id, conv_id
        );
    }

    println!(
        "[PROJECT] Created project {} with path: {}",
        project_id, root_path
    );

    // Automatically scan the project
    let mut file_count = 0;
    let exclusions: HashSet<String> = DEFAULT_EXCLUSIONS.iter().map(|s| s.to_string()).collect();
    println!("[PROJECT] Starting scan for project {}...", project_id);
    match scan_directory_recursive(
        &path_buf,
        &path_buf,
        project_id,
        db,
        &exclusions,
        &mut file_count,
    ) {
        Ok(_) => println!("[PROJECT] Scan completed: {} files indexed", file_count),
        Err(e) => println!("[PROJECT] Scan failed: {}", e),
    }

    Ok(ProjectInfo {
        id: project_id,
        name: project_name,
        root_path,
        file_count,
    })
}

#[tauri::command]
pub async fn get_active_project(
    state: State<'_, AppState>,
) -> Result<Option<crate::core::Project>, String> {
    let db = state.db.as_ref();
    db.get_active_project()
        .map_err(|e| format!("Failed to get active project: {}", e))
}

#[tauri::command]
pub async fn get_all_projects(
    state: State<'_, AppState>,
) -> Result<Vec<crate::core::Project>, String> {
    let db = state.db.as_ref();
    db.get_all_projects()
        .map_err(|e| format!("Failed to get projects: {}", e))
}

#[tauri::command]
pub async fn get_conversation_projects(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let db = state.db.as_ref();
    let projects = db
        .get_conversation_projects(conversation_id)
        .map_err(|e| format!("Failed to get conversation projects: {}", e))?;

    let mut result = Vec::with_capacity(projects.len());
    for project in projects {
        let file_count = db.count_project_files(project.id).unwrap_or(0);
        result.push(serde_json::json!({
            "id": project.id,
            "name": project.name,
            "root_path": project.root_path,
            "is_active": project.is_active,
            "file_count": file_count,
        }));
    }

    Ok(serde_json::Value::Array(result))
}

#[tauri::command]
pub async fn set_active_project(
    project_id: i64,
    conversation_id: Option<i64>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.as_ref();
    db.set_active_project(project_id)
        .map_err(|e| format!("Failed to set active project: {}", e))?;

    // If conversation_id is provided, link project to conversation and enable tools
    if let Some(conv_id) = conversation_id {
        db.link_project_to_conversation(conv_id, project_id)
            .map_err(|e| format!("Failed to link project to conversation: {}", e))?;
        db.set_tools_enabled(conv_id, true)
            .map_err(|e| format!("Failed to enable tools: {}", e))?;
        println!(
            "[PROJECT] Set active project {} and enabled tools for conversation {}",
            project_id, conv_id
        );
    }

    Ok(())
}

/// Detach a project from a conversation: removes the conversation_projects
/// link so it no longer appears in the attach tray. The project itself and
/// its file index are preserved.
#[tauri::command]
pub async fn detach_project_from_conversation(
    conversation_id: i64,
    project_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.as_ref();
    db.unlink_project_from_conversation(conversation_id, project_id)
        .map_err(|e| format!("Failed to detach project from conversation: {}", e))
}

#[tauri::command]
pub async fn close_project(project_id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let db = state.db.as_ref();
    db.close_project(project_id)
        .map_err(|e| format!("Failed to close project: {}", e))
}

#[tauri::command]
pub async fn delete_project(project_id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let db = state.db.as_ref();
    db.delete_project(project_id)
        .map_err(|e| format!("Failed to delete project: {}", e))
}

mod scan;
mod files;
mod run;

pub use scan::*;
pub use files::*;
pub use run::*;




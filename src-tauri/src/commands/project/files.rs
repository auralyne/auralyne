use super::*;
use crate::core::AppState;
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use tauri::State;

/// Per-file and total caps for text searches: a match-heavy file (or a
/// project-wide hit) must not build an unbounded Vec of line strings that
/// then gets serialized into the model's context.
const SEARCH_MAX_MATCHES_PER_FILE: usize = 200;
const SEARCH_MAX_RESULT_FILES: usize = 300;

#[tauri::command]
pub async fn list_files(
    conv_id: i64, // Use conversation-linked project
    path_filter: Option<String>,
    extension_filter: Option<String>,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::core::ProjectFile>, String> {
    let db = state.db.as_ref();

    let project = crate::edit_engine::resolve_project(db, conv_id, project.as_deref())?;

    // Self-heal: an empty index with a readable root triggers a rescan.
    if let Err(e) = ensure_project_indexed(db, &project).await {
        println!("[PROJECT] Self-heal before list_files failed: {}", e);
    }

    let mut files = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get project files: {}", e))?;

    // Apply path filter (only if non-empty)
    if let Some(filter) = path_filter {
        if !filter.is_empty() {
            let normalized_filter = filter.replace('\\', "/");
            files.retain(|f| {
                let normalized_path = f.relative_path.replace('\\', "/");
                normalized_path.contains(&normalized_filter)
            });
        }
    }

    // Apply extension filter (only if non-empty)
    if let Some(filter) = extension_filter {
        if !filter.is_empty() {
            files.retain(|f| f.extension.as_ref().map(|e| e == &filter).unwrap_or(false));
        }
    }

    Ok(files)
}

#[tauri::command]
pub async fn read_file(
    conv_id: i64, // Use conversation-linked project
    relative_path: String,
    line_start: Option<usize>,
    line_end: Option<usize>,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let db = state.db.as_ref();

    let project = crate::edit_engine::resolve_project(db, conv_id, project.as_deref())?;

    // Self-heal: an empty index with a readable root triggers a rescan.
    if let Err(e) = ensure_project_indexed(db, &project).await {
        println!("[PROJECT] Self-heal before read_file failed: {}", e);
    }

    // Verify file is in project
    let project_files = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get project files: {}", e))?;

    // Try exact match first
    let file_entry = project_files
        .iter()
        .find(|f| f.relative_path == relative_path);

    // If not found, try with normalized paths (forward slashes vs backslashes)
    let file_entry = if file_entry.is_none() {
        let normalized_input = relative_path.replace('\\', "/");
        project_files
            .iter()
            .find(|f| f.relative_path.replace('\\', "/") == normalized_input)
    } else {
        file_entry
    };

    // Fallback: the index can be stale/partial while the file exists on disk.
    // Verify containment under the project root before trusting it.
    let disk_fallback = file_entry.is_none() && {
        let candidate = PathBuf::from(&project.root_path).join(&relative_path);
        let root = PathBuf::from(&project.root_path);
        candidate.is_file()
            && candidate
                .canonicalize()
                .map(|c| c.starts_with(root.canonicalize().unwrap_or_else(|_| root.clone())))
                .unwrap_or(false)
    };

    if file_entry.is_none() && !disk_fallback {
        println!(
            "[READ FILE] File '{}' not found in project index",
            relative_path
        );
        println!("[READ FILE] Available files (first 20):");
        for (i, f) in project_files.iter().take(20).enumerate() {
            println!("[READ FILE]   [{}] {}", i, f.relative_path);
        }
        return Err(format!(
            "File not found in project index: {}",
            relative_path
        ));
    }

    // Construct full path
    let full_path = PathBuf::from(&project.root_path).join(&relative_path);

    // Binary/compound documents (pdf, office, odf, epub, eml, rtf, sqlite)
    // are extracted to text instead of read as raw bytes.
    let ext = full_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if crate::documents::is_document_extension(&ext) {
        // Same guard as message attachments: pdf-extract can loop forever on
        // malformed PDFs — run on the blocking pool with a hard timeout so a
        // bad document cannot freeze the backend mid-generation.
        let extract_path = full_path.clone();
        let extracted = tokio::time::timeout(
            std::time::Duration::from_secs(60),
            tokio::task::spawn_blocking(move || {
                crate::documents::extract_document_text(&extract_path)
            }),
        )
        .await
        .map_err(|_| format!("Extraction of '{}' timed out (60s)", relative_path))?
        .map_err(|e| format!("Extraction task failed for '{}': {}", relative_path, e))?
        .map_err(|e| format!("Cannot extract '{}': {}", relative_path, e))?;
        // Chunk large extractions like the executor read_file path: a bare
        // read must not flood the context with the whole document.
        const DOC_CHUNK_LINES: usize = 500;
        let total_lines = crate::edit_engine::line_count(&extracted);
        let (eff_start, eff_end, truncated_doc) = match (line_start, line_end) {
            (None, None) if total_lines > DOC_CHUNK_LINES => {
                (Some(1), Some(DOC_CHUNK_LINES), true)
            }
            _ => (line_start, line_end, false),
        };
        let mut out = format!(
            "Document: {}\nFormat: .{} (extracted text)\n",
            relative_path, ext
        );
        let view = crate::edit_engine::numbered_view(
            &extracted,
            &relative_path,
            eff_start,
            eff_end,
        )?;
        out.push_str(&view);
        if truncated_doc {
            out.push_str(&format!(
                "\n[Document continues: {} more line(s) not shown. Call read_file again with line_start={} to read the next chunk, or use search_in_files to locate a specific passage first.]\n",
                total_lines.saturating_sub(DOC_CHUNK_LINES),
                DOC_CHUNK_LINES + 1
            ));
        }
        return Ok(out);
    }

    // Guard the read itself: read_to_string materializes the whole file.
    if fs::metadata(&full_path)
        .map(|m| m.len() > 256 * 1024 * 1024)
        .unwrap_or(false)
    {
        return Err(format!(
            "File too large to read into context (>256MB): {}. Use search_in_files to locate a passage or outline_file for symbols.",
            relative_path
        ));
    }

    // Read file content
    let content = match fs::read_to_string(&full_path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            return Err(format!(
                "'{}' is a binary file — its content cannot be read as text",
                relative_path
            ));
        }
        Err(e) => return Err(format!("Failed to read file: {}", e)),
    };

    // Chunked reads, same policy as the executor path: a bare read_file on
    // a huge file used to return EVERY line numbered, flooding the context.
    const TEXT_CHUNK_LINES: usize = 600;
    const MAX_RETURN_LINES: usize = 2000;
    let total_lines = crate::edit_engine::line_count(&content);
    let (eff_start, eff_end) = match (line_start, line_end) {
        (None, None) if total_lines > TEXT_CHUNK_LINES => {
            (Some(1), Some(TEXT_CHUNK_LINES))
        }
        (Some(s), e) => {
            let requested = e.unwrap_or(total_lines);
            let capped = s.saturating_add(MAX_RETURN_LINES - 1).min(total_lines);
            (Some(s), Some(requested.min(capped)))
        }
        (None, Some(e)) => (Some(1), Some(e.min(MAX_RETURN_LINES).min(total_lines))),
        // Small file, no range: return it whole, as before.
        (None, None) => (None, None),
    };
    let clamped = if line_start.is_none() && line_end.is_none() {
        total_lines > TEXT_CHUNK_LINES
    } else {
        let requested_end = line_end.unwrap_or(total_lines).min(total_lines);
        eff_end.map(|e| e < requested_end).unwrap_or(false)
    };
    let mut out =
        crate::edit_engine::numbered_view(&content, &relative_path, eff_start, eff_end)?;
    if clamped {
        let next = eff_end.map(|e| e + 1).unwrap_or(1);
        out.push_str(&format!(
            "\n[Output capped. Call read_file again with line_start={} to continue.]\n",
            next
        ));
    }
    Ok(out)
}

#[tauri::command]
pub async fn write_file(
    conv_id: i64, // Use conversation-linked project
    relative_path: String,
    content: String,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let db = state.db.as_ref();

    let project = crate::edit_engine::resolve_project(db, conv_id, project.as_deref())?;

    // Route through the file-safety layer (backup + atomic write + history).
    let meta = crate::file_safety::FileOpMeta {
        project_id: project.id,
        project_root: project.root_path.clone(),
        conversation_id: Some(conv_id),
        tool_name: "write_file".to_string(),
        author: "user".to_string(),
        reason: None,
    };
    let safety = crate::file_safety::FileSafety::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    safety
        .write_file(&project.root_path, &relative_path, &content, &meta, None)
        .map_err(|e| format!("Safe write failed: {}", e))?;

    // Re-scan project to update index
    let mut file_count = 0;
    let exclusions: HashSet<String> = DEFAULT_EXCLUSIONS.iter().map(|s| s.to_string()).collect();
    let _ = scan_directory_recursive(
        &PathBuf::from(&project.root_path),
        &PathBuf::from(&project.root_path),
        project.id,
        db,
        &exclusions,
        &mut file_count,
    );

    Ok(format!("File written successfully: {}", relative_path))
}

#[tauri::command]
pub async fn edit_file(
    conv_id: i64, // Use conversation-linked project
    relative_path: String,
    old_text: String,
    new_text: String,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    // Legacy signature maps to the engine's "replace" operation.
    let args = serde_json::json!({
        "operation": "replace",
        "old_string": old_text,
        "new_string": new_text,
        "project": project,
        "_author": "user",
    });
    crate::edit_engine::apply_edit_for_conversation(
        state.db.as_ref(),
        conv_id,
        &relative_path,
        &args,
    )
    .await
}

#[tauri::command]
pub async fn create_directory(
    conv_id: i64, // Use conversation-linked project
    relative_path: String,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let db = state.db.as_ref();

    let project = crate::edit_engine::resolve_project(db, conv_id, project.as_deref())?;

    // Directory creation through the safety layer (containment + history).
    let meta = crate::file_safety::FileOpMeta {
        project_id: project.id,
        project_root: project.root_path.clone(),
        conversation_id: Some(conv_id),
        tool_name: "create_directory".to_string(),
        author: "user".to_string(),
        reason: None,
    };
    let safety = crate::file_safety::FileSafety::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    safety
        .create_dir(&project.root_path, &relative_path, &meta)
        .map_err(|e| format!("Safe mkdir failed: {}", e))?;

    // Re-scan project to update index
    let mut file_count = 0;
    let exclusions: HashSet<String> = DEFAULT_EXCLUSIONS.iter().map(|s| s.to_string()).collect();
    let _ = scan_directory_recursive(
        &PathBuf::from(&project.root_path),
        &PathBuf::from(&project.root_path),
        project.id,
        db,
        &exclusions,
        &mut file_count,
    );

    Ok(format!("Directory created successfully: {}", relative_path))
}

#[tauri::command]
pub async fn search_text(
    _project_id: i64, // Ignore passed ID, use active project
    query: String,
    case_sensitive: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    let db = state.db.as_ref();

    // Get project
    let project = db
        .get_active_project()
        .map_err(|e| format!("Failed to get project: {}", e))?
        .ok_or("No active project".to_string())?;

    // Get all files
    let files = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get project files: {}", e))?;

    let case_sensitive = case_sensitive.unwrap_or(false);
    let search_query = if case_sensitive {
        query.clone()
    } else {
        query.to_lowercase()
    };
    let mut results = Vec::new();

    for file in files {
        if results.len() >= SEARCH_MAX_RESULT_FILES {
            break;
        }
        let full_path = PathBuf::from(&project.root_path).join(&file.relative_path);

        // Stream line-by-line: read_to_string used to load every project
        // file fully into memory (a 500 MB bundle would be read whole).
        let fh = match fs::File::open(&full_path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        let reader = BufReader::new(fh);
        let mut matches: Vec<(usize, String)> = Vec::new();
        let mut file_matched = false;

        for (i, line_res) in reader.lines().enumerate() {
            let line = match line_res {
                Ok(l) => l,
                // Invalid UTF-8 (binary file) or I/O error: stop this file.
                Err(_) => break,
            };
            let is_match = if case_sensitive {
                line.contains(&search_query)
            } else {
                line.to_lowercase().contains(&search_query)
            };
            if is_match {
                file_matched = true;
                if matches.len() < SEARCH_MAX_MATCHES_PER_FILE {
                    matches.push((i + 1, line));
                }
            }
        }

        if file_matched && !matches.is_empty() {
            results.push(serde_json::json!({
                "relative_path": file.relative_path,
                "file_name": file.file_name,
                "matches": matches,
            }));
        }
    }

    Ok(results)
}

#[tauri::command]
pub async fn find_references(
    _project_id: i64, // Ignore passed ID, use active project
    symbol: String,
    state: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    let db = state.db.as_ref();

    // Get project
    let project = db
        .get_active_project()
        .map_err(|e| format!("Failed to get project: {}", e))?
        .ok_or("No active project".to_string())?;

    // Get all files
    let files = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get project files: {}", e))?;

    let mut results = Vec::new();

    for file in files {
        if results.len() >= SEARCH_MAX_RESULT_FILES {
            break;
        }
        let full_path = PathBuf::from(&project.root_path).join(&file.relative_path);

        // Stream line-by-line instead of read_to_string (unbounded memory
        // on large files) and cap matches per file.
        let fh = match fs::File::open(&full_path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        let reader = BufReader::new(fh);
        let mut matches: Vec<(usize, String)> = Vec::new();

        for (i, line_res) in reader.lines().enumerate() {
            let line = match line_res {
                Ok(l) => l,
                Err(_) => break,
            };
            // Simple text-based reference search
            if line.contains(&symbol) {
                if matches.len() < SEARCH_MAX_MATCHES_PER_FILE {
                    matches.push((i + 1, line));
                }
            }
        }

        if !matches.is_empty() {
            results.push(serde_json::json!({
                "relative_path": file.relative_path,
                "file_name": file.file_name,
                "matches": matches,
            }));
        }
    }

    Ok(results)
}

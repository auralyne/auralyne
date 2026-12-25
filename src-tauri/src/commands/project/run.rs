use crate::core::AppState;
use std::fs;
use std::path::PathBuf;
use tauri::State;

#[tauri::command]
pub async fn run_command(
    conv_id: i64, // Use conversation-linked project
    command: String,
    working_directory: Option<String>,
    timeout: Option<u64>,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let db = state.db.as_ref();

    let project = crate::edit_engine::resolve_project(db, conv_id, project.as_deref())?;

    // Same central permission gate as the AI tool path: denylist, modes,
    // grants and user approval all apply to frontend-initiated commands.
    crate::permissions::authorize_command(db, conv_id, &command, "")
        .await
        .map_err(|e| e.to_string())?;

    // Canonicalized workdir inside the workspace (blocks symlink escapes).
    let work_dir = match &working_directory {
        Some(d) => crate::file_safety::FileSafety::resolve_dir_in_workspace(&project.root_path, d)
            .map_err(|e| e.to_string())?,
        None => crate::file_safety::FileSafety::resolve_dir_in_workspace(&project.root_path, ".")
            .map_err(|e| e.to_string())?,
    };

    // Models routinely over-escape quotes inside JSON arguments, leaving
    // literal \" sequences that cmd passes through to the program (e.g.
    // python -c receives "import ..." with a stray quote -> SyntaxError).
    // A backslash-quote is never meaningful to cmd.exe, so normalize it.
    let command = command.replace("\\\"", "\"");
    // Prefer the project virtualenv interpreter so `python`/`pip` commands
    // target the same environment the project actually runs in, instead of
    // whatever python happens to be first on PATH.
    let command = prefer_project_venv_python(&project.root_path, &command);

    // Run command with timeout; partial output is kept on timeout.
    let timeout_secs = timeout.unwrap_or(60);
    crate::core::run_shell_command(&command, &work_dir, timeout_secs).await
}

/// Rewrite a leading `python`/`pip` invocation to the project's virtualenv
/// interpreter when one exists (`.venv` or `venv`). Returns the command
/// unchanged when no venv is found or the command does not start with a
/// Python tool.
pub(crate) fn prefer_project_venv_python(root: &str, command: &str) -> String {
    let trimmed = command.trim_start();
    let (first, rest) = match trimmed.find(char::is_whitespace) {
        Some(idx) => trimmed.split_at(idx),
        None => (trimmed, ""),
    };
    let name = first
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(first)
        .trim_end_matches(".exe")
        .to_lowercase();
    let is_python = matches!(name.as_str(), "python" | "python3" | "py");
    let is_pip = matches!(name.as_str(), "pip" | "pip3");
    if !is_python && !is_pip {
        return command.to_string();
    }

    // venv layout differs per OS: Scripts\python.exe on Windows,
    // bin/python(3) on Unix.
    #[cfg(windows)]
    let venv_python = [".venv", "venv"]
        .iter()
        .map(|v| format!("{}\\{}\\Scripts\\python.exe", root, v))
        .find(|p| std::path::Path::new(p).is_file());
    #[cfg(unix)]
    let venv_python = [".venv", "venv"]
        .iter()
        .flat_map(|v| {
            [
                format!("{}/{}/bin/python", root, v),
                format!("{}/{}/bin/python3", root, v),
            ]
        })
        .find(|p| std::path::Path::new(p).is_file());
    let Some(python_exe) = venv_python else {
        return command.to_string();
    };

    let mut rewritten = format!("\"{}\"", python_exe);
    if is_pip {
        rewritten.push_str(" -m pip");
    }
    rewritten.push_str(rest);
    rewritten
}

#[tauri::command]
pub async fn search_in_files(
    conv_id: i64, // Use conversation-linked project
    query: String,
    path_filter: Option<String>,
    extension_filter: Option<String>,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    let db = state.db.as_ref();

    let project = crate::edit_engine::resolve_project(db, conv_id, project.as_deref())?;

    // Get all files
    let files = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get project files: {}", e))?;

    let mut results = Vec::new();

    for file in files {
        // Apply path filter
        if let Some(filter) = &path_filter {
            if !filter.is_empty() && !file.relative_path.contains(filter) {
                continue;
            }
        }

        // Apply extension filter
        if let Some(filter) = &extension_filter {
            if !filter.is_empty() && file.extension.as_ref() != Some(filter) {
                continue;
            }
        }

        // Read file and search
        let full_path = PathBuf::from(&project.root_path).join(&file.relative_path);
        if let Ok(content) = fs::read_to_string(&full_path) {
            if content.contains(&query) {
                results.push(serde_json::json!({
                    "relative_path": file.relative_path,
                    "line_count": content.lines().count()
                }));
            }
        }
    }

    Ok(results)
}

#[tauri::command]
pub async fn get_project_dependencies(
    _project_id: i64, // Ignore passed ID, use active project
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let db = state.db.as_ref();

    // Get project
    let project = db
        .get_active_project()
        .map_err(|e| format!("Failed to get project: {}", e))?
        .ok_or("No active project".to_string())?;

    let root_path = PathBuf::from(&project.root_path);
    let mut dependencies = serde_json::Map::new();

    // Check for common dependency files
    let dependency_files = vec![
        ("Cargo.toml", "rust"),
        ("package.json", "nodejs"),
        ("requirements.txt", "python"),
        ("pyproject.toml", "python"),
        ("go.mod", "go"),
        ("pom.xml", "java"),
        ("build.gradle", "java"),
        ("composer.json", "php"),
        ("Gemfile", "ruby"),
    ];

    for (filename, lang) in dependency_files {
        let file_path = root_path.join(filename);
        if file_path.exists() {
            if let Ok(content) = fs::read_to_string(&file_path) {
                dependencies.insert(
                    filename.to_string(),
                    serde_json::json!({
                        "language": lang,
                        "content": content,
                    }),
                );
            }
        }
    }

    Ok(serde_json::Value::Object(dependencies))
}

#[tauri::command]
pub async fn apply_patch(
    conv_id: i64, // Conversation id (used for file-safety history scoping)
    relative_path: String,
    old_content: String,
    new_content: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let db = state.db.as_ref();

    // Get project
    let project = db
        .get_active_project()
        .map_err(|e| format!("Failed to get project: {}", e))?
        .ok_or("No active project".to_string())?;

    // Verify file is in project index
    let file = db
        .get_file_by_path(project.id, &relative_path)
        .map_err(|e| format!("Failed to get file: {}", e))?
        .ok_or("File not found in project index".to_string())?;

    let full_path = PathBuf::from(&project.root_path).join(&relative_path);

    // Guard the read: read_to_string materializes the whole file.
    if fs::metadata(&full_path)
        .map(|m| m.len() > 256 * 1024 * 1024)
        .unwrap_or(false)
    {
        return Err(format!(
            "File too large to patch (>256MB): {}",
            relative_path
        ));
    }

    // Read current content
    let current_content =
        fs::read_to_string(&full_path).map_err(|e| format!("Failed to read file: {}", e))?;

    // Verify old_content matches (simplified check)
    if !current_content.contains(&old_content) {
        return Err("Old content does not match current file content. File may have been modified externally.".to_string());
    }

    // str::replace would rewrite EVERY occurrence — a patch must hit exactly
    // one site. Ambiguous matches are rejected so the model can widen the
    // context instead of silently editing unrelated locations.
    let occurrences = current_content.matches(&old_content).count();
    if occurrences > 1 {
        return Err(format!(
            "Old content matches {} locations in {} — include more surrounding context so the patch targets a single site.",
            occurrences, relative_path
        ));
    }

    // Apply patch (single replacement)
    let updated_content = current_content.replacen(&old_content, &new_content, 1);

    // Write back through the file-safety layer: backup of the previous
    // version + atomic write + persistent history (restorable later).
    let meta = crate::file_safety::FileOpMeta {
        project_id: project.id,
        project_root: project.root_path.clone(),
        conversation_id: Some(conv_id),
        tool_name: "apply_patch".to_string(),
        author: "ai".to_string(),
        reason: crate::core::last_user_request(db, conv_id),
    };
    let safety = crate::file_safety::FileSafety::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let op_id = safety
        .write_file(
            &project.root_path,
            &relative_path,
            &updated_content,
            &meta,
            None,
        )
        .map_err(|e| format!("Safe write failed: {}", e))?;
    let notice = safety.backup_notice(&op_id, &relative_path);

    // Update file metadata in index
    let metadata =
        fs::metadata(&full_path).map_err(|e| format!("Failed to get metadata: {}", e))?;

    let modified_time_str = metadata.modified().ok().and_then(|t| {
        let duration = t.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(duration.as_secs().to_string())
    });

    let size_bytes = Some(metadata.len() as i64);

    db.update_project_file(
        file.id,
        &relative_path,
        size_bytes,
        modified_time_str.as_deref(),
        None,
    )
    .map_err(|e| format!("Failed to update file in index: {}", e))?;

    Ok(format!(
        "Successfully patched file: {}{}",
        relative_path, notice
    ))
}

#[tauri::command]
pub async fn run_project_check(
    _project_id: i64, // Ignore passed ID, use active project
    check_type: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let db = state.db.as_ref();

    // Get project
    let project = db
        .get_active_project()
        .map_err(|e| format!("Failed to get project: {}", e))?
        .ok_or("No active project".to_string())?;

    let root_path = PathBuf::from(&project.root_path);

    // Only allow safe, predefined checks
    let result = match check_type.as_str() {
        "count_files" => {
            let files = db
                .get_project_files(project.id)
                .map_err(|e| format!("Failed to get files: {}", e))?;
            serde_json::json!({
                "check_type": "count_files",
                "total_files": files.len(),
                "success": true
            })
        }
        "validate_structure" => {
            // Check if key files exist
            let key_files = vec!["README.md", "README.txt", "README.rst"];
            let has_readme = key_files.iter().any(|f| root_path.join(f).exists());

            serde_json::json!({
                "check_type": "validate_structure",
                "has_readme": has_readme,
                "success": true
            })
        }
        _ => {
            return Err(format!(
                "Unknown check type: {}. Allowed: count_files, validate_structure",
                check_type
            ));
        }
    };

    Ok(result)
}

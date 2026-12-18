use super::*;

pub async fn apply_edit_for_conversation(
    db: &crate::core::Database,
    conv_id: i64,
    relative_path: &str,
    args: &serde_json::Value,
) -> Result<String, String> {
    use std::fs;

    validate_relative_path(relative_path)?;

    let project_arg = args.get("project").and_then(|v| v.as_str());
    let project = resolve_project(db, conv_id, project_arg)?;

    // Self-heal: rescan the project index when it is empty so edits recover
    // automatically instead of failing with "File not found in project index".
    if let Err(e) = crate::commands::project::ensure_project_indexed(db, &project).await {
        println!("[EDIT] Self-heal before edit failed: {}", e);
    }

    // Verify the file is in the project index (exact or normalized slashes).
    let project_files = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get project files: {}", e))?;
    let normalized = relative_path.replace('\\', "/");
    let indexed = project_files.iter().any(|f| {
        f.relative_path == relative_path || f.relative_path.replace('\\', "/") == normalized
    });

    let full_path = Path::new(&project.root_path).join(relative_path);

    // Fallback: the index can be stale/partial. If the file exists on disk
    // inside the project root (canonicalized containment), allow the edit.
    let disk_ok = !indexed && {
        let root = Path::new(&project.root_path);
        full_path.is_file()
            && full_path
                .canonicalize()
                .ok()
                .zip(root.canonicalize().ok())
                .map(|(f, r)| f.starts_with(&r))
                .unwrap_or(false)
    };
    if !indexed && !disk_ok {
        return Err(format!(
            "File not found in project index: {}",
            relative_path
        ));
    }
    let content = fs::read_to_string(&full_path)
        .map_err(|e| format!("Failed to read file {}: {}", relative_path, e))?;

    let outcome = apply_edit(&content, args)?;
    let mut backup_notice = String::new();
    if outcome.new_content != content {
        // Route through the file-safety layer: canonicalized containment,
        // mandatory backup, atomic write, external-modification check
        // (expected_hash re-verified at write time) and persistent history.
        let author = args.get("_author").and_then(|v| v.as_str()).unwrap_or("ai");
        let meta = crate::file_safety::FileOpMeta {
            project_id: project.id,
            project_root: project.root_path.clone(),
            conversation_id: Some(conv_id),
            tool_name: "edit_file".to_string(),
            author: author.to_string(),
            reason: crate::core::last_user_request(db, conv_id),
        };
        let expected_hash = args.get("expected_hash").and_then(|v| v.as_str());
        let safety = crate::file_safety::FileSafety::global()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let op_id = safety
            .write_file(
                &project.root_path,
                relative_path,
                &outcome.new_content,
                &meta,
                expected_hash,
            )
            .map_err(|e| format!("Safe write failed for {}: {}", relative_path, e))?;
        backup_notice = safety.backup_notice(&op_id, relative_path);
    }

    let stale_warning = if outcome.hash_stale {
        "\nWarning: expected_hash was stale (file changed since it was read) - the edit was verified by exact content match and applied anyway."
    } else {
        ""
    };
    let range_note = outcome
        .range_note
        .as_deref()
        .map(|n| format!("\nNote: {}", n))
        .unwrap_or_default();
    let mut msg = format!(
        "Edit '{}' applied to {}\nAffected lines: {}-{} (new file)\nLines: +{} added, -{} removed (file now has {} lines)\nNew hash: {}{}{}\nRe-read the file if you need to verify the result.",
        outcome.operation,
        relative_path,
        outcome.start_line,
        outcome.end_line,
        outcome.lines_added,
        outcome.lines_removed,
        outcome.total_lines,
        outcome.new_hash,
        stale_warning,
        range_note
    );
    msg.push_str(&backup_notice);
    Ok(msg)
}


use super::*;
use crate::core::AppState;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use tauri::State;

#[tauri::command]
pub async fn scan_project(project_id: i64, state: State<'_, AppState>) -> Result<usize, String> {
    let db = state.db.as_ref();

    // Get the REQUESTED project — not the globally active one. Using the
    // active project's root while deleting rows of project_id could wipe a
    // valid index whenever they differed.
    let project = db
        .get_project(project_id)
        .map_err(|e| format!("Failed to get project: {}", e))?
        .ok_or("Project not found".to_string())?;

    let root_path = PathBuf::from(&project.root_path);

    // Get existing files to compare
    let existing_files = db
        .get_project_files(project_id)
        .map_err(|e| format!("Failed to get existing files: {}", e))?;

    let existing_map: std::collections::HashMap<String, i64> = existing_files
        .iter()
        .map(|f| (f.relative_path.clone(), f.id))
        .collect();

    // Scan project structure (incremental)
    let mut file_count = 0;
    let mut new_files = 0;
    let mut updated_files = 0;
    let exclusions: HashSet<String> = DEFAULT_EXCLUSIONS.iter().map(|s| s.to_string()).collect();

    scan_directory_incremental(
        &root_path,
        &root_path,
        project_id,
        &db,
        &exclusions,
        &existing_map,
        &mut file_count,
        &mut new_files,
        &mut updated_files,
    )?;

    // Delete files that no longer exist
    for (relative_path, file_id) in existing_map {
        let full_path = root_path.join(&relative_path);
        if !full_path.exists() {
            db.delete_project_file(file_id)
                .map_err(|e| format!("Failed to delete file: {}", e))?;
        }
    }

    Ok(file_count)
}

#[tauri::command]
pub async fn rescan_project(project_id: i64, state: State<'_, AppState>) -> Result<usize, String> {
    // Just delegate to scan_project for now
    scan_project(project_id, state).await
}

#[tauri::command]
pub async fn get_project_info(
    project_id: i64,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let db = state.db.as_ref();

    // Get the REQUESTED project — fall back to the active one only when the
    // caller passed an id that does not resolve.
    let project = db
        .get_project(project_id)
        .map_err(|e| format!("Failed to get project: {}", e))?
        .or_else(|| {
            db.get_active_project()
                .ok()
                .flatten()
                .filter(|p| p.id != project_id)
        })
        .ok_or("Project not found".to_string())?;

    println!(
        "[PROJECT] get_project_info called for project {}",
        project.id
    );

    // Get files count
    let files = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get project files: {}", e))?;

    // Self-heal: rescan if the index is empty but the root folder has files.
    if files.is_empty() {
        println!(
            "[PROJECT] Project {} has an empty index in get_project_info, self-healing...",
            project.id
        );
        if let Err(e) = ensure_project_indexed(db, &project).await {
            println!("[PROJECT] Self-heal scan failed: {}", e);
        }
    }

    // Re-read the index after the possible rescan.
    let file_count = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get updated files: {}", e))?;
    let mut ext_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for file in &file_count {
        if let Some(ext) = &file.extension {
            *ext_counts.entry(ext.clone()).or_insert(0) += 1;
        }
    }
    let file_count = file_count.len();

    // Detect project type based on common patterns
    let project_type = detect_project_type(&project.root_path);

    Ok(serde_json::json!({
        "id": project.id,
        "name": project.name,
        "root_path": project.root_path,
        "file_count": file_count,
        "extension_counts": ext_counts,
        "project_type": project_type,
        "created_at": project.created_at,
        "last_accessed_at": project.last_accessed_at,
    }))
}

#[tauri::command]
pub(crate) fn detect_project_type(root_path: &str) -> String {
    let path = PathBuf::from(root_path);

    // Check for common project markers
    let cargo_toml = path.join("Cargo.toml");
    let package_json = path.join("package.json");
    let requirements_txt = path.join("requirements.txt");
    let go_mod = path.join("go.mod");
    let pom_xml = path.join("pom.xml");
    let build_gradle = path.join("build.gradle");

    if cargo_toml.exists() {
        return "Rust".to_string();
    } else if package_json.exists() {
        return "JavaScript/Node.js".to_string();
    } else if requirements_txt.exists() {
        return "Python".to_string();
    } else if go_mod.exists() {
        return "Go".to_string();
    } else if pom_xml.exists() {
        return "Java/Maven".to_string();
    } else if build_gradle.exists() {
        return "Java/Gradle".to_string();
    }

    "Unknown".to_string()
}

pub(crate) fn scan_directory_incremental(
    base_path: &PathBuf,
    current_path: &PathBuf,
    project_id: i64,
    db: &crate::core::Database,
    exclusions: &HashSet<String>,
    existing_map: &std::collections::HashMap<String, i64>,
    file_count: &mut usize,
    new_files: &mut usize,
    updated_files: &mut usize,
) -> Result<(), String> {
    // Tolerant scan: skip bad entries instead of aborting the whole index.
    let entries = match fs::read_dir(current_path) {
        Ok(entries) => entries,
        Err(e) => {
            if current_path == base_path {
                return Err(format!(
                    "Failed to read directory {:?}: {}",
                    current_path, e
                ));
            }
            println!(
                "[PROJECT] Skipping unreadable directory {:?}: {}",
                current_path, e
            );
            return Ok(());
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                println!(
                    "[PROJECT] Skipping unreadable dir entry in {:?}: {}",
                    current_path, e
                );
                continue;
            }
        };
        let entry_path = entry.path();
        let file_name = entry.file_name().to_string_lossy().to_string();

        // Skip excluded directories and files
        if is_excluded(&file_name, exclusions) {
            continue;
        }

        if entry_path.is_dir() {
            // Recursively scan subdirectory
            scan_directory_incremental(
                base_path,
                &entry_path,
                project_id,
                db,
                exclusions,
                existing_map,
                file_count,
                new_files,
                updated_files,
            )?;
        } else {
            // Get file metadata — skip the file on error, keep scanning.
            let metadata = match entry.metadata() {
                Ok(m) => m,
                Err(e) => {
                    println!("[PROJECT] Skipping {:?}: metadata error: {}", entry_path, e);
                    continue;
                }
            };

            let relative_path = match entry_path
                .strip_prefix(base_path)
                .ok()
                .and_then(|p| p.to_str().map(|s| s.to_string()))
            {
                Some(p) => p.replace('\\', "/"),
                None => {
                    println!("[PROJECT] Skipping {:?}: invalid relative path", entry_path);
                    continue;
                }
            };

            let extension = entry_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_string());

            let modified_time_str = metadata.modified().ok().and_then(|t| {
                let duration = t.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some(duration.as_secs().to_string())
            });

            let size_bytes = Some(metadata.len() as i64);

            // Check if file already exists
            let mut needs_insert = !existing_map.contains_key(&relative_path);
            if let Some(&existing_id) = existing_map.get(&relative_path) {
                // File exists, check if it needs updating
                match db.get_file_by_path(project_id, &relative_path) {
                    Ok(Some(existing_file)) => {
                        // Update if size or modified time changed
                        let needs_update = existing_file.size_bytes != size_bytes
                            || existing_file.modified_time.as_deref()
                                != modified_time_str.as_deref();

                        if needs_update {
                            match db.update_project_file(
                                existing_id,
                                &relative_path,
                                size_bytes,
                                modified_time_str.as_deref(),
                                None,
                            ) {
                                Ok(_) => *updated_files += 1,
                                Err(e) => println!(
                                    "[PROJECT] Failed to update index for {:?}: {}",
                                    entry_path, e
                                ),
                            }
                        }
                    }
                    Ok(None) => {
                        // Indexed row vanished mid-scan: re-add below.
                        needs_insert = true;
                    }
                    Err(e) => {
                        println!(
                            "[PROJECT] Failed to lookup {:?} in index: {}",
                            entry_path, e
                        );
                        continue;
                    }
                }
            }

            if needs_insert {
                // New file (or missing row) — a failed insert must not kill the scan.
                match db.add_project_file(
                    project_id,
                    &relative_path,
                    &file_name,
                    extension.as_deref(),
                    size_bytes,
                    modified_time_str.as_deref(),
                    None, // sha256 calculated later if needed
                ) {
                    Ok(_) => *new_files += 1,
                    Err(e) => {
                        println!("[PROJECT] Failed to index {:?}: {}", entry_path, e);
                        continue;
                    }
                }
            }

            *file_count += 1;
        }
    }

    Ok(())
}

pub(crate) fn scan_directory_recursive(
    base_path: &PathBuf,
    current_path: &PathBuf,
    project_id: i64,
    db: &crate::core::Database,
    exclusions: &HashSet<String>,
    file_count: &mut usize,
) -> Result<(), String> {
    // Tolerant scan: a single bad entry (unreadable dir, non-UTF8 name,
    // failing metadata, DB error) must NEVER abort the whole index — that
    // used to leave projects with 0 files while the folder was full.
    let entries = match fs::read_dir(current_path) {
        Ok(entries) => entries,
        Err(e) => {
            if current_path == base_path {
                return Err(format!(
                    "Failed to read directory {:?}: {}",
                    current_path, e
                ));
            }
            println!(
                "[PROJECT] Skipping unreadable directory {:?}: {}",
                current_path, e
            );
            return Ok(());
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                println!(
                    "[PROJECT] Skipping unreadable dir entry in {:?}: {}",
                    current_path, e
                );
                continue;
            }
        };
        let entry_path = entry.path();
        // Lossy conversion instead of aborting on non-UTF8 names.
        let file_name = entry.file_name().to_string_lossy().to_string();

        // Skip excluded directories and files
        if is_excluded(&file_name, exclusions) {
            continue;
        }

        if entry_path.is_dir() {
            // Recursively scan subdirectory
            scan_directory_recursive(
                base_path,
                &entry_path,
                project_id,
                db,
                exclusions,
                file_count,
            )?;
        } else {
            // Get file metadata — skip the file on error, keep scanning.
            let metadata = match entry.metadata() {
                Ok(m) => m,
                Err(e) => {
                    println!("[PROJECT] Skipping {:?}: metadata error: {}", entry_path, e);
                    continue;
                }
            };

            let relative_path = match entry_path
                .strip_prefix(base_path)
                .ok()
                .and_then(|p| p.to_str().map(|s| s.to_string()))
            {
                Some(p) => p.replace('\\', "/"),
                None => {
                    println!("[PROJECT] Skipping {:?}: invalid relative path", entry_path);
                    continue;
                }
            };

            let extension = entry_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_string());

            let modified_time = metadata.modified().ok().and_then(|t| {
                let duration = t.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some(duration.as_secs().to_string())
            });

            let size_bytes = Some(metadata.len() as i64);

            // Skip files already indexed — a blind INSERT here used to
            // duplicate every row on each post-write rescan (there is no
            // UNIQUE constraint on (project_id, relative_path)). Refresh
            // size/mtime when they changed, insert only genuinely new files.
            match db.get_file_by_path(project_id, &relative_path) {
                Ok(Some(existing)) => {
                    let needs_update = existing.size_bytes != size_bytes
                        || existing.modified_time.as_deref() != modified_time.as_deref();
                    if needs_update {
                        if let Err(e) = db.update_project_file(
                            existing.id,
                            &relative_path,
                            size_bytes,
                            modified_time.as_deref(),
                            None,
                        ) {
                            println!(
                                "[PROJECT] Failed to update index for {:?}: {}",
                                entry_path, e
                            );
                        }
                    }
                    *file_count += 1;
                }
                Ok(None) => match db.add_project_file(
                    project_id,
                    &relative_path,
                    &file_name,
                    extension.as_deref(),
                    size_bytes,
                    modified_time.as_deref(),
                    None, // sha256 calculated later if needed
                ) {
                    Ok(_) => *file_count += 1,
                    Err(e) => println!("[PROJECT] Failed to index {:?}: {}", entry_path, e),
                },
                Err(e) => {
                    println!(
                        "[PROJECT] Failed to lookup {:?} in index: {}",
                        entry_path, e
                    );
                }
            }
        }
    }

    Ok(())
}

/// Self-healing index: when a project has 0 indexed files but a readable root
/// folder, rescan it on demand so tools recover instead of staying broken
/// forever. Throttled per project so a genuinely empty project is not
/// rescanned on every tool call.
pub(crate) async fn ensure_project_indexed(
    db: &crate::core::Database,
    project: &crate::core::Project,
) -> Result<(), String> {
    let files = db
        .get_project_files(project.id)
        .map_err(|e| format!("Failed to get project files: {}", e))?;
    if !files.is_empty() {
        return Ok(());
    }

    static LAST_ATTEMPT: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<i64, std::time::Instant>>,
    > = std::sync::OnceLock::new();
    let attempts =
        LAST_ATTEMPT.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    {
        let mut guard = attempts.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(last) = guard.get(&project.id) {
            if last.elapsed() < std::time::Duration::from_secs(60) {
                return Ok(());
            }
        }
        guard.insert(project.id, std::time::Instant::now());
    }

    let root_path = PathBuf::from(&project.root_path);
    if !root_path.is_dir() {
        return Ok(());
    }

    let exclusions: HashSet<String> = DEFAULT_EXCLUSIONS.iter().map(|s| s.to_string()).collect();
    let mut count = 0usize;
    match scan_directory_recursive(
        &root_path,
        &root_path,
        project.id,
        db,
        &exclusions,
        &mut count,
    ) {
        Ok(_) => {
            println!(
                "[PROJECT] Self-heal scan for project {} ({}): {} files indexed",
                project.id, project.name, count
            );
            Ok(())
        }
        Err(e) => {
            println!(
                "[PROJECT] Self-heal scan failed for project {}: {}",
                project.id, e
            );
            Err(e)
        }
    }
}

pub(crate) fn is_excluded(name: &str, exclusions: &HashSet<String>) -> bool {
    for pattern in exclusions {
        if pattern.starts_with('*') {
            // Wildcard pattern (e.g., *.pyc)
            let ext = pattern.trim_start_matches('*');
            if name.ends_with(ext) {
                return true;
            }
        } else {
            // Exact match (e.g., node_modules)
            if name == pattern {
                return true;
            }
        }
    }
    false
}


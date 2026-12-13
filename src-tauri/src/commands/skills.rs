// Skills commands — Tauri handlers for the skill management platform.
use crate::core::AppState;
use crate::skills::{ImportPreview, SkillDetail, SkillManager, SkillSummary};
use tauri::api::dialog::FileDialogBuilder;
use tauri::State;

fn mgr() -> &'static SkillManager {
    SkillManager::global()
}

/// List all skills with metadata (enabled flag included). Used by the
/// management page and the `/` skill menu in the composer.
#[tauri::command]
pub async fn skills_list(state: State<'_, AppState>) -> Result<Vec<SkillSummary>, String> {
    mgr().list_summaries(state.db.as_ref()).map_err(|e| e.to_string())
}

/// Full detail of one skill: metadata, raw SKILL.md, body, file tree.
#[tauri::command]
pub async fn skills_detail(
    skill_id: String,
    state: State<'_, AppState>,
) -> Result<SkillDetail, String> {
    mgr().get_detail(state.db.as_ref(), &skill_id).map_err(|e| e.to_string())
}

/// Read a resource file inside a skill (for the detail/editor views).
#[tauri::command]
pub async fn skills_read_file(
    skill_id: String,
    path: String,
) -> Result<String, String> {
    mgr().read_skill_file(&skill_id, &path).map_err(|e| e.to_string())
}

/// Write/create a resource file inside a skill.
#[tauri::command]
pub async fn skills_write_file(
    skill_id: String,
    path: String,
    content: String,
) -> Result<(), String> {
    mgr().write_skill_file(&skill_id, &path, &content).map_err(|e| e.to_string())
}

/// Delete a resource file inside a skill.
#[tauri::command]
pub async fn skills_delete_file(
    skill_id: String,
    path: String,
) -> Result<(), String> {
    mgr().delete_skill_file(&skill_id, &path).map_err(|e| e.to_string())
}

/// Create a new skill from SKILL.md content (`skill_id` may be nested,
/// e.g. "portfolio/3d" to create a sub-skill).
#[tauri::command]
pub async fn skills_create(
    skill_id: String,
    content: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    mgr().create_skill(state.db.as_ref(), &skill_id, &content).map_err(|e| e.to_string())
}

/// Overwrite an existing skill's SKILL.md.
#[tauri::command]
pub async fn skills_update(skill_id: String, content: String) -> Result<(), String> {
    mgr().update_skill(&skill_id, &content).map_err(|e| e.to_string())
}

/// Move a skill to the trash (recoverable manually under data/skills/.trash).
#[tauri::command]
pub async fn skills_delete(skill_id: String) -> Result<(), String> {
    mgr().delete_skill(&skill_id).map_err(|e| e.to_string())
}

/// Enable/disable a skill. Disabled skills are hidden from the model.
#[tauri::command]
pub async fn skills_set_enabled(
    skill_id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    mgr().set_enabled(state.db.as_ref(), &skill_id, enabled).map_err(|e| e.to_string())
}

/// Export a skill as a ZIP under data/exports/. Returns the file path.
#[tauri::command]
pub async fn skills_export(skill_id: String) -> Result<String, String> {
    mgr().export_skill(&skill_id)
        .map(|p| p.display().to_string())
        .map_err(|e| e.to_string())
}

/// Open the skill's folder in the OS file manager.
#[tauri::command]
pub async fn skills_reveal(skill_id: String) -> Result<(), String> {
    let dir = mgr().skill_dir(&skill_id).map_err(|e| e.to_string())?.display().to_string();
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ------------------------------------------------------------------
// Import
// ------------------------------------------------------------------

#[tauri::command]
pub async fn skills_import_preview_zip(path: String) -> Result<ImportPreview, String> {
    mgr().preview_zip(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn skills_import_preview_folder(path: String) -> Result<ImportPreview, String> {
    mgr().preview_folder(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn skills_import_preview_md(path: String) -> Result<ImportPreview, String> {
    mgr().preview_skill_md(&path).map_err(|e| e.to_string())
}

/// Install a previously previewed import. `overwrite` replaces existing
/// skills with the same id.
#[tauri::command]
pub async fn skills_install(
    token: String,
    overwrite: bool,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    mgr()
        .install_staged(state.db.as_ref(), &token, overwrite)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn skills_discard(token: String) -> Result<(), String> {
    mgr().discard_staged(&token).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------
// Active skills per conversation
// ------------------------------------------------------------------

/// Skills currently loaded for a conversation (the `/` menu state).
#[tauri::command]
pub async fn skills_list_active(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<SkillSummary>, String> {
    let ids = mgr()
        .active_ids(state.db.as_ref(), conversation_id)
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for id in ids {
        if let Ok(s) = mgr().get_summary(state.db.as_ref(), &id) {
            out.push(s);
        }
    }
    Ok(out)
}

/// Load a skill into a conversation (the `/skill` command).
#[tauri::command]
pub async fn skills_activate(
    conversation_id: i64,
    skill_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    mgr()
        .activate(state.db.as_ref(), conversation_id, &skill_id)
        .map_err(|e| e.to_string())
}

/// Unload a skill from a conversation.
#[tauri::command]
pub async fn skills_deactivate(
    conversation_id: i64,
    skill_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    mgr()
        .deactivate(state.db.as_ref(), conversation_id, &skill_id)
        .map_err(|e| e.to_string())
}

/// Force a catalog rescan (called by the UI after external changes).
#[tauri::command]
pub async fn skills_rescan() -> Result<usize, String> {
    mgr().invalidate();
    Ok(mgr().count())
}

// ------------------------------------------------------------------
// Remote catalog (skills-* GitHub releases)
// ------------------------------------------------------------------

use crate::skills::catalog::{CatalogSkill, CatalogStatus, SkillsCatalog};

fn catalog() -> &'static SkillsCatalog {
    SkillsCatalog::global()
}

/// Catalog sync state (source, version, last sync, entry count).
#[tauri::command]
pub async fn skills_catalog_status() -> Result<CatalogStatus, String> {
    let (_, status) = catalog().load().await;
    Ok(status)
}

/// Force a catalog resync from GitHub releases.
#[tauri::command]
pub async fn skills_catalog_sync() -> Result<CatalogStatus, String> {
    catalog().sync().await.map_err(|e| e.to_string())
}

/// List catalog entries merged with local install state (installed
/// version, update_available flag).
#[tauri::command]
pub async fn skills_catalog_list(
    state: State<'_, AppState>,
) -> Result<Vec<CatalogSkill>, String> {
    let (entries, _) = catalog().load().await;
    let installed: std::collections::HashMap<String, String> = mgr()
        .list_summaries(state.db.as_ref())
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|s| (s.id, s.version))
        .collect();
    Ok(entries
        .into_iter()
        .map(|entry| {
            let installed_version = installed.get(&entry.id).cloned();
            let installed = installed_version.is_some();
            let update_available = installed_version
                .as_deref()
                .map(|lv| crate::skills::catalog::version_newer(&entry.version, lv))
                .unwrap_or(false);
            CatalogSkill {
                entry,
                installed,
                installed_version,
                update_available,
            }
        })
        .collect())
}

/// Resolve a catalog logo/media reference to a data: URL.
#[tauri::command]
pub async fn skills_catalog_media(reference: String) -> Result<String, String> {
    catalog()
        .media_data_url(&reference)
        .await
        .map_err(|e| e.to_string())
}

/// Download a catalog skill bundle (sha256-verified) and install it
/// through the regular import pipeline. `overwrite` replaces an
/// existing skill with the same id.
#[tauri::command]
pub async fn skills_catalog_install(
    id: String,
    overwrite: bool,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let db = state.db.as_ref();
    match catalog().install(mgr(), db, &id, overwrite).await {
        Ok(ids) => {
            if let Ok(entry) = catalog().entry(&id) {
                let tag = catalog().cache_tag();
                for sid in &ids {
                    let _ = db.record_component_install(
                        "skill",
                        sid,
                        &entry.name,
                        &entry.version,
                        "catalog",
                        tag.as_deref(),
                        None,
                        Some(&format!("skills catalog: {}", entry.id)),
                    );
                }
            }
            Ok(ids)
        }
        Err(e) => {
            let msg = e.to_string();
            let _ = db.record_component_failure("skill", &id, "", &msg);
            Err(msg)
        }
    }
}

// ------------------------------------------------------------------
// File pickers (import sources)
// ------------------------------------------------------------------

/// Pick one or more skill packages (.zip archives or SKILL.md files).
/// Returns an empty vec when the user cancels.
#[tauri::command]
pub async fn skills_pick_files() -> Result<Vec<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    FileDialogBuilder::new()
        .set_title("Import skills")
        .add_filter("Skill packages", &["zip", "md"])
        .pick_files(move |paths| {
            let _ = tx.send(paths);
        });
    match rx.recv().map_err(|e| e.to_string())? {
        Some(paths) => Ok(paths
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect()),
        None => Ok(vec![]),
    }
}

/// Pick a folder to scan for SKILL.md files. Returns "" on cancel.
#[tauri::command]
pub async fn skills_pick_folder() -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    FileDialogBuilder::new()
        .set_title("Import skills from folder")
        .pick_folder(move |path| {
            let _ = tx.send(path);
        });
    match rx.recv().map_err(|e| e.to_string())? {
        Some(p) => Ok(p.to_string_lossy().to_string()),
        None => Ok(String::new()),
    }
}

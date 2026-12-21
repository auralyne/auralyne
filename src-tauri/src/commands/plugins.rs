// Plugin commands — tools, packs and catalog for the marketplace
// "Ajouter un plugin" flow.
use crate::core::AppState;
use crate::plugins::{catalog, packs, tools};
use tauri::api::dialog::FileDialogBuilder;
use tauri::State;

// ------------------------------------------------------------------
// Tools
// ------------------------------------------------------------------

#[tauri::command]
pub async fn plugins_tools_list() -> Result<Vec<tools::PluginToolInfo>, String> {
    Ok(tools::list_tools())
}

#[tauri::command]
pub async fn plugins_tool_set_enabled(
    id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    tools::set_enabled(&id, enabled).map_err(|e| e.to_string())?;
    tools::sync_registry_for_state(state.inner()).await;
    Ok(())
}

#[tauri::command]
pub async fn plugins_tool_delete(
    id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    tools::delete_tool(&id).map_err(|e| e.to_string())?;
    tools::sync_registry_for_state(state.inner()).await;
    Ok(())
}

#[tauri::command]
pub async fn plugins_tool_preview(path: String) -> Result<tools::ToolImportPreview, String> {
    tools::preview_tool_source(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn plugins_tool_install(
    token: String,
    overwrite: bool,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let mut taken = tools::installed_tool_ids();
    {
        let client = state.llama.lock().await;
        for t in client.get_tools() {
            taken.insert(t.name.clone());
        }
    }
    let installed = tools::install_tool_staged(&token, overwrite, &taken)
        .map_err(|e| e.to_string())?;
    tools::sync_registry_for_state(state.inner()).await;
    Ok(installed)
}

#[tauri::command]
pub async fn plugins_tool_discard(token: String) -> Result<(), String> {
    tools::discard_tool_staged(&token).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------
// Packs
// ------------------------------------------------------------------

#[tauri::command]
pub async fn plugins_pack_list() -> Result<Vec<packs::PluginPackInfo>, String> {
    Ok(packs::list_packs())
}

#[tauri::command]
pub async fn plugins_pack_preview(path: String) -> Result<packs::PackPreview, String> {
    packs::preview_pack_source(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn plugins_pack_install(
    token: String,
    overwrite: bool,
    state: State<'_, AppState>,
) -> Result<packs::PluginPackInfo, String> {
    let mut taken = tools::installed_tool_ids();
    {
        let client = state.llama.lock().await;
        for t in client.get_tools() {
            taken.insert(t.name.clone());
        }
    }
    packs::install_pack_staged(
        &packs::PackHost::from_state(state.inner()),
        &token,
        overwrite,
        &taken,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn plugins_pack_delete(
    id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    packs::delete_pack(&packs::PackHost::from_state(state.inner()), &id)
        .await
        .map_err(|e| e.to_string())
}

// ------------------------------------------------------------------
// Catalog
// ------------------------------------------------------------------

#[tauri::command]
pub async fn plugins_catalog_list(
    state: State<'_, AppState>,
) -> Result<Vec<catalog::CatalogEntry>, String> {
    catalog::list_entries(&catalog::CatalogHost::from_state(state.inner()))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn plugins_catalog_install(
    id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    catalog::install_entry(&catalog::CatalogHost::from_state(state.inner()), &id)
        .await
        .map_err(|e| e.to_string())
}

/// Remove a kind="extension" payload (native components, venv included).
/// The extension's own teardown runs first (stops any live session).
#[tauri::command]
pub async fn plugins_extension_uninstall(id: String) -> Result<(), String> {
    crate::freefall::commands::uninstall_extension(&id)
        .await
        .map_err(|e| e.to_string())
}

// ------------------------------------------------------------------
// File pickers (plugin sources)
// ------------------------------------------------------------------

/// Pick plugin packages (.zip archives). Returns [] on cancel.
#[tauri::command]
pub async fn plugins_pick_files() -> Result<Vec<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    FileDialogBuilder::new()
        .set_title("Importer un plugin")
        .add_filter("Plugins", &["zip"])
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

/// Pick a plugin folder. Returns "" on cancel.
#[tauri::command]
pub async fn plugins_pick_folder() -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    FileDialogBuilder::new()
        .set_title("Importer un plugin depuis un dossier")
        .pick_folder(move |path| {
            let _ = tx.send(path);
        });
    match rx.recv().map_err(|e| e.to_string())? {
        Some(p) => Ok(p.to_string_lossy().to_string()),
        None => Ok(String::new()),
    }
}

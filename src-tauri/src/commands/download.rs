use crate::core::AppState;
use tauri::State;

#[tauri::command]
pub async fn start_download(
    url: String,
    filename: String,
    expected_hash: Option<String>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let models_dir = state.models_dir.lock().await;
    let dest_path = models_dir.join(&filename);
    drop(models_dir);

    let manager = &state.download_manager;

    match manager
        .start_download(&app, url, dest_path, filename, expected_hash)
        .await
    {
        Ok(id) => Ok(id),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub async fn get_download_state(
    id: String,
    state: State<'_, AppState>,
) -> Result<crate::downloads::DownloadState, String> {
    let manager = &state.download_manager;
    match manager.get_download(&id).await {
        Some(state) => Ok(state),
        None => Err("Download not found".to_string()),
    }
}

#[tauri::command]
pub async fn get_all_downloads(
    state: State<'_, AppState>,
) -> Result<Vec<crate::downloads::DownloadState>, String> {
    let manager = &state.download_manager;
    Ok(manager.get_all_downloads().await)
}

#[tauri::command]
pub async fn cancel_download(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let manager = &state.download_manager;
    manager.cancel_download(&id).await
}

#[tauri::command]
pub async fn retry_download(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let manager = &state.download_manager;
    manager.retry_download(&app, &id).await
}

#[tauri::command]
pub async fn remove_download(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let manager = &state.download_manager;
    manager.remove_download(&id).await;
    Ok(())
}

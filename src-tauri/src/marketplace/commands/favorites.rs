use super::*;
use crate::marketplace::favorites::Favorite;
use crate::core::AppState;
use tauri::State;
// ---------- favorites ----------

#[tauri::command]
pub async fn mp_favorites_list(state: State<'_, AppState>) -> Result<Vec<Favorite>, String> {
    Ok(mp_state(&state).favorites.list())
}

#[tauri::command]
pub async fn mp_favorite_add(state: State<'_, AppState>, favorite: Favorite) -> Result<(), String> {
    // sanitize id: must look like catalog:.. or hf:owner/name
    let id = favorite.id.trim();
    if !(id.starts_with("catalog:") || id.starts_with("hf:")) || id.len() > 300 {
        return Err("Invalid favorite id".into());
    }
    mp_state(&state).favorites.add(Favorite {
        id: id.to_string(),
        name: favorite.name.chars().take(200).collect(),
        source: favorite.source,
        added_at: chrono::Utc::now().to_rfc3339(),
        quant: favorite.quant,
    }).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mp_favorite_remove(state: State<'_, AppState>, id: String) -> Result<(), String> {
    mp_state(&state).favorites.remove(&id).map_err(|e| e.to_string())
}


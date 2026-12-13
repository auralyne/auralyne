// Release & Update Manager commands — registry of installed components
// and install/update history shared by every catalog channel
// (skills, MCPs, plugins).
use crate::core::AppState;
use tauri::{AppHandle, Manager, State};

/// All registered components, optionally filtered by kind
/// ('skill' | 'mcp' | 'plugin').
#[tauri::command]
pub fn updates_components_list(
    kind: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    state
        .db
        .list_installed_components(kind.as_deref())
        .map_err(|e| e.to_string())
}

/// Recent install/update history across all channels (newest first).
#[tauri::command]
pub fn updates_history(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    state
        .db
        .component_history(limit.unwrap_or(100))
        .map_err(|e| e.to_string())
}

// ------------------------------------------------------------------
// Silent startup channel sync — every catalog channel checks its
// `*-*` release prefix once at launch and installs what is new.
// ------------------------------------------------------------------

/// Grace period before touching the network: lets the UI paint and
/// avoids competing with first-launch runtime/model work. Kept short —
/// the three catalogs are small (≈3.5 MB total) and every channel runs
/// concurrently, so the whole pass finishes within seconds.
const STARTUP_DELAY: std::time::Duration = std::time::Duration::from_secs(5);

/// Escape hatch for offline/dev runs: `AURALYNE_DISABLE_CHANNEL_SYNC=1`.
fn channel_sync_disabled() -> bool {
    std::env::var("AURALYNE_DISABLE_CHANNEL_SYNC").is_ok()
}

/// Event emitted to the frontend when a content channel finished a
/// background sync — open panels listen and refresh their lists.
const CONTENT_SYNC_EVENT: &str = "auralyne-content-sync";

fn emit_content_sync(app: &AppHandle, channel: &str) {
    let _ = app.emit_all(CONTENT_SYNC_EVENT, serde_json::json!({ "channel": channel }));
}

/// Spawn the background startup sync. Called once from each
/// `tauri::Builder::setup` (with and without a loaded model).
pub fn spawn_startup_channel_sync(app: AppHandle, state: &AppState) {
    if channel_sync_disabled() {
        return;
    }
    let db = state.db.clone();
    let llama = state.llama.clone();
    let mcp = state.mcp_manager.clone();
    let marketplace = state.marketplace.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;

        // All three channels run concurrently — each is independent
        // (own release tag, own cache) and the slowest one (models,
        // ~3 MB zip) no longer delays the others.
        let models = {
            let app = app.clone();
            let marketplace = marketplace.clone();
            async move {
                // Model catalog — full sync only when the catalog
                // release changed (avoids refetching ~1000 descriptors).
                match marketplace.catalog.sync_if_release_changed().await {
                    Ok(Some(status)) => {
                        println!(
                            "[UPDATES] model catalog synced to {}",
                            status.version.as_deref().unwrap_or("?")
                        );
                        emit_content_sync(&app, "models");
                    }
                    Ok(None) => println!("[UPDATES] model catalog already current"),
                    Err(e) => println!("[UPDATES] model catalog sync failed: {}", e),
                }
            }
        };
        let skills = {
            let app = app.clone();
            async move {
                // Skills catalog — sync ONLY: downloads the catalog zip
                // (index + descriptors + logos) so the catalog browses
                // offline. Skill bundles are installed exclusively
                // through the catalog UI's install button — never
                // automatically.
                sync_skills_catalog(&app).await;
            }
        };
        let mcps = {
            let app = app.clone();
            let db = db.clone();
            let mcp = mcp.clone();
            let llama = llama.clone();
            async move {
                // Official MCP connectors — install the ones not
                // present yet; existing connectors are never
                // overwritten (they may carry user secrets).
                let host = crate::plugins::catalog::CatalogHost {
                    db: db.as_ref(),
                    mcp: mcp.as_ref(),
                    llama: &llama,
                };
                let installed =
                    crate::plugins::catalog::auto_install_official_mcp(&host).await;
                if installed > 0 {
                    println!("[UPDATES] auto-installed {} MCP connector(s)", installed);
                    emit_content_sync(&app, "mcps");
                }
            }
        };
        tokio::join!(models, skills, mcps);
    });
}

/// Sync the skills catalog when its release changed. Downloads only
/// the catalog zip — skill bundles stay inside the cache and are
/// installed exclusively via `skills_catalog_install` (user click).
async fn sync_skills_catalog(app: &AppHandle) {
    let catalog = crate::skills::catalog::SkillsCatalog::global();
    match catalog.sync_if_release_changed().await {
        Ok(Some(status)) => {
            println!(
                "[UPDATES] skills catalog synced to {}",
                status.version.as_deref().unwrap_or("?")
            );
            emit_content_sync(app, "skills");
        }
        Ok(None) => println!("[UPDATES] skills catalog already current"),
        Err(e) => println!("[UPDATES] skills catalog sync failed: {}", e),
    }
}

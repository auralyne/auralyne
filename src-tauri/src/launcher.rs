//! Startup launcher — a small always-on-top splash window that stays up
//! while Auralyne prepares everything the main window needs:
//!
//!   1. connectivity check (Google ping — offline skips every network step)
//!   2. model catalog release sync
//!   3. skills catalog release sync
//!   4. official MCP connector sync
//!   5. llama.cpp runtime update check + download + activation
//!   6. reveal the main window with caches/catalogs/runtime already warm
//!
//! Steps run strictly one at a time so modest hardware isn't hit by
//! parallel downloads. The app self-update channel keeps its own
//! background check (`updater::start_update_check`) — app updates are
//! detected and offered, never force-applied here.
//!
//! Escape hatch: `AURALYNE_DISABLE_LAUNCHER=1` falls back to the legacy
//! path (hidden window + background channel sync).

use crate::core::{AppState, Database, LlamaClient, McpManager};
use std::sync::Arc;
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex as TokioMutex;

const STEP_EVENT: &str = "auralyne-launcher-step";
const DONE_EVENT: &str = "auralyne-launcher-done";

/// Hard ceiling for the whole pipeline — a stuck download must never
/// keep the user staring at the splash forever.
const PIPELINE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15 * 60);

pub fn disabled() -> bool {
    std::env::var("AURALYNE_DISABLE_LAUNCHER").is_ok()
}

fn emit_step(app: &AppHandle, label: &str) {
    let _ = app.emit_all(STEP_EVENT, serde_json::json!({ "label": label }));
}

fn emit_progress(app: &AppHandle, label: &str, pct: Option<u8>) {
    let _ = app.emit_all(
        STEP_EVENT,
        serde_json::json!({ "label": label, "pct": pct }),
    );
}

/// Google connectivity probe as requested: a 204 from generate_204 means
/// the network is up. Falls back to the GitHub API since that is the
/// only host the pipeline actually needs.
async fn network_available() -> bool {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .user_agent("Auralyne-Launcher")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    for url in [
        "https://www.google.com/generate_204",
        "https://api.github.com/zen",
    ] {
        match client.get(url).send().await {
            Ok(r) if r.status().is_success() || r.status().as_u16() == 204 => return true,
            _ => continue,
        }
    }
    false
}

/// Build the splash window (small centered tile, no decorations).
fn build_splash(app: &AppHandle) -> Option<tauri::Window> {
    match tauri::WindowBuilder::new(
        app,
        "splash",
        tauri::WindowUrl::App("splash.html".into()),
    )
    .title("Auralyne")
    .inner_size(320.0, 320.0)
    .min_inner_size(320.0, 320.0)
    .max_inner_size(320.0, 320.0)
    .decorations(false)
    .always_on_top(true)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .center()
    .visible(true)
    .skip_taskbar(true)
    .build()
    {
        Ok(w) => {
            // Rounded corners like every other borderless window — the
            // splash is fixed-size so it can never be maximized.
            crate::window_corners::apply(&w);
            Some(w)
        }
        Err(e) => {
            crate::logging::log_error_backend(&format!("[Launcher] splash window failed: {}", e));
            None
        }
    }
}

/// Create the splash and run the sequential preparation pipeline, then
/// swap splash → main window. Called once from each `setup` branch.
pub fn start(app: AppHandle, state: &AppState) {
    let splash = build_splash(&app);

    let db = state.db.clone();
    let llama = state.llama.clone();
    let mcp = state.mcp_manager.clone();
    let marketplace = state.marketplace.clone();

    tauri::async_runtime::spawn(async move {
        let result = tokio::time::timeout(PIPELINE_TIMEOUT, async {
            run_pipeline(&app, &db, &llama, &mcp, &marketplace).await;
        })
        .await;
        if result.is_err() {
            crate::logging::log_error_backend("[Launcher] pipeline timed out — opening app anyway");
        }

        // Hand off: splash out, main window in, frontend unblocked.
        if let Some(w) = &splash {
            let _ = w.close();
        }
        if let Some(main) = app.get_window("main") {
            let _ = main.show();
            let _ = main.set_focus();
            // Same contract the old spawn_show_window_when_settled kept:
            // the frontend holds entrance choreography until this fires.
            let _ = main.emit("auralyne-window-shown", ());
        }
        let _ = app.emit_all(DONE_EVENT, ());
    });
}

async fn run_pipeline(
    app: &AppHandle,
    db: &Arc<Database>,
    llama: &Arc<TokioMutex<LlamaClient>>,
    mcp: &Arc<McpManager>,
    marketplace: &Arc<crate::marketplace::state::MarketplaceState>,
) {
    // 1 — connectivity. Offline: skip every network step; caches below
    // already load from disk when the catalogs sync finds nothing new.
    emit_step(app, "Checking connection…");
    if !network_available().await {
        emit_step(app, "Offline — loading cached content…");
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        emit_step(app, "Ready");
        return;
    }

    // 2 — model catalog (full resync only when the release changed).
    emit_step(app, "Checking model catalog…");
    match tokio::time::timeout(
        std::time::Duration::from_secs(180),
        marketplace.catalog.sync_if_release_changed(),
    )
    .await
    {
        Ok(Ok(Some(status))) => {
            crate::logging::log_info_backend(&format!(
                "[Launcher] model catalog synced to {}",
                status.version.as_deref().unwrap_or("?")
            ));
            emit_step(app, "Model catalog updated");
        }
        Ok(Ok(None)) => emit_step(app, "Model catalog up to date"),
        Ok(Err(e)) => {
            crate::logging::log_info_backend(&format!("[Launcher] model catalog sync failed: {}", e));
            emit_step(app, "Model catalog unavailable — using cache");
        }
        Err(_) => emit_step(app, "Model catalog sync timed out — using cache"),
    }
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;

    // 3 — skills catalog.
    emit_step(app, "Checking skills…");
    {
        let catalog = crate::skills::catalog::SkillsCatalog::global();
        match tokio::time::timeout(
            std::time::Duration::from_secs(120),
            catalog.sync_if_release_changed(),
        )
        .await
        {
            Ok(Ok(Some(status))) => {
                crate::logging::log_info_backend(&format!(
                    "[Launcher] skills catalog synced to {}",
                    status.version.as_deref().unwrap_or("?")
                ));
                emit_step(app, "Skills updated");
            }
            Ok(Ok(None)) => emit_step(app, "Skills up to date"),
            Ok(Err(e)) => {
                crate::logging::log_info_backend(&format!("[Launcher] skills sync failed: {}", e));
                emit_step(app, "Skills unavailable — using cache");
            }
            Err(_) => emit_step(app, "Skills sync timed out — using cache"),
        }
    }
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;

    // 4 — official MCP connectors (installs missing ones only).
    emit_step(app, "Checking MCP connectors…");
    {
        let host = crate::plugins::catalog::CatalogHost {
            db: db.as_ref(),
            mcp: mcp.as_ref(),
            llama,
        };
        match tokio::time::timeout(
            std::time::Duration::from_secs(180),
            crate::plugins::catalog::auto_install_official_mcp(&host),
        )
        .await
        {
            Ok(n) if n > 0 => {
                crate::logging::log_info_backend(&format!(
                    "[Launcher] auto-installed {} MCP connector(s)",
                    n
                ));
                emit_step(app, "MCP connectors updated");
            }
            Ok(_) => emit_step(app, "MCP connectors up to date"),
            Err(_) => emit_step(app, "MCP sync timed out — using cache"),
        }
    }
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;

    // 5 — llama.cpp runtime: check → download if newer → activate, then
    // the runtime is ready for the lazy server spawn on first message.
    emit_step(app, "Checking llama.cpp runtime…");
    if let Some(rt) = crate::runtime::manager() {
        // Live progress: the runtime manager reports download bytes —
        // mirror them onto the splash as a percentage.
        let app_prog = app.clone();
        let progress_task = tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                let st = crate::runtime::manager().map(|m| m.status());
                let Some(st) = st else { break };
                match st.state {
                    crate::runtime::RuntimeState::Downloading
                    | crate::runtime::RuntimeState::Verifying
                    | crate::runtime::RuntimeState::Extracting
                    | crate::runtime::RuntimeState::Activating
                    | crate::runtime::RuntimeState::Cleaning => {
                        let pct = if st.total_bytes > 0 {
                            Some(((st.downloaded_bytes * 100) / st.total_bytes).min(100) as u8)
                        } else {
                            None
                        };
                        emit_progress(
                            &app_prog,
                            "Downloading llama.cpp runtime…",
                            pct,
                        );
                    }
                    crate::runtime::RuntimeState::Checking => {
                        emit_step(&app_prog, "Checking llama.cpp runtime…");
                    }
                    _ => break,
                }
            }
        });

        let check = tokio::time::timeout(
            std::time::Duration::from_secs(15 * 60),
            rt.clone().check_for_update_awaited(app.clone()),
        )
        .await;
        progress_task.abort();
        match check {
            Ok(()) => {
                let st = rt.status();
                crate::logging::log_info_backend(&format!(
                    "[Launcher] runtime state after check: {:?}",
                    st.state
                ));
                emit_step(app, "Runtime ready");
            }
            Err(_) => emit_step(app, "Runtime check timed out — continuing anyway"),
        }
    } else {
        emit_step(app, "Runtime unavailable — continuing anyway");
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    emit_step(app, "Ready");
    let _ = app.emit_all(DONE_EVENT, ());
}

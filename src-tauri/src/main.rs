#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod codefix;
mod commands;
mod content_sync;
mod context_budget;
mod conversation_cycles;
mod conversation_summary;
mod credentials;
mod documents;
mod downloads;
mod edit_engine;
mod file_safety;
mod freefall;
mod gpu;
mod launcher;
mod logging;
mod marketplace;
mod mcp;
mod media;
mod models;
mod net;
mod notifications;
mod paste_vault;
mod permissions;
mod paths;
mod plugins;
mod providers;
mod runtime;
mod updater;
mod secrets;
mod skills;
mod tool_prefs;
mod core;
mod system;
mod taskflow;
mod telemetry;
mod vision;
mod web;

use core::*;
use std::path::PathBuf;
// use system::hardware::detect_hardware; // Unused import
use commands::{
    attachment, conversation, download, message, model, project, settings, system as sys_commands,
    transfer, web as web_commands, workspace,
};
use tauri::Manager;

mod window_state;
mod window_corners;
mod bootstrap;
mod builtin_tools;

use window_state::*;
use bootstrap::*;
use builtin_tools::*;

#[tauri::command]
fn store_token(token: String) -> std::result::Result<bool, String> {
    credentials::store_token(&token)
}

#[tauri::command]
fn retrieve_token() -> std::result::Result<String, String> {
    credentials::retrieve_token()
}

#[tauri::command]
fn delete_token() -> std::result::Result<bool, String> {
    credentials::delete_token()
}

/// Ensure llama-server does not outlive the app. When the client lock is
/// free we go through `LlamaClient::stop_server` (graceful child kill +
/// image-name sweep, same as the idle watchdog). When a generation holds
/// the lock we still hard-kill by image name — the process is exiting.
fn shutdown_llama_server(llama: std::sync::Arc<tokio::sync::Mutex<LlamaClient>>) {
    match llama.try_lock() {
        Ok(client) => match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => {
                rt.block_on(async move {
                    let _ = client.stop_server().await;
                });
            }
            Err(_) => kill_llama_server_image(),
        },
        Err(_) => kill_llama_server_image(),
    }
}

/// Image-name kill equivalent to the fallback inside `stop_server`.
fn kill_llama_server_image() {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/IM", "llama-server.exe", "/T"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("pkill")
            .args(["-x", llama_server_binary_name()])
            .output();
    }
}

/// The window is created hidden (`visible: false` in tauri.conf.json) so
/// automatic startup work — the llama.cpp runtime update check/download
/// above all — finishes before anything is painted. Poll the runtime
/// state and reveal the window once no check/download/extract/activate
/// work is in flight. PendingActivation counts as settled: the download
/// itself is done and the wizard knows how to activate it.
fn spawn_show_window_when_settled(window: tauri::Window) {
    std::thread::spawn(move || {
        // Give check_for_update a moment to leave its initial state.
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30 * 60);
        loop {
            // Only states where work is actively flowing count as busy.
            // Checking/UpdateAvailable are idle-waiting states — an
            // available update can sit there forever waiting for the user
            // inside the wizard, which used to keep the window hidden
            // until the deadline. The window must appear so the user can
            // act on it.
            let busy = runtime::manager()
                .map(|m| {
                    matches!(
                        m.status().state,
                        runtime::RuntimeState::Downloading
                            | runtime::RuntimeState::Verifying
                            | runtime::RuntimeState::Extracting
                            | runtime::RuntimeState::Activating
                            | runtime::RuntimeState::Cleaning
                    )
                })
                .unwrap_or(false);
            if !busy || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        let _ = window.show();
        let _ = window.set_focus();
        // Let the frontend know the surface is finally visible: the
        // onboarding wizard holds its entrance choreography until this
        // fires so the animation is never spent on a hidden window.
        let _ = window.emit_all("auralyne-window-shown", ());
    });
}

/// Restore the saved window geometry, but only when it still lands
/// mostly on a connected monitor — stale coordinates (unplugged
/// display, changed resolution, monitor moved) would otherwise pin the
/// window off-screen or into a corner.
fn restore_window_position(window: &tauri::Window) {
    // Center unconditionally first: `center: true` in the config is not
    // reliable for a window created hidden, and without this the app
    // can open pinned to the top-left corner.
    let _ = window.center();
    let state = match load_window_state() {
        Some(s) => s,
        None => {
            logging::log_info_window("No saved state, window centered");
            return;
        }
    };

    // Restore the saved size when sane (resizable window).
    if state.width >= 320 && state.height >= 240 {
        let _ = window.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
            state.width, state.height,
        )));
    }
    let (ww, wh) = window
        .outer_size()
        .map(|s| (s.width as i32, s.height as i32))
        .unwrap_or((state.width as i32, state.height as i32));

    // Pick the monitor with the largest overlap with the saved rect.
    let mons = window.available_monitors().unwrap_or_default();
    let overlap = |x: i32, y: i32, m: &tauri::Monitor| -> i64 {
        let p = m.position();
        let s = m.size();
        let ix = (x + ww).min(p.x + s.width as i32) - x.max(p.x);
        let iy = (y + wh).min(p.y + s.height as i32) - y.max(p.y);
        if ix > 0 && iy > 0 { ix as i64 * iy as i64 } else { 0 }
    };
    let mut best: Option<(i64, tauri::Monitor)> = None;
    for m in &mons {
        let area = overlap(state.x, state.y, m);
        if best.as_ref().map_or(true, |(a, _)| area > *a) {
            best = Some((area, m.clone()));
        }
    }

    let win_area = ww.max(1) as i64 * wh.max(1) as i64;
    let mut placed = false;
    if let Some((area, mon)) = best {
        // Accept when ≥20% of the window is visible, or its center is
        // inside a monitor (covers huge windows on small displays).
        let cx = state.x + ww / 2;
        let cy = state.y + wh / 2;
        let p = mon.position();
        let s = mon.size();
        let center_inside = cx >= p.x
            && cx < p.x + s.width as i32
            && cy >= p.y
            && cy < p.y + s.height as i32;
        if area * 5 >= win_area || center_inside {
            // Clamp inside the monitor so the whole window stays usable
            // (8px margin keeps it off the taskbar edge).
            let (mx, my) = (p.x, p.y);
            let (mw, mh) = (s.width as i32, s.height as i32);
            let max_x = (mx + mw - ww - 8).max(mx + 8);
            let max_y = (my + mh - wh - 8).max(my + 8);
            let nx = state.x.clamp(mx + 8, max_x);
            let ny = state.y.clamp(my + 8, max_y);
            logging::log_info_window(&format!(
                "Restoring position: x={}, y={} (was {}, {})",
                nx, ny, state.x, state.y
            ));
            let _ = window.set_position(tauri::Position::Physical(
                tauri::PhysicalPosition::new(nx, ny),
            ));
            placed = true;
        }
    }
    if !placed {
        logging::log_info_window("Saved position off-screen, keeping centered window");
    }
    if state.maximized {
        let _ = window.maximize();
    }
}

fn main() {
    logging::log_info_backend("Starting Auralyne with llama.cpp backend only");

    // A downloaded app update is pending: back up the current binaries,
    // hand off to the silent installer and exit before anything else runs.
    updater::maybe_apply_pending_update();

    // Sweep any orphaned llama-server before the backend comes up: clean
    // exits kill it, but crashes and pre-fix update handoffs (process::exit
    // skipped the shutdown path) leave one squatting on :8080 with a stale
    // runtime/API key — the health check would report 'ready' against the
    // zombie and then flap into "llama.cpp unreachable" errors.
    updater::kill_llama_server_for_update();

    // Materialize bundled core skills and sweep stale import staging dirs.
    crate::skills::SkillManager::global().cleanup_staging();
    crate::plugins::PluginManager::global().cleanup_staging();
    // Staged media (file:// attachments) is transient — wipe leftovers.
    crate::vision::cleanup_media_staging();

    // Resolve the application data directory. The project root is located by
    // walking up from the executable and the working directory looking for the
    // marker layout (package.json + src-tauri + data). This prevents the
    // database from silently switching between the several auralyne.db copies
    // scattered in the repo when the app is launched from different cwds.
    let base_dir = std::env::current_dir().unwrap();
    let app_data_dir = resolve_app_data_dir(&base_dir);

    // Create data directory if it doesn't exist
    if !app_data_dir.exists() {
        std::fs::create_dir_all(&app_data_dir).expect("Failed to create data directory");
    }

    // Persistent log file next to the database — the GUI-subsystem exe has
    // no console, so println! alone loses every diagnostic.
    logging::init_file_logging(&app_data_dir);

    // Runtime perf cache (measured decode tok/s per GPU+runtime+arch) —
    // JSON next to auralyne.db, feeds backend/runtime ranking.
    gpu::perf_cache::init(&app_data_dir);

    // Initialize database path in data directory (outside src-tauri)
    let db_path = app_data_dir.join("auralyne.db");

    logging::log_info_backend(&format!("Database path: {:?}", db_path));

    // Initialize paths — anchored to the resolved project root so launching
    // from any working directory finds llama.cpp and the models dir.
    let project_root = app_data_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| base_dir.join(".."));

    // Runtime Update Manager: activate any pending llama.cpp runtime BEFORE
    // resolving llama_path, then pick managed-active or legacy fallback.
    // Returns the effective llama_path for this session — the active runtime
    // is never modified while the app runs.
    let llama_path = runtime::init(&app_data_dir, &project_root);
    // Packaged builds keep models under the app-data dir next to the
    // database/runtime; dev builds keep the legacy project llama.cpp tree.
    #[cfg(not(debug_assertions))]
    let default_models_dir = {
        let dir = app_data_dir.join("models");
        let _ = std::fs::create_dir_all(&dir);
        dir
    };
    #[cfg(debug_assertions)]
    let default_models_dir = project_root
        .join("llama.cpp")
        .join("models")
        .join("models")
        .canonicalize()
        .unwrap_or_else(|_| project_root.join("models"));

    // User-configured models directory (Settings) wins over the platform
    // default. Read it straight from the DB before any model work happens
    // so downloads, imports and discovery all share one root.
    let models_dir = crate::core::Database::new(db_path.clone())
        .ok()
        .and_then(|db| db.get_user_settings().ok())
        .map(|s| s.models_dir.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| default_models_dir.clone());
    let _ = std::fs::create_dir_all(&models_dir);

    logging::log_info_backend(&format!("llama.cpp path: {:?}", llama_path));
    logging::log_info_backend(&format!("Models directory: {:?}", models_dir));

    // Check if local models exist
    let local_models = discover_local_models(&models_dir);

    if local_models.is_empty() {
        logging::log_info_backend(&format!(
            "No local models found. Application will start in 'No model available' state."
        ));

        // Initialize database only (no llama.cpp)
        let db = Database::new(db_path.clone()).expect("Failed to initialize database");

        // Create minimal app state without llama client
        let model_downloader = ModelDownloader::new(models_dir.clone(), default_models_dir.clone());
        let app_state = AppState::new_without_llama(
            db,
            model_downloader,
            llama_path.clone(),
            app_data_dir.clone(),
        );

        // Register built-in tools on the placeholder client: switch_model
        // carries the registry over to the real LlamaClient, so tools must
        // be populated even when no model is present at launch.
        register_builtin_tools(&app_state);
        app_state.tool_executor.set_media(app_state.media.clone());
        // Media idle reaper: stops sd-server after N min without jobs.
        {
            let media = app_state.media.clone();
            tauri::async_runtime::spawn(async move {
                media.idle_reaper().await;
            });
        }
        // Lets background provisioning (REA runtime) re-sync MCP tools.
        mcp::rea_bootstrap::set_llama_handle(app_state.llama.clone());
        // Register enabled plugin tools (scripted tools from data/plugins).
        {
            let llama = app_state.llama.clone();
            tauri::async_runtime::spawn(async move {
                plugins::tools::sync_registry(&llama).await;
            });
        }
        // Start enabled MCP connectors, then expose their tools to the model.
        {
            let mcp = app_state.mcp_manager.clone();
            let llama = app_state.llama.clone();
            tauri::async_runtime::spawn(async move {
                // One-time migration BEFORE any session starts: official
                // connectors auto-installed enabled-but-never-authorized
                // by older versions get switched off (new silent installs
                // already land disabled).
                plugins::catalog::migrate_preconnected_mcp(&mcp).await;
                // Drop the removed Google Workspace connectors (and
                // their stored OAuth tokens) from existing installs.
                plugins::catalog::migrate_remove_google_mcp(&mcp).await;
                let connectors = mcp.get_connectors().await;
                mcp::runtime::start_all_and_sync(connectors, &llama).await;
            });
        }
        // Prefetch the bundled ffmpeg in the background: the first video
        // attachment would otherwise stall on a ~115 MB download.
        tauri::async_runtime::spawn(async move {
            let _ = crate::vision::ffmpeg::ensure_ffmpeg_dir().await;
        });

        let app = tauri::Builder::default()
            .manage(app_state)
            .setup(|app| {
                permissions::init_app_handle(&app.handle().clone());
                #[cfg(windows)]
                freefall::FreefallManager::global().bind_app(&app.handle().clone());
                updater::start_update_check(app.handle().clone());
                let window = app.get_window("main").unwrap();
                // tauri.conf.json uses decorations:false for the custom
                // frameless chrome — but macOS has no in-app window
                // controls, so the traffic lights must stay. Restore the
                // native frame there.
                #[cfg(target_os = "macos")]
                let _ = window.set_decorations(true);
                window_corners::apply(&window);
                if launcher::disabled() {
                    spawn_show_window_when_settled(window.clone());
                }
                restore_window_position(&window);

                // Save window state on close, resize, and other events
                let window_clone = window.clone();
                window.on_window_event(move |event| match event {
                    tauri::WindowEvent::CloseRequested { .. } => {
                        save_window_state(&window_clone);
                    }
                    tauri::WindowEvent::Resized { .. } => {
                        save_window_state(&window_clone);
                        window_corners::apply(&window_clone);
                    }
                    tauri::WindowEvent::Moved { .. } => {
                        save_window_state(&window_clone);
                    }
                    tauri::WindowEvent::ScaleFactorChanged { .. } => {
                        save_window_state(&window_clone);
                    }
                    _ => {}
                });

                start_paste_maintenance(&app.state::<AppState>());
                gpu::monitor::start(app.handle().clone());
                net::spawn_monitor();
                // Anonymous opt-in telemetry: delayed, gated on stored
                // consent + connectivity + 24h frequency. No-op unless the
                // user explicitly allowed categories.
                telemetry::spawn_startup_send(telemetry::TelemetryContext::from_state(
                    app.state::<AppState>().inner(),
                ));
                telemetry::spawn_usage_tracker(
                    app.handle().clone(),
                    app.state::<AppState>().db.clone(),
                );
                if launcher::disabled() {
                    commands::updates::spawn_startup_channel_sync(
                        app.handle().clone(),
                        app.state::<AppState>().inner(),
                    );
                    // Runtime update check — fully async, never blocks startup.
                    if let Some(rt) = runtime::manager() {
                        rt.check_for_update(app.handle().clone());
                    }
                } else {
                    launcher::start(app.handle().clone(), app.state::<AppState>().inner());
                }

                Ok(())
            })
            .invoke_handler(tauri::generate_handler![
                store_token,
                retrieve_token,
                delete_token,
                conversation::get_conversations,
                conversation::create_conversation,
                conversation::get_conversation,
                message::get_messages,
                message::rate_message,
                message::delete_message,
                message::delete_messages_from,
                message::send_message,
                message::regenerate_message,
                message::save_assistant_message,
                conversation::delete_conversation,
                conversation::update_conversation_title,
                conversation::update_conversation_model,
                conversation::set_conversation_pinned,
                conversation::set_conversation_tools_enabled,
                conversation::duplicate_conversation,
                conversation::get_conversation_stats,
                conversation::delete_all_conversations,
                conversation::purge_old_conversations,
                conversation::generate_conversation_title,
                attachment::get_file_info,
                attachment::get_image_data_url,
                // MCP commands (still in core for now)
                add_mcp_connector,
                remove_mcp_connector,
                get_mcp_connectors,
                set_mcp_connector_enabled,
                mcp_connectors_status,
                mcp_connector_needs_auth,
                mcp_connector_has_oauth,
                authorize_mcp_oauth,
                mcp_connector_connect,
                revoke_mcp_oauth,
                get_tool_groups,
                set_tool_group_enabled,
                get_pending_question,
                answer_ask_user_question,
                message::submit_ask_user_answer,
                permissions::get_permission_mode,
                permissions::set_permission_mode,
                permissions::submit_approval_response,
                permissions::list_command_permissions,
                permissions::revoke_command_permission,
                model::get_current_model,
                model::get_current_info,
                model::check_llama_health,
                attachment::add_attachment,
                attachment::list_attachments,
                attachment::delete_attachment,
                attachment::open_file_dialog,
                attachment::open_folder_dialog,
                attachment::prepare_attachments,
                project::open_project_dialog,
                project::create_project,
                project::get_active_project,
                project::get_all_projects,
                project::get_conversation_projects,
                project::set_active_project,
                project::close_project,
                project::detach_project_from_conversation,
                project::delete_project,
                project::scan_project,
                project::rescan_project,
                project::get_project_info,
                project::list_files,
                project::read_file,
                project::write_file,
                project::edit_file,
                project::run_command,
                project::search_in_files,
                project::create_directory,
                workspace::create_workspace,
                workspace::get_workspace,
                workspace::get_all_workspaces,
                workspace::update_workspace,
                workspace::archive_workspace,
                workspace::delete_workspace,
                workspace::create_workspace_chat,
                workspace::get_workspace_chats,
                workspace::get_conversation_workspace,
                workspace::move_conversation_to_workspace,
                workspace::update_workspace_instructions,
                workspace::link_workspace_project,
                workspace::unlink_workspace_project,
                workspace::get_workspace_projects,
                workspace::get_workspace_memory,
                workspace::upsert_workspace_memory,
                workspace::set_workspace_memory_status,
                workspace::delete_workspace_memory,
                workspace::propose_workspace_memory,
                workspace::get_workspace_memory_proposals,
                workspace::resolve_workspace_memory_proposal,
                workspace::search_workspace_messages,
                workspace::rebuild_messages_fts,
                workspace::add_workspace_file,
                workspace::get_workspace_files,
                workspace::delete_workspace_file,
                workspace::read_workspace_file,
                transfer::pick_export_path,
                transfer::pick_import_path,
                transfer::export_conversation,
                transfer::export_workspace,
                transfer::import_conversation,
                transfer::import_workspace,
                commands::file_safety::list_file_operations,
                commands::file_safety::get_file_operation_diff,
                commands::file_safety::undo_file_operation,
                commands::file_safety::list_trash_items,
                commands::file_safety::restore_trash_item,
                commands::file_safety::purge_trash_item,
                commands::paste::save_paste,
                commands::paste::list_pastes,
                commands::paste::get_paste,
                commands::paste::read_paste_content,
                commands::paste::delete_paste,
                commands::paste::restore_paste,
                commands::paste::cleanup_pastes,
                commands::paste::assign_pastes,
                commands::skills::skills_list,
                commands::skills::skills_detail,
                commands::skills::skills_read_file,
                commands::skills::skills_write_file,
                commands::skills::skills_delete_file,
                commands::skills::skills_create,
                commands::skills::skills_update,
                commands::skills::skills_delete,
                commands::skills::skills_set_enabled,
                commands::skills::skills_export,
                commands::skills::skills_reveal,
                commands::skills::skills_import_preview_zip,
                commands::skills::skills_import_preview_folder,
                commands::skills::skills_import_preview_md,
                commands::skills::skills_install,
                commands::skills::skills_discard,
                commands::skills::skills_list_active,
                commands::skills::skills_activate,
                commands::skills::skills_deactivate,
                commands::skills::skills_rescan,
                commands::skills::skills_pick_files,
                commands::skills::skills_pick_folder,
                commands::skills::skills_catalog_status,
                commands::skills::skills_catalog_sync,
                commands::skills::skills_catalog_list,
                commands::skills::skills_catalog_media,
                commands::skills::skills_catalog_install,
                commands::updates::updates_components_list,
                commands::updates::updates_history,
                // Plugin commands (marketplace "Ajouter un plugin")
                commands::plugins::plugins_tools_list,
                commands::plugins::plugins_tool_set_enabled,
                commands::plugins::plugins_tool_delete,
                commands::plugins::plugins_tool_preview,
                commands::plugins::plugins_tool_install,
                commands::plugins::plugins_tool_discard,
                commands::plugins::plugins_pack_list,
                commands::plugins::plugins_pack_preview,
                commands::plugins::plugins_pack_install,
                commands::plugins::plugins_pack_delete,
                commands::plugins::plugins_catalog_list,
                commands::plugins::plugins_catalog_install,
                commands::plugins::plugins_extension_uninstall,
                commands::plugins::plugins_pick_files,
                commands::plugins::plugins_pick_folder,
                freefall::commands::freefall_status,
                freefall::commands::freefall_check_runtime,
                freefall::commands::freefall_start,
                freefall::commands::freefall_submit_task,
                freefall::commands::freefall_stop,
                freefall::commands::freefall_confirm,
                freefall::commands::freefall_open_overlay,
                freefall::commands::freefall_hide_overlay,
                freefall::commands::freefall_expand_overlay,
                freefall::commands::freefall_overlay_resize,
                freefall::commands::freefall_send_text,
                freefall::commands::freefall_settings_get,
                freefall::commands::freefall_settings_set,
                model::discover_models,
                model::select_model,
                model::switch_model,
                model::check_model_fit,
                model::get_model_vision_capability,
                model::download_model,
                model::delete_model,
                model::rename_model,
                model::delete_all_models,
                model::factory_reset,
                model::cancel_model_download,
                model::get_model_download_status,
                model::get_marketplace_catalog,
                model::get_file_size,
                // Marketplace commands
                marketplace::commands::mp_hardware,
                marketplace::commands::mp_catalog_status,
                marketplace::commands::mp_sync_catalog,
                marketplace::commands::mp_list_catalog,
                marketplace::commands::mp_discover,
                marketplace::commands::mp_categories,
                marketplace::commands::mp_media,
                marketplace::commands::mp_category_models,
                marketplace::commands::mp_model_detail,
                marketplace::commands::mp_hf_search,
                marketplace::commands::mp_hf_repo,
                marketplace::commands::mp_favorites_list,
                marketplace::commands::mp_favorite_add,
                marketplace::commands::mp_favorite_remove,
                marketplace::commands::mp_download_model,
                marketplace::commands::mp_downloads_list,
                marketplace::commands::mp_download_cancel,
                marketplace::commands::mp_download_set_paused,
                marketplace::commands::mp_hf_token_set,
                marketplace::commands::mp_hf_token_status,
                marketplace::commands::mp_gguf_probe,
                marketplace::commands::mp_gguf_import,
                marketplace::commands::mp_mmproj_import,
                marketplace::commands::mp_model_license,
                marketplace::commands::mp_model_metrics,
                model::cancel_generation,
                model::register_tool,
                model::get_registered_tools,
                model::get_tool_calls_for_message,
                model::get_tool_calls_for_conversation,
                model::get_taskflow_plans,
                sys_commands::get_system_info,
                sys_commands::get_system_profile,
                sys_commands::get_hardware_report,
                sys_commands::path_metadata,
                sys_commands::os_theme,
                sys_commands::os_lang,
                sys_commands::os_name,
                sys_commands::toggle_maximize,
                sys_commands::window_minimize,
                sys_commands::window_close,
                updater::app_update_status,
                updater::app_update_restart,
                updater::app_update_dismiss,
                commands::gpu::gpu_list_devices,
                commands::gpu::gpu_get_stats,
                commands::gpu::gpu_runtime_devices,
                commands::gpu::gpu_validate_placement,
                commands::gpu::gpu_auto_place,
                commands::gpu::gpu_get_model_placement,
                commands::gpu::gpu_set_model_placement,
                commands::gpu::gpu_delete_model_placement,
                commands::gpu::gpu_list_profiles,
                commands::gpu::gpu_save_profile,
                commands::gpu::gpu_delete_profile,
                commands::gpu::gpu_apply_profile_to_model,
                commands::gpu::gpu_get_current_allocation,
                // Settings commands
                settings::get_user_settings,
                settings::update_user_settings,
                settings::get_models_dir,
                settings::set_models_dir,
                settings::set_vision_enabled,
                settings::set_mtp_enabled,
                settings::get_model_settings,
                // Download commands
                download::start_download,
                download::get_download_state,
                download::get_all_downloads,
                download::cancel_download,
                download::retry_download,
                download::remove_download,
                // llama.cpp runtime manager
                runtime::runtime_get_status,
                runtime::runtime_check_now,
                runtime::runtime_effective_path,
                runtime::runtime_cancel_update,
                runtime::runtime_machine_info,
                runtime::runtime_activate_now,
                settings::save_model_settings,
                settings::get_all_model_settings,
                settings::delete_model_settings,
                settings::reset_model_settings,
                settings::apply_model_settings,
                settings::get_model_inference_stats,
                settings::get_inference_profiles,
                // Anonymous opt-in telemetry consent
                commands::telemetry::get_telemetry_consent,
                commands::telemetry::set_telemetry_consent,
                // BYOK provider commands
                providers::commands::list_provider_presets,
                providers::commands::list_api_providers,
                providers::commands::add_api_provider,
                providers::commands::update_api_provider,
                providers::commands::set_api_provider_enabled,
                providers::commands::delete_api_provider,
                providers::commands::test_api_provider,
                providers::commands::refresh_provider_models,
                providers::commands::list_api_models,
                providers::commands::get_engine_status,
                providers::commands::check_engine_health,
                providers::commands::select_api_model,
                providers::commands::select_local_model,
                // Web tools commands
                web_commands::duckduckgo_search,
                web_commands::inspect_website,
                web_commands::open_webpage,
                web_commands::read_webpage_section,
                // Media generation commands
                commands::media::media_status,
                commands::media::media_history,
                commands::media::media_cancel_job,
                commands::media::media_decide_install,
                commands::media::media_uninstall_model,
                commands::media::media_get_settings,
                commands::media::media_set_settings,
                commands::media::media_provider_list,
                commands::media::media_provider_save,
                commands::media::media_provider_delete,
                commands::media::media_provider_set_key,
                commands::media::media_provider_test,
                commands::media::media_file_data_url,
                commands::media::media_open_file,
                commands::media::media_reveal_file
            ])
            .build(tauri::generate_context!())
            .expect("error while building tauri application");

        let llama_for_exit = app.state::<AppState>().llama.clone();
        app.run(move |_handle, event| {
            if let tauri::RunEvent::Exit = event {
                shutdown_llama_server(llama_for_exit.clone());
            }
        });

        return;
    }

    // Local models exist - select the last used model or the newest one
    logging::log_info_backend(&format!("Found {} local model(s).", local_models.len()));

    // Try to load the last used model
    let selected_model = if let Some(last_model_name) = load_last_model() {
        logging::log_info_backend(&format!("Last used model: {}", last_model_name));
        // Check if the last used model still exists
        if let Some(found) = local_models.iter().find(|m| m.name == last_model_name) {
            logging::log_info_backend(&format!("Found last used model: {}", found.name));
            found
        } else {
            logging::log_info_backend("Last used model not found, selecting newest...");
            &local_models[0] // Already sorted by modification time (newest first)
        }
    } else {
        logging::log_info_backend("No last used model found, selecting newest...");
        &local_models[0] // Already sorted by modification time (newest first)
    };

    logging::log_info_backend(&format!("Selected model: {}", selected_model.name));

    // Initialize database
    let db = Database::new(db_path.clone()).expect("Failed to initialize database");

    // Initialize model downloader
    let model_downloader = ModelDownloader::new(models_dir.clone(), default_models_dir.clone());

    // Use the selected model
    let model_path = PathBuf::from(&selected_model.path);
    let mut config = ModelConfig::get_config(&ModelProfile::Fast); // Use Fast config as template
    let mut params = InferenceParams::default();

    // Extract quantization from actual model filename instead of guessing from RAM
    let actual_quantization = Quantization::from_filename(&selected_model.name);
    logging::log_info_backend(&format!("Model path: {:?}", model_path));
    logging::log_info_backend(&format!(
        "Using model: {} with actual quantization: {} (from filename)",
        selected_model.name,
        actual_quantization.display_name()
    ));

    // Load model settings from database to override defaults
    logging::log_debug_trace(&format!(
        "main.rs - Loading settings for model: {}",
        selected_model.name
    ));
    let model_settings = db.get_model_settings(&selected_model.name).ok().flatten();
    if let Some(settings) = &model_settings {
        logging::log_debug_trace(&format!(
            "main.rs - DB context_size = {}",
            settings.context_size
        ));
        logging::log_debug_trace(&format!(
            "main.rs - DB temperature = {}",
            settings.temperature
        ));
        logging::log_debug_trace(&format!(
            "main.rs - ModelConfig default context_length = {}",
            config.context_length
        ));
        logging::log_debug_trace(&format!(
            "main.rs - Default temperature = {}",
            params.temperature
        ));

        // Apply all DB settings, not just context_size
        if settings.context_size > 0 {
            config.context_length = settings.context_size as usize;
        }
        params.apply_model_settings(settings);

        logging::log_debug_trace(&format!(
            "main.rs - ModelConfig effective context_length = {}",
            config.context_length
        ));
        logging::log_debug_trace(&format!(
            "main.rs - Effective temperature = {}",
            params.temperature
        ));
    } else {
        logging::log_debug_trace(&format!(
            "main.rs - No custom settings in DB, using defaults (context={}, temp={})",
            config.context_length, params.temperature
        ));
    }

    // Global default context applies when the model has no custom context_size.
    // Per-model settings always take priority.
    let default_ctx = db
        .get_user_settings()
        .ok()
        .map(|s| s.default_context_size.max(0) as usize)
        .unwrap_or(0);
    let has_custom_ctx = model_settings
        .as_ref()
        .map(|s| s.context_size > 0)
        .unwrap_or(false);
    if !has_custom_ctx {
        config.context_length = default_ctx as usize;
        logging::log_debug_trace(&format!(
            "main.rs - No per-model context, using global default_context_size = {}",
            default_ctx
        ));
    }

    // Initialize llama.cpp client with the selected model
    logging::log_debug_trace(&format!(
        "main.rs - Creating LlamaClient with context_length = {}",
        config.context_length
    ));
    let resolved_ctx = config.context_length;
    let mut llama = if let Some(settings) = model_settings {
        LlamaClient::new_with_settings(
            "127.0.0.1".to_string(),
            8080,
            llama_path.clone(),
            model_path,
            config,
            params,
            actual_quantization,
            Some(settings),
        )
    } else {
        LlamaClient::new(
            "127.0.0.1".to_string(),
            8080,
            llama_path.clone(),
            model_path,
            config,
            params,
            actual_quantization,
        )
    };

    // GPU Manager: load the persisted per-model placement (if any). It is
    // resolved into llama-server args the next time the server spawns.
    match db.get_model_gpu_placement(&selected_model.name) {
        Ok(Some(gpu_cfg)) => {
            logging::log_info_backend(&format!(
                "GPU placement for {}: mode={:?}, devices={:?}",
                selected_model.name, gpu_cfg.placement.mode, gpu_cfg.placement.devices
            ));
            llama.set_gpu_placement(Some(gpu_cfg.placement));
        }
        Ok(None) => {}
        Err(e) => logging::log_error_backend(&format!(
            "Failed to load GPU placement for {}: {}",
            selected_model.name, e
        )),
    }

    // Keep perf_config.ctx_size in sync with the resolved context length
    if !has_custom_ctx {
        llama.update_config(resolved_ctx);
    }

    // Picker "Vision" toggle persisted in user_settings.
    if let Ok(us) = db.get_user_settings() {
        llama.vision_enabled = us.vision_enabled;
        llama.mtp_enabled = us.mtp_enabled;
    }

    // Create application state with the actual model name
    let app_state = AppState::new_with_model(
        db,
        llama,
        model_downloader,
        selected_model.name.clone(),
        llama_path.clone(),
        app_data_dir.clone(),
    );

    // Register mock tools for testing
    let rt = tokio::runtime::Runtime::new().unwrap();

    // Store discovered models in cache
    let discovered_models_clone = app_state.discovered_models.clone();
    let local_models_for_cache = local_models.clone();
    rt.block_on(async {
        let mut cache = discovered_models_clone.lock().await;
        *cache = Some(local_models_for_cache);
    });
    register_builtin_tools(&app_state);
    app_state.tool_executor.set_media(app_state.media.clone());
    // Media idle reaper: stops sd-server after N min without jobs.
    {
        let media = app_state.media.clone();
        tauri::async_runtime::spawn(async move {
            media.idle_reaper().await;
        });
    }
    // Lets background provisioning (REA runtime) re-sync MCP tools.
    mcp::rea_bootstrap::set_llama_handle(app_state.llama.clone());
    {
        let llama = app_state.llama.clone();
        tauri::async_runtime::spawn(async move {
            plugins::tools::sync_registry(&llama).await;
        });
    }
    // Start enabled MCP connectors, then expose their tools to the model.
    {
        let mcp = app_state.mcp_manager.clone();
        let llama = app_state.llama.clone();
        tauri::async_runtime::spawn(async move {
            plugins::catalog::migrate_preconnected_mcp(&mcp).await;
            mcp::runtime::start_all_and_sync(mcp.get_connectors().await, &llama).await;
        });
    }

    // llama-server is NOT started at launch: it boots lazily on the first
    // inference request (every generation path calls ensure_server_running)
    // and is stopped automatically by the idle watchdog after 5 minutes
    // without activity. This keeps RAM/VRAM free while the app is idle.
    logging::log_info_backend("llama-server deferred: will start on first message");

    // System tray: quick Show/Quit access while the app keeps running.
    let tray = tauri::SystemTray::new().with_menu({
        tauri::SystemTrayMenu::new()
            .add_item(tauri::CustomMenuItem::new("show", "Show Auralyne"))
            .add_item(tauri::CustomMenuItem::new("quit", "Quit"))
    });

    let app = tauri::Builder::default()
        .manage(app_state)
        .system_tray(tray)
        .on_system_tray_event(|app, event| {
            if let tauri::SystemTrayEvent::MenuItemClick { id, .. } = event {
                match id.as_str() {
                    "show" => {
                        if let Some(w) = app.get_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                }
            }
        })
        .setup(|app| {
            permissions::init_app_handle(&app.handle().clone());
                updater::start_update_check(app.handle().clone());
            // Idle watchdog: stop llama-server after 5 minutes without any
            // inference activity to free RAM/VRAM. Never kills mid-generation
            // (in_flight > 0) and never touches a server that isn't ours to
            // manage beyond the usual port/process checks in stop_server.
            {
                let llama = app.state::<AppState>().llama.clone();
                let notif_manager = app.state::<AppState>().notification_manager.clone();
                let db = app.state::<AppState>().db.clone();
                let app_handle = app.handle().clone();
                let engine_kind = app.state::<AppState>().engine_kind.clone();
                tauri::async_runtime::spawn(async move {
                    const CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
                    loop {
                        tokio::time::sleep(CHECK_INTERVAL).await;
                        // API engine active: llama-server must stay stopped —
                        // never idle-unload (or keep alive) the local engine
                        // while a remote provider produces tokens.
                        if *engine_kind.lock().await == crate::providers::EngineKind::Api {
                            continue;
                        }
                        // Auralyne Flow's brain talks to llama-server directly
                        // over HTTP — its calls never touch in_flight or
                        // last_activity, so a long task would look "idle" and
                        // get its server killed mid-run.
                        #[cfg(windows)]
                        if freefall::FreefallManager::global().is_active() {
                            continue;
                        }
                        // Idle delay is user-configurable (Settings > Inference
                        // engine). <= 0 minutes disables the auto-unload.
                        let idle_minutes = db
                            .get_user_settings()
                            .map(|s| s.llama_idle_timeout_minutes)
                            .unwrap_or(5);
                        if idle_minutes <= 0 {
                            continue;
                        }
                        let timeout = std::time::Duration::from_secs(
                            (idle_minutes.clamp(1, 24 * 60) as u64) * 60,
                        );
                        let idle_candidate = {
                            let client = llama.lock().await;
                            let in_flight = client
                                .in_flight
                                .load(std::sync::atomic::Ordering::SeqCst);
                            let last_activity = client
                                .last_activity
                                .lock()
                                .map(|t| *t)
                                .unwrap_or_else(|_| std::time::Instant::now());
                            in_flight == 0 && last_activity.elapsed() >= timeout
                        };
                        if !idle_candidate {
                            continue;
                        }
                        let client = llama.lock().await;
                        // Re-check under the lock: a request may have started
                        // between the probe and now — ensure_server_running
                        // touches last_activity without bumping in_flight, so
                        // checking only in_flight used to kill a server a
                        // Flow session had just verified as running.
                        if client
                            .in_flight
                            .load(std::sync::atomic::Ordering::SeqCst)
                            > 0
                        {
                            continue;
                        }
                        let still_idle = client
                            .last_activity
                            .lock()
                            .map(|t| t.elapsed() >= timeout)
                            .unwrap_or(false);
                        if !still_idle {
                            continue;
                        }
                        if client.health_check().await.unwrap_or(false) {
                            logging::log_info_backend(&format!(
                                "llama-server idle for {}min - stopping to free resources",
                                idle_minutes
                            ));
                            if let Err(e) = client.stop_server().await {
                                logging::log_error_backend(&format!(
                                    "Failed to stop idle llama-server: {}",
                                    e
                                ));
                            } else {
                                // Tell the frontend this shutdown was
                                // intentional so its health check does not
                                // report a bogus "llama.cpp unreachable" error.
                                if let Some(win) = app_handle.get_window("main") {
                                    let _ = win.emit("llama_server_stopped", "idle");
                                }
                                // Tell the user the model was unloaded — it will
                                // cold-start again on the next message.
                                let notif = crate::notifications::Notification::new(
                                    crate::notifications::NotificationType::Info,
                                    "Model unloaded".to_string(),
                                    format!("llama-server was stopped after {} min of inactivity to free memory. It restarts automatically on your next message.", idle_minutes),
                                )
                                .with_dismissible(true)
                                .with_duration(8000);
                                notif_manager.show(&app_handle, notif).await;
                            }
                        }
                    }
                });
            }

            // Optional eager start: when "Start llama.cpp at launch" is
            // enabled in Settings, boot the server immediately instead of
            // waiting for the first message. ensure_server_running is a
            // no-op when a compatible server is already up.
            {
                let db = app.state::<AppState>().db.clone();
                let llama = app.state::<AppState>().llama.clone();
                let engine_kind = app.state::<AppState>().engine_kind.clone();
                tauri::async_runtime::spawn(async move {
                    // Grace period + runtime settle: the startup runtime
                    // update check runs concurrently — spawning llama-server
                    // while a runtime download/swap is in flight picks the
                    // wrong binaries. Wait for active runtime work to drain
                    // (bounded), then honor the autostart setting.
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    for _ in 0..120 {
                        let busy = runtime::manager()
                            .map(|m| {
                                matches!(
                                    m.status().state,
                                    runtime::RuntimeState::Downloading
                                        | runtime::RuntimeState::Verifying
                                        | runtime::RuntimeState::Extracting
                                        | runtime::RuntimeState::PendingActivation
                                        | runtime::RuntimeState::Activating
                                        | runtime::RuntimeState::Cleaning
                                )
                            })
                            .unwrap_or(false);
                        if !busy {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                    let autostart = db
                        .get_user_settings()
                        .map(|s| s.llama_autostart)
                        .unwrap_or(false);
                    // Persisted API selection wins over autostart: the local
                    // engine must not boot when the last session ended on a
                    // remote provider.
                    let api_active =
                        *engine_kind.lock().await == crate::providers::EngineKind::Api;
                    if autostart && !api_active {
                        logging::log_info_backend(
                            "llama_autostart enabled - starting llama-server at launch",
                        );
                        let client = llama.lock().await;
                        if let Err(e) = client.ensure_server_running().await {
                            logging::log_error_backend(&format!(
                                "llama_autostart failed: {}",
                                e
                            ));
                        }
                    }
                });
            }

            // Auralyne Flow ships inside the binary — drop the payload into
            // the extensions dir on first launch so it works without a
            // Marketplace trip. Skipped forever once the user uninstalls it.
            // File copy only; the ~150 MB Python runtime still provisions
            // lazily on the first session start.
            #[cfg(windows)]
            tauri::async_runtime::spawn(async move {
                let _ = tokio::task::spawn_blocking(|| {
                    crate::freefall::provision::ensure_bundled_installed()
                })
                .await;
            });

            let window = app.get_window("main").unwrap();
            window_corners::apply(&window);
            if launcher::disabled() {
                spawn_show_window_when_settled(window.clone());
            }
            restore_window_position(&window);

            // Save window state on close, resize, and other events
            let window_clone = window.clone();
            window.on_window_event(move |event| match event {
                tauri::WindowEvent::CloseRequested { .. } => {
                    save_window_state(&window_clone);
                }
                tauri::WindowEvent::Resized { .. } => {
                    save_window_state(&window_clone);
                    window_corners::apply(&window_clone);
                }
                tauri::WindowEvent::Moved { .. } => {
                    save_window_state(&window_clone);
                }
                tauri::WindowEvent::ScaleFactorChanged { .. } => {
                    save_window_state(&window_clone);
                }
                _ => {}
            });

            start_paste_maintenance(&app.state::<AppState>());
            gpu::monitor::start(app.handle().clone());
            // Anonymous opt-in telemetry: delayed, gated on stored
            // consent + connectivity + 24h frequency. No-op unless the
            // user explicitly allowed categories.
            telemetry::spawn_startup_send(telemetry::TelemetryContext::from_state(
                app.state::<AppState>().inner(),
            ));
            telemetry::spawn_usage_tracker(
                app.handle().clone(),
                app.state::<AppState>().db.clone(),
            );
            if launcher::disabled() {
                commands::updates::spawn_startup_channel_sync(
                    app.handle().clone(),
                    app.state::<AppState>().inner(),
                );
                // Runtime update check — fully async, never blocks startup.
                if let Some(rt) = runtime::manager() {
                    rt.check_for_update(app.handle().clone());
                }
            } else {
                launcher::start(app.handle().clone(), app.state::<AppState>().inner());
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            store_token,
            retrieve_token,
            delete_token,
            conversation::get_conversations,
            conversation::create_conversation,
            conversation::get_conversation,
            message::get_messages,
            message::rate_message,
            message::delete_message,
            message::delete_messages_from,
            message::send_message,
            message::regenerate_message,
            message::save_assistant_message,
            message::set_thinking_mode,
            message::set_thinking_effort,
            conversation::delete_conversation,
            conversation::update_conversation_title,
            conversation::update_conversation_model,
            conversation::set_conversation_pinned,
            conversation::set_conversation_tools_enabled,
            conversation::duplicate_conversation,
            conversation::get_conversation_stats,
            conversation::delete_all_conversations,
            conversation::purge_old_conversations,
            conversation::generate_conversation_title,
            conversation::search_conversations,
            sys_commands::get_system_info,
            attachment::get_file_info,
            attachment::get_image_data_url,
            // MCP commands (still in core for now)
            add_mcp_connector,
            remove_mcp_connector,
            get_mcp_connectors,
            set_mcp_connector_enabled,
            mcp_connectors_status,
            mcp_connector_needs_auth,
            mcp_connector_has_oauth,
            authorize_mcp_oauth,
            mcp_connector_connect,
            revoke_mcp_oauth,
            get_tool_groups,
            set_tool_group_enabled,
            get_pending_question,
            answer_ask_user_question,
            message::submit_ask_user_answer,
                permissions::get_permission_mode,
                permissions::set_permission_mode,
                permissions::submit_approval_response,
                permissions::list_command_permissions,
                permissions::revoke_command_permission,
            model::get_current_model,
            model::get_current_info,
            attachment::add_attachment,
            attachment::list_attachments,
            attachment::delete_attachment,
            attachment::open_file_dialog,
            attachment::open_folder_dialog,
            attachment::prepare_attachments,
            project::open_project_dialog,
            project::create_project,
            project::get_active_project,
            project::get_all_projects,
            project::get_conversation_projects,
            project::set_active_project,
            project::close_project,
            project::detach_project_from_conversation,
            project::delete_project,
            project::scan_project,
            project::rescan_project,
            project::get_project_info,
            project::list_files,
            project::read_file,
            project::write_file,
            project::edit_file,
            project::run_command,
            project::search_in_files,
            project::create_directory,
            workspace::create_workspace,
            workspace::get_workspace,
            workspace::get_all_workspaces,
            workspace::update_workspace,
            workspace::archive_workspace,
            workspace::delete_workspace,
            workspace::create_workspace_chat,
            workspace::get_workspace_chats,
            workspace::get_conversation_workspace,
            workspace::move_conversation_to_workspace,
            workspace::update_workspace_instructions,
            workspace::link_workspace_project,
            workspace::unlink_workspace_project,
            workspace::get_workspace_projects,
            workspace::get_workspace_memory,
            workspace::upsert_workspace_memory,
            workspace::set_workspace_memory_status,
            workspace::delete_workspace_memory,
            workspace::propose_workspace_memory,
            workspace::get_workspace_memory_proposals,
            workspace::resolve_workspace_memory_proposal,
            workspace::search_workspace_messages,
            workspace::rebuild_messages_fts,
            workspace::add_workspace_file,
            workspace::get_workspace_files,
            workspace::delete_workspace_file,
            workspace::read_workspace_file,
            transfer::pick_export_path,
            transfer::pick_import_path,
            transfer::export_conversation,
            transfer::export_workspace,
            transfer::import_conversation,
            transfer::import_workspace,
            commands::file_safety::list_file_operations,
            commands::file_safety::get_file_operation_diff,
            commands::file_safety::undo_file_operation,
            commands::file_safety::list_trash_items,
            commands::file_safety::restore_trash_item,
            commands::file_safety::purge_trash_item,
            commands::paste::save_paste,
            commands::paste::list_pastes,
            commands::paste::get_paste,
            commands::paste::read_paste_content,
            commands::paste::delete_paste,
            commands::paste::restore_paste,
            commands::paste::cleanup_pastes,
            commands::paste::assign_pastes,
            commands::skills::skills_list,
            commands::skills::skills_detail,
            commands::skills::skills_read_file,
            commands::skills::skills_write_file,
            commands::skills::skills_delete_file,
            commands::skills::skills_create,
            commands::skills::skills_update,
            commands::skills::skills_delete,
            commands::skills::skills_set_enabled,
            commands::skills::skills_export,
            commands::skills::skills_reveal,
            commands::skills::skills_import_preview_zip,
            commands::skills::skills_import_preview_folder,
            commands::skills::skills_import_preview_md,
            commands::skills::skills_install,
            commands::skills::skills_discard,
            commands::skills::skills_list_active,
            commands::skills::skills_activate,
            commands::skills::skills_deactivate,
            commands::skills::skills_rescan,
            commands::skills::skills_pick_files,
            commands::skills::skills_pick_folder,
            commands::skills::skills_catalog_status,
            commands::skills::skills_catalog_sync,
            commands::skills::skills_catalog_list,
            commands::skills::skills_catalog_media,
            commands::skills::skills_catalog_install,
            commands::updates::updates_components_list,
            commands::updates::updates_history,
            // Plugin commands (marketplace "Ajouter un plugin")
            commands::plugins::plugins_tools_list,
            commands::plugins::plugins_tool_set_enabled,
            commands::plugins::plugins_tool_delete,
            commands::plugins::plugins_tool_preview,
            commands::plugins::plugins_tool_install,
            commands::plugins::plugins_tool_discard,
            commands::plugins::plugins_pack_list,
            commands::plugins::plugins_pack_preview,
            commands::plugins::plugins_pack_install,
            commands::plugins::plugins_pack_delete,
            commands::plugins::plugins_catalog_list,
            commands::plugins::plugins_catalog_install,
            commands::plugins::plugins_extension_uninstall,
            commands::plugins::plugins_pick_files,
            commands::plugins::plugins_pick_folder,
            freefall::commands::freefall_status,
            freefall::commands::freefall_check_runtime,
            freefall::commands::freefall_start,
            freefall::commands::freefall_submit_task,
            freefall::commands::freefall_stop,
            freefall::commands::freefall_confirm,
            freefall::commands::freefall_open_overlay,
            freefall::commands::freefall_hide_overlay,
            freefall::commands::freefall_expand_overlay,
            freefall::commands::freefall_overlay_resize,
            freefall::commands::freefall_send_text,
            freefall::commands::freefall_settings_get,
            freefall::commands::freefall_settings_set,
            model::discover_models,
            model::select_model,
            model::switch_model,
            model::check_model_fit,
            model::get_model_vision_capability,
            model::get_model_capabilities,
            model::download_model,
            model::delete_model,
            model::rename_model,
            model::delete_all_models,
            model::factory_reset,
            model::cancel_model_download,
            model::get_file_size,
            model::register_tool,
            model::get_registered_tools,
            model::get_tool_calls_for_message,
            model::get_tool_calls_for_conversation,
                model::get_taskflow_plans,
            // Download commands
            download::start_download,
            download::get_download_state,
            download::get_all_downloads,
            download::cancel_download,
            download::retry_download,
            download::remove_download,
            // llama.cpp runtime manager
            runtime::runtime_get_status,
            runtime::runtime_check_now,
            runtime::runtime_effective_path,
                runtime::runtime_cancel_update,
            runtime::runtime_machine_info,
            runtime::runtime_activate_now,
            // Notification commands
            commands::notification::handle_notification_action,
            model::get_model_download_status,
            model::get_marketplace_catalog,
            // Marketplace commands
            marketplace::commands::mp_hardware,
            marketplace::commands::mp_catalog_status,
            marketplace::commands::mp_sync_catalog,
            marketplace::commands::mp_list_catalog,
            marketplace::commands::mp_discover,
            marketplace::commands::mp_categories,
            marketplace::commands::mp_media,
            marketplace::commands::mp_category_models,
            marketplace::commands::mp_model_detail,
            marketplace::commands::mp_hf_search,
            marketplace::commands::mp_hf_repo,
            marketplace::commands::mp_favorites_list,
            marketplace::commands::mp_favorite_add,
            marketplace::commands::mp_favorite_remove,
            marketplace::commands::mp_download_model,
            marketplace::commands::mp_downloads_list,
            marketplace::commands::mp_download_cancel,
            marketplace::commands::mp_download_set_paused,
            marketplace::commands::mp_hf_token_set,
            marketplace::commands::mp_hf_token_status,
            marketplace::commands::mp_gguf_probe,
            marketplace::commands::mp_gguf_import,
            marketplace::commands::mp_mmproj_import,
            marketplace::commands::mp_model_license,
            marketplace::commands::mp_model_metrics,
            model::cancel_generation,
            sys_commands::get_system_profile,
            sys_commands::get_hardware_report,
            sys_commands::path_metadata,
            sys_commands::os_theme,
            sys_commands::os_lang,
            sys_commands::os_name,
            sys_commands::toggle_maximize,
            sys_commands::window_minimize,
            sys_commands::window_close,
                updater::app_update_status,
                updater::app_update_restart,
                updater::app_update_dismiss,
            commands::gpu::gpu_list_devices,
            commands::gpu::gpu_get_stats,
            commands::gpu::gpu_runtime_devices,
            commands::gpu::gpu_validate_placement,
            commands::gpu::gpu_auto_place,
            commands::gpu::gpu_get_model_placement,
            commands::gpu::gpu_set_model_placement,
            commands::gpu::gpu_delete_model_placement,
            commands::gpu::gpu_list_profiles,
            commands::gpu::gpu_save_profile,
            commands::gpu::gpu_delete_profile,
            commands::gpu::gpu_apply_profile_to_model,
            commands::gpu::gpu_get_current_allocation,
            // Settings commands
            settings::get_user_settings,
            settings::update_user_settings,
            settings::get_models_dir,
            settings::set_models_dir,
            settings::set_vision_enabled,
            settings::set_mtp_enabled,
            settings::get_model_settings,
            settings::save_model_settings,
            settings::get_all_model_settings,
            settings::delete_model_settings,
            settings::reset_model_settings,
            settings::apply_model_settings,
            settings::get_model_inference_stats,
            settings::get_inference_profiles,
            // Anonymous opt-in telemetry consent
            commands::telemetry::get_telemetry_consent,
            commands::telemetry::set_telemetry_consent,
            // BYOK provider commands
            providers::commands::list_provider_presets,
            providers::commands::list_api_providers,
            providers::commands::add_api_provider,
            providers::commands::update_api_provider,
            providers::commands::set_api_provider_enabled,
            providers::commands::delete_api_provider,
            providers::commands::test_api_provider,
            providers::commands::refresh_provider_models,
            providers::commands::list_api_models,
            providers::commands::get_engine_status,
            providers::commands::check_engine_health,
            providers::commands::select_api_model,
            providers::commands::select_local_model,
            // Web tools commands
            web_commands::read_webpage_section,
            // Media generation commands
            commands::media::media_status,
            commands::media::media_history,
            commands::media::media_cancel_job,
            commands::media::media_decide_install,
            commands::media::media_uninstall_model,
            commands::media::media_get_settings,
            commands::media::media_set_settings,
            commands::media::media_provider_list,
            commands::media::media_provider_save,
            commands::media::media_provider_delete,
            commands::media::media_provider_set_key,
            commands::media::media_provider_test,
            commands::media::media_file_data_url,
            commands::media::media_open_file,
                commands::media::media_reveal_file
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    let llama_for_exit = app.state::<AppState>().llama.clone();
    app.run(move |_handle, event| {
        if let tauri::RunEvent::Exit = event {
            shutdown_llama_server(llama_for_exit.clone());
        }
    });
}

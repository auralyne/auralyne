use crate::core::*;


/// Paste Vault maintenance: reconcile documents at startup (expire overdue,
/// verify integrity, drop orphan conversation refs) then sweep hourly.
pub(crate) fn start_paste_maintenance(state: &AppState) {
    let db = state.db.clone();
    let vault = crate::paste_vault::PasteVault::global();

    match vault.reconcile(&db) {
        Ok(report) => crate::logging::log_info_backend(&format!(
            "[PasteVault] Startup reconcile: expired={}, missing={}, corrupt={}",
            report.expired,
            report.missing.len(),
            report.corrupt.len()
        )),
        Err(e) => crate::logging::log_error_backend(&format!("[PasteVault] Reconcile failed: {}", e)),
    }
    if let Err(e) = vault.cleanup_orphan_refs(&db) {
        crate::logging::log_error_backend(&format!("[PasteVault] Orphan ref cleanup failed: {}", e));
    }

    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
        match vault.expire_overdue(&db) {
            Ok(n) if n > 0 => crate::logging::log_info_backend(&format!(
                "[PasteVault] Periodic cleanup expired {} document(s)",
                n
            )),
            Ok(_) => {}
            Err(e) => {
                crate::logging::log_error_backend(&format!("[PasteVault] Periodic cleanup failed: {}", e))
            }
        }
    });
}

/// Find the real project root by walking ancestors of the executable and the
/// current working directory, looking for the marker layout
/// `package.json` + `src-tauri` + `data`. Returns `<root>/data`.
/// Falls back to the legacy `cwd/../data` behaviour when nothing matches.
///
/// Packaged (release) builds are real installs: they never live inside a
/// source checkout, so data goes to the OS app-data dir instead —
/// `%LOCALAPPDATA%\Auralyne\data` on Windows — keeping the database,
/// runtime and models out of any project folder.
pub(crate) fn resolve_app_data_dir(base_dir: &std::path::Path) -> std::path::PathBuf {
    #[cfg(not(debug_assertions))]
    {
        if let Some(local) = dirs::data_local_dir() {
            return local.join("Auralyne").join("data");
        }
    }

    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.extend(dir.ancestors().map(|p| p.to_path_buf()));
        }
    }
    roots.extend(base_dir.ancestors().map(|p| p.to_path_buf()));

    for root in roots {
        if root.join("package.json").is_file()
            && root.join("src-tauri").join("Cargo.toml").is_file()
        {
            let data = root.join("data");
            if data.join("auralyne.db").is_file() || data.is_dir() {
                return data;
            }
            // Marker matched but data dir missing — still the right root.
            return data;
        }
    }

    // Legacy fallback: cwd/../data (dev runs from src-tauri).
    base_dir
        .join("..")
        .join("data")
        .canonicalize()
        .unwrap_or_else(|_| base_dir.join("data"))
}

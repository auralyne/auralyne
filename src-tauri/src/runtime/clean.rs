// Cleanup: remove old managed runtimes, stale downloads and — only after a
// managed runtime is active and verified — the legacy llama.cpp runtime
// files. NEVER touches models, user data or anything outside runtime roots.
use super::install;
use super::paths::RuntimePaths;
use std::path::Path;

/// Delete every dir under versions/ and trash/, plus archive leftovers
/// (*.zip/*.tar.gz/*.tgz/*.part) in downloads/. Safe to call anytime.
pub fn clean_managed(paths: &RuntimePaths) {
    for dir in [&paths.versions, &paths.root.join("trash")] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let _ = std::fs::remove_dir_all(&p);
                } else {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(&paths.downloads) {
        for e in entries.flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.ends_with(".part")
                || name.ends_with(".zip")
                || name.ends_with(".tar.gz")
                || name.ends_with(".tgz")
            {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

/// Purge the legacy `project_root/llama.cpp` runtime — but ONLY the runtime
/// payload. The `models/` subtree (GGUF models, mmproj) is user data and is
/// always preserved. Also preserves anything we cannot classify: unknown
/// top-level entries are removed only if they look like runtime artifacts
/// (executables, dlls, build output). To stay safe we delete the well-known
/// runtime items and leave source dirs — actually the legacy dir IS a source
/// clone; per product decision we remove everything except `models/`.
///
/// Guard rails:
/// - only runs when a managed runtime is active AND passed smoke test
/// - never follows symlinks
/// - never touches paths outside `legacy_dir`
pub fn purge_legacy_runtime(paths: &RuntimePaths, legacy_dir: &Path) -> Result<(), String> {
    use super::activate;

    if activate::legacy_purge_done(paths) {
        return Ok(()); // already purged once
    }
    // Require a verified managed runtime before deleting anything.
    let meta = install::load_meta(paths);
    let active_ok = meta
        .active
        .as_ref()
        .map(|a| a.status == "active")
        .unwrap_or(false)
        && paths.active_has_server();
    if !active_ok {
        return Err("managed runtime not active — refusing legacy purge".to_string());
    }
    if !legacy_dir.is_dir() {
        return Ok(());
    }

    // canonicalize yields \\?\ verbatim paths on Windows — normalize both
    // sides with fs_friendly or every starts_with check fails.
    let legacy_canon = crate::paths::fs_friendly(
        &legacy_dir.canonicalize().unwrap_or_else(|_| legacy_dir.to_path_buf()),
    );

    let mut failures = 0u32;
    let entries = std::fs::read_dir(legacy_dir).map_err(|e| e.to_string())?;
    for e in entries.flatten() {
        let p = e.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        // Preserve user data unconditionally.
        if name.eq_ignore_ascii_case("models") {
            continue;
        }
        // Extra safety: canonical path must stay inside legacy_dir.
        let canon = crate::paths::fs_friendly(&p.canonicalize().unwrap_or_else(|_| p.clone()));
        if !canon.starts_with(&legacy_canon) {
            crate::logging::log_error_backend(&format!(
                "[Runtime] refusing to purge path outside legacy dir: {:?}",
                p
            ));
            continue;
        }
        if p.is_dir() {
            // Never recurse through symlinks/junctions.
            if p.symlink_metadata().map(|m| m.file_type().is_symlink()).unwrap_or(false) {
                continue;
            }
            if std::fs::remove_dir_all(&p).is_err() {
                failures += 1;
            }
        } else if std::fs::remove_file(&p).is_err() {
            failures += 1;
        }
    }
    if failures > 0 {
        crate::logging::log_error_backend(&format!(
            "[Runtime] legacy purge incomplete: {} entries could not be removed (will retry next launch)",
            failures
        ));
        return Ok(()); // do NOT mark purged — retry on next launch
    }
    activate::mark_legacy_purged(paths);
    crate::logging::log_info_backend(
        "[Runtime] legacy llama.cpp runtime purged (models/ preserved)",
    );
    Ok(())
}

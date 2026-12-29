// Activation: runs at startup BEFORE llama-server is ever spawned.
// Promotes `pending/` to `active/` after a short non-destructive smoke test.
// Any failure keeps the current runtime untouched.
use super::install;
use super::paths::RuntimePaths;
use std::path::Path;
use std::process::Command;

/// Run `server <arg>` with a hard timeout, returning Err on non-zero exit,
/// timeout, or spawn failure. stdout/stderr are drained to avoid pipe
/// deadlocks but kept small by llama.cpp's own verbosity defaults.
fn run_probe(server: &Path, arg: &str) -> Result<String, String> {
    run_probe_timeout(server, arg, 30)
}

fn run_probe_timeout(server: &Path, arg: &str, timeout_secs: u64) -> Result<String, String> {
    use std::io::Read;
    let mut command = Command::new(server);
    command
        .arg(arg)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    crate::core::shell::no_console(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| format!("probe spawn failed: {}", e))?;

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut s) = child.stdout.take() {
                    let _ = s.read_to_string(&mut out);
                }
                let mut err = String::new();
                if let Some(mut s) = child.stderr.take() {
                    let _ = s.read_to_string(&mut err);
                }
                if status.success() {
                    return Ok(format!("{}{}", out, err));
                }
                return Err(format!(
                    "probe '{}' exited {:?}: {}",
                    arg,
                    status.code(),
                    err.chars().take(300).collect::<String>()
                ));
            }
            Ok(None) => {
                if std::time::Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("probe '{}' timed out after {}s", arg, timeout_secs));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => return Err(format!("probe wait failed: {}", e)),
        }
    }
}

/// Strengthened smoke test, run before a pending runtime is activated:
/// 1. `llama-server --version` must exit 0 (binary runs at all).
/// 2. `llama-server --list-devices` must exit 0 — this actually loads the
///    backend shared libraries (ggml-vulkan/cuda/metal), catching runtimes
///    whose DLLs are missing or incompatible. Builds that don't know the
///    flag fall back to the --version result only.
pub fn smoke_test(server: &Path) -> Result<(), String> {
    smoke_test_for_backend(server, "unknown")
}

/// Strengthened smoke test for a specific backend:
/// 1. `llama-server --version` must exit 0.
/// 2. `llama-server --list-devices` must exit 0 AND, for GPU backends
///    (`rocm` / `cuda` / `vulkan` / `metal`), must expose at least one
///    real device (catches broken ROCm/CUDA DLL packs that exit 0 with
///    "Available devices: (none)").
pub fn smoke_test_for_backend(server: &Path, backend: &str) -> Result<(), String> {
    run_probe(server, "--version")?;
    match run_probe(server, "--list-devices") {
        Ok(out) => {
            let bf = super::assets::backend_family(backend);
            if matches!(bf, "rocm" | "cuda" | "vulkan") {
                let devs = crate::gpu::detection::parse_list_devices(&out);
                if devs.is_empty() {
                    return Err(format!(
                        "{} runtime reported no usable GPU devices",
                        backend
                    ));
                }
            }
            Ok(())
        }
        Err(e) => {
            let lower = e.to_lowercase();
            if lower.contains("unknown")
                || lower.contains("unrecognized")
                || lower.contains("invalid")
                || lower.contains("unexpected")
            {
                // Flag unsupported on this build — --version already passed.
                crate::logging::log_info_backend(&format!(
                    "[Runtime] --list-devices unsupported, version check only: {}",
                    e.chars().take(120).collect::<String>()
                ));
                Ok(())
            } else {
                Err(format!("backend device probe failed: {}", e))
            }
        }
    }
}

/// Activate a pending runtime. Returns true when `active/` now holds the
/// new version. On failure the pending dir is removed and active is kept.
pub fn activate_pending(paths: &RuntimePaths) -> Result<bool, String> {
    let meta = {
        let m = install::load_meta(paths);
        match m.pending.clone() {
            Some(p) => p,
            None => return Ok(false),
        }
    };

    if !paths.pending.is_dir() {
        // Metadata says pending but files are gone — clean the record.
        let mut m = install::load_meta(paths);
        m.pending = None;
        install::save_meta(paths, &m).map_err(|e| e.to_string())?;
        return Ok(false);
    }

    // Compatibility re-check: the pending runtime was staged on possibly a
    // different machine profile (OS/arch change, moved data dir). Never
    // activate a runtime that doesn't match this machine.
    let profile = super::hardware::current_profile();
    if meta.platform != profile.platform || meta.architecture != profile.architecture {
        crate::logging::log_error_backend(&format!(
            "[Runtime] pending {} is {}/{} but this machine is {}/{} — discarding",
            meta.tag, meta.platform, meta.architecture, profile.platform, profile.architecture
        ));
        let _ = std::fs::remove_dir_all(&paths.pending);
        let mut m = install::load_meta(paths);
        m.pending = None;
        m.last_error = Some("pending runtime platform mismatch".to_string());
        install::save_meta(paths, &m).map_err(|e| e.to_string())?;
        return Ok(false);
    }

    // Backend re-validation: hardware may have changed while the runtime
    // sat in pending/ (GPU removed, driver downgrade). A CUDA runtime is
    // useless without an NVIDIA GPU; a Vulkan runtime without any GPU.
    // The pending backend family must still be in the current preference
    // list, otherwise discard it — the next update check will select the
    // appropriate backend for the new hardware.
    let backend_fam = super::assets::backend_family(&meta.backend);
    let still_valid = profile
        .preferred_backends
        .iter()
        .any(|b| super::assets::backend_family(b) == backend_fam);
    if !still_valid {
        crate::logging::log_error_backend(&format!(
            "[Runtime] pending {} backend '{}' no longer matches this machine's GPUs — discarding",
            meta.tag, meta.backend
        ));
        let _ = std::fs::remove_dir_all(&paths.pending);
        let mut m = install::load_meta(paths);
        m.pending = None;
        m.last_error = Some("pending runtime backend incompatible with current GPUs".to_string());
        install::save_meta(paths, &m).map_err(|e| e.to_string())?;
        return Ok(false);
    }

    let server = install::find_server_in(&paths.pending)
        .ok_or_else(|| "pending runtime has no llama-server binary".to_string())?;

    if let Err(e) = smoke_test_for_backend(&server, &meta.backend) {
        crate::logging::log_error_backend(&format!(
            "[Runtime] pending {} failed smoke test: {} — keeping current runtime",
            meta.tag, e
        ));
        let _ = std::fs::remove_dir_all(&paths.pending);
        let mut m = install::load_meta(paths);
        m.pending = None;
        // Remember this asset as broken on THIS hardware fingerprint —
        // never re-download it here (prevents install→fail loops), but a
        // hardware change may legitimately retry it.
        let fp = profile.fingerprint.clone();
        if !m
            .rejected_assets
            .iter()
            .any(|r| r.asset_id == meta.asset_id && r.fingerprint == fp)
        {
            m.rejected_assets.push(super::state::RejectedAsset {
                asset_id: meta.asset_id,
                reason: format!("activation smoke test failed: {}", e),
                rejected_at: chrono::Utc::now().to_rfc3339(),
                fingerprint: fp,
            });
        }
        m.last_error = Some(format!("activation failed: {}", e));
        install::save_meta(paths, &m).map_err(|e2| e2.to_string())?;
        return Ok(false);
    }

    // Atomic-ish swap: current active is kept as `backup` (single rollback
    // slot) BEFORE pending is promoted, so a bad release never leaves the
    // user without a working runtime.
    if paths.active.exists() {
        if paths.backup.exists() {
            let _ = std::fs::remove_dir_all(&paths.backup);
        }
        if let Err(e) = std::fs::rename(&paths.active, &paths.backup) {
            return Err(format!("cannot move current runtime to backup: {}", e));
        }
    }
    if let Err(e) = std::fs::rename(&paths.pending, &paths.active) {
        // Roll back: restore previous active from backup.
        if paths.backup.exists() {
            let _ = std::fs::rename(&paths.backup, &paths.active);
        }
        return Err(format!("cannot promote pending runtime: {}", e));
    }

    let mut m = install::load_meta(paths);
    let mut meta = meta;
    meta.status = "active".to_string();
    m.active = Some(meta);
    m.pending = None;
    m.last_error = None;
    install::save_meta(paths, &m).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Post-activation health gate, run at every startup after pending
/// activation and backup self-heal. Two distinct probe levels:
/// - BINARY health (`--version`): the executable runs and its imports
///   resolve. Failure is deterministic → justifies backup rollback.
/// - BACKEND health (`--list-devices`): actually loads backend DLLs
///   (ggml-vulkan/cuda). Failure can be transient (driver busy, device
///   reset) → logged for diagnostics but NEVER triggers a rollback by
///   itself; the activation smoke test remains the authority there.
pub fn ensure_active_healthy(paths: &RuntimePaths) -> bool {
    let probe = |s: &Path| run_probe_timeout(s, "--version", 10);
    let diag = |tag: &str, r: &Result<String, String>| {
        if let Err(e) = r {
            crate::logging::log_error_backend(&format!(
                "[Runtime] {} probe diagnostics: {}",
                tag,
                e.chars().take(200).collect::<String>()
            ));
        }
    };

    let active_server = install::find_server_in(&paths.active);
    let active_result = active_server.as_ref().map(|s| probe(s));
    if let Some(Ok(_)) = active_result {
        // Binary healthy → backend probe is diagnostic only.
        if let Some(s) = active_server.as_ref() {
            let backend = run_probe_timeout(s, "--list-devices", 10);
            diag("active backend", &backend);
        }
        return true;
    }
    if let Some(r) = active_result.as_ref() {
        diag("active binary", r);
    } else {
        crate::logging::log_error_backend(
            "[Runtime] active runtime has no llama-server binary — attempting backup restore",
        );
    }

    // Try the backup slot (same binary-health criterion).
    if let Some(backup_server) = install::find_server_in(&paths.backup) {
        match probe(&backup_server) {
            Ok(_) => {
                if paths.active.exists() {
                    let _ = std::fs::remove_dir_all(&paths.active);
                }
                if std::fs::rename(&paths.backup, &paths.active).is_ok() {
                    crate::logging::log_info_backend(
                        "[Runtime] restored previous working runtime from backup",
                    );
                    return true;
                }
            }
            Err(e) => diag("backup binary", &Err(e)),
        }
    } else {
        crate::logging::log_error_backend("[Runtime] no backup runtime available");
    }
    crate::logging::log_error_backend(
        "[Runtime] no healthy runtime available (active and backup both failed probes)",
    );
    false
}

/// Marker: legacy purge is only attempted once per install and only after
/// the managed runtime passed its smoke test.
pub fn legacy_purge_done(paths: &RuntimePaths) -> bool {
    paths.metadata.join("legacy_purged").is_file()
}

pub fn mark_legacy_purged(paths: &RuntimePaths) {
    let _ = std::fs::write(paths.metadata.join("legacy_purged"), b"1");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::state::{ManagerMeta, RuntimeMeta};

    fn test_paths(tag: &str) -> (RuntimePaths, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "auralyne_activate_test_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        (RuntimePaths::new(&dir), dir)
    }

    fn pending_meta(backend: &str) -> RuntimeMeta {
        RuntimeMeta {
            repository: "ggml-org/llama.cpp".into(),
            tag: "b9999-test".into(),
            asset_id: 42,
            asset_name: "llama-b9999-bin-win-vulkan-x64.zip".into(),
            backend: backend.into(),
            platform: super::super::hardware::current_platform().into(),
            architecture: super::super::hardware::current_arch().into(),
            digest: None,
            installed_at: "2026-01-01T00:00:00Z".into(),
            status: "pending".into(),
        }
    }

    #[test]
    fn pending_backend_incompatible_with_gpus_is_discarded() {
        // A "metal" runtime can never match a Windows/Linux machine's
        // preferred backends — deterministic regardless of test hardware.
        let (paths, dir) = test_paths("backend");
        paths.ensure_dirs().unwrap();
        std::fs::create_dir_all(&paths.pending).unwrap();
        let mut m = ManagerMeta::default();
        m.pending = Some(pending_meta("metal"));
        install::save_meta(&paths, &m).unwrap();

        assert_eq!(activate_pending(&paths).unwrap(), false);
        assert!(install::load_meta(&paths).pending.is_none());
        assert!(paths.pending.exists() == false || !paths.pending.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pending_matching_backend_passes_gate() {
        // "cpu" is in every platform's preferred_backends → the backend
        // gate passes; activation then fails later at the server lookup
        // (empty pending dir), which is fine — we only assert the meta
        // record was NOT rejected as backend-incompatible.
        let (paths, dir) = test_paths("cpu");
        paths.ensure_dirs().unwrap();
        std::fs::create_dir_all(&paths.pending).unwrap();
        let mut m = ManagerMeta::default();
        m.pending = Some(pending_meta("cpu"));
        install::save_meta(&paths, &m).unwrap();

        // Backend gate passed → fails later at the missing-binary lookup,
        // proving it was NOT rejected as backend-incompatible.
        let err = activate_pending(&paths).unwrap_err();
        assert!(err.contains("llama-server"), "unexpected: {}", err);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_active_healthy_without_runtime_returns_false() {
        // No active, no backup → probe impossible → false, nothing crashes.
        let (paths, dir) = test_paths("health");
        paths.ensure_dirs().unwrap();
        assert!(!ensure_active_healthy(&paths));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Write a garbage file where llama-server.exe is expected — spawning
    /// it fails deterministically, simulating a corrupted runtime.
    fn plant_broken_server(dir: &std::path::Path) {
        std::fs::create_dir_all(dir).unwrap();
        let name = if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        };
        std::fs::write(dir.join(name), b"not a real binary").unwrap();
    }

    #[test]
    fn rollback_both_faulty_keeps_active_and_does_not_loop() {
        let (paths, dir) = test_paths("rollback");
        paths.ensure_dirs().unwrap();
        plant_broken_server(&paths.active);
        plant_broken_server(&paths.backup);

        // Both probes fail → false, and `active` must NOT be deleted
        // (it's the only remaining candidate).
        assert!(!ensure_active_healthy(&paths));
        assert!(paths.active.join(if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        }).exists());

        // Second call: same deterministic result, no state mutated —
        // no rollback loop possible (function is read-only on failure).
        assert!(!ensure_active_healthy(&paths));
        assert!(paths.active.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rollback_faulty_active_no_backup_returns_false() {
        let (paths, dir) = test_paths("nobackup");
        paths.ensure_dirs().unwrap();
        plant_broken_server(&paths.active);
        assert!(!ensure_active_healthy(&paths));
        assert!(paths.active.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

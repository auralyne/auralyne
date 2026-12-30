// RuntimeManager — orchestrates discovery, update checks, background
// download/install and deferred activation for llama.cpp runtimes.
//
// Invariants:
// - The runtime in use during a session is NEVER modified.
// - Activation happens only at startup, before llama-server is spawned.
// - All network work is async, timeout-bound and failure-tolerant.
mod activate;
mod assets;
mod clean;
mod commands;
pub(crate) mod download;
pub(crate) mod github;
mod hardware;
mod install;
mod machine;
mod paths;
mod state;
pub(crate) mod unsloth;

pub use commands::*;
use github::GithubClient;
use hardware::HardwareProfile;
use paths::RuntimePaths;
use state::RuntimeStatusInfo as Status;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Manager};

pub use state::{RuntimeState, RuntimeStatusInfo};

pub struct RuntimeManager {
    paths: RuntimePaths,
    /// Effective llama_path resolved at startup (managed active or legacy).
    runtime_path: PathBuf,
    /// legacy project_root/llama.cpp, kept for purge decision + fallback.
    legacy_dir: PathBuf,
    profile: HardwareProfile,
    /// True when runtime_path comes from the custom-runtime override —
    /// managed download/activation is bypassed entirely.
    custom: bool,
    inner: Mutex<Inner>,
}

struct Inner {
    state: RuntimeState,
    status: Status,
    download_bytes: u64,
    total_bytes: u64,
    available: Option<(String, String)>,
    error: Option<String>,
    update_task: Option<tauri::async_runtime::JoinHandle<()>>,
}

static MANAGER: OnceLock<Arc<RuntimeManager>> = OnceLock::new();

pub fn manager() -> Option<Arc<RuntimeManager>> {
    MANAGER.get().cloned()
}

/// Custom llama.cpp runtime override: `AURALYNE_LLAMA_PATH` env var or
/// `<data>/runtime/custom-path.txt` holding a directory that contains a
/// llama-server build. Lets users run runtimes Auralyne doesn't ship —
/// e.g. self-compiled ROCm/HIP llama.cpp for GPUs that ggml-org binaries
/// don't support yet (RDNA4/gfx1200). When it resolves to a usable
/// binary it replaces the managed runtime for the whole session and
/// managed update checks are skipped.
fn custom_runtime_dir(data_dir: &Path) -> Option<PathBuf> {
    let raw = std::env::var("AURALYNE_LLAMA_PATH")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string(data_dir.join("runtime").join("custom-path.txt"))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })?;
    let dir = PathBuf::from(raw);
    crate::core::find_llama_server(&dir).map(|_| dir)
}

/// Initialize the manager and resolve the effective llama_path.
/// MUST be called in main() before LlamaClient construction.
/// Returns the llama_path to use for this session.
pub fn init(data_dir: &Path, project_root: &Path) -> PathBuf {
    let paths = RuntimePaths::new(data_dir);
    let _ = paths.ensure_dirs();
    let legacy_dir = project_root.join("llama.cpp");
    let profile = hardware::current_profile();

    // Custom runtime override — bypasses managed activation/updates.
    if let Some(dir) = custom_runtime_dir(data_dir) {
        crate::logging::log_info_backend(&format!(
            "[Runtime] custom llama.cpp runtime override: {}",
            dir.display()
        ));
        let status = Status {
            state: RuntimeState::Active,
            runtime_path: dir.display().to_string(),
            source: "custom".to_string(),
            installed_version: None,
            installed_backend: None,
            installed_arch: None,
            installed_at: None,
            available_version: None,
            available_backend: None,
            last_check_at: None,
            downloaded_bytes: 0,
            total_bytes: 0,
            error: None,
            pending_version: None,
        };
        let mgr = Arc::new(RuntimeManager {
            paths,
            runtime_path: dir.clone(),
            legacy_dir,
            profile,
            custom: true,
            inner: Mutex::new(Inner {
                state: RuntimeState::Active,
                status,
                download_bytes: 0,
                total_bytes: 0,
                available: None,
                error: None,
                update_task: None,
            }),
        });
        let _ = MANAGER.set(mgr);
        return dir;
    }

    // Persist machine characteristics (data/runtime/metadata/machine.json)
    // and detect hardware changes — a GPU swap changes the fingerprint and
    // the update check will select the appropriate backend for the new set.
    match machine::detect_change(&paths, &profile) {
        machine::MachineChange::FirstRun => {
            crate::logging::log_info_backend(
                "[Runtime] first run on this machine — recording hardware profile",
            );
        }
        machine::MachineChange::Same => {}
        machine::MachineChange::Changed => {
            let reason = machine::load(&paths)
                .map(|prev| machine::change_reason(&prev.profile, &profile))
                .unwrap_or("hardware fingerprint");
            crate::logging::log_info_backend(&format!(
                "[Runtime] {} change detected — re-selecting runtime backend",
                reason
            ));
        }
    }
    if let Err(e) = machine::record_detection(&paths, &profile) {
        crate::logging::log_info_backend(&format!(
            "[Runtime] could not write machine.json: {}",
            e
        ));
    }

    // 1. Pending activation BEFORE any runtime use.
    if paths.pending.is_dir() {
        match activate::activate_pending(&paths) {
            Ok(true) => {
                crate::logging::log_info_backend(
                    "[Runtime] pending llama.cpp runtime activated",
                );
            }
            Ok(false) => {}
            Err(e) => crate::logging::log_error_backend(&format!(
                "[Runtime] activation error: {}",
                e
            )),
        }
    }

    // 1b. Self-heal: if `active` lost its server binary (corruption,
    // interrupted activation) but `backup` is intact, promote the backup.
    if !paths.active_has_server() && paths.backup_has_server() {
        if paths.active.exists() {
            let _ = std::fs::remove_dir_all(&paths.active);
        }
        if std::fs::rename(&paths.backup, &paths.active).is_ok() {
            crate::logging::log_info_backend(
                "[Runtime] active runtime missing — restored from backup",
            );
        }
    }

    // 1c. Health gate: probe the active runtime; if broken, atomically
    // restore the backup (last known-good runtime always wins).
    if paths.active_has_server() && !activate::ensure_active_healthy(&paths) {
        crate::logging::log_error_backend(
            "[Runtime] continuing without a verified runtime — llama-server spawn may fail",
        );
    }

    // 2. Resolve effective runtime path.
    let (runtime_path, source) = if paths.active_has_server() {
        (paths.active.clone(), "managed")
    } else if crate::core::find_llama_server(&legacy_dir).is_some() {
        (legacy_dir.clone(), "legacy")
    } else {
        // Nothing usable — still prefer managed dir so a future activation
        // lands somewhere sane; legacy path keeps old error messages.
        (legacy_dir.clone(), "none")
    };

    let meta = install::load_meta(&paths);
    let state = if paths.active_has_server() {
        RuntimeState::Active
    } else {
        RuntimeState::NotInstalled
    };

    let status = Status {
        state,
        runtime_path: runtime_path.display().to_string(),
        source: source.to_string(),
        installed_version: meta.active.as_ref().map(|a| a.tag.clone()),
        installed_backend: meta.active.as_ref().map(|a| a.backend.clone()),
        installed_arch: meta.active.as_ref().map(|a| a.architecture.clone()),
        installed_at: meta.active.as_ref().map(|a| a.installed_at.clone()),
        available_version: None,
        available_backend: None,
        last_check_at: meta.last_check_at.clone(),
        downloaded_bytes: 0,
        total_bytes: 0,
        error: meta.last_error.clone(),
        pending_version: meta.pending.map(|p| p.tag),
    };

    let mgr = Arc::new(RuntimeManager {
        paths,
        runtime_path: runtime_path.clone(),
        legacy_dir,
        profile,
        custom: false,
        inner: Mutex::new(Inner {
            state,
            status,
            download_bytes: 0,
            total_bytes: 0,
            available: None,
            error: None,
            update_task: None,
        }),
    });
    let _ = MANAGER.set(mgr);

    // Deferred legacy purge: internal guards ensure it only runs once a
    // managed runtime is active and verified, and models/ is always kept.
    if let Some(m) = manager() {
        let paths = m.paths().clone();
        let legacy = m.legacy_dir().to_path_buf();
        std::thread::spawn(move || {
            let _ = clean::purge_legacy_runtime(&paths, &legacy);
        });
    }

    manager().unwrap().runtime_path().to_path_buf()
}

impl RuntimeManager {
    pub fn paths(&self) -> &RuntimePaths {
        &self.paths
    }

    pub fn runtime_path(&self) -> &Path {
        &self.runtime_path
    }

    /// True when runtime_path comes from the custom-runtime override.
    pub fn is_custom(&self) -> bool {
        self.custom
    }

    /// Managed runtime dir (data/runtime/active) when it holds a usable
    /// llama-server — even while a custom override is active. Lets the
    /// spawn path fall back to the managed build for workloads the custom
    /// runtime handles poorly (e.g. ROCm builds can't map MoE host
    /// experts, so heavy --n-cpu-moe offload runs faster on Vulkan).
    pub fn managed_active_dir(&self) -> Option<PathBuf> {
        if self.paths.active_has_server() {
            Some(self.paths.active.clone())
        } else {
            None
        }
    }

    /// Backend preference order for this machine (managed-asset
    /// selection vocabulary — ROCm appears only when a host ROCm/HIP
    /// runtime exists, since ggml-org win-rocm zips are not
    /// self-contained). Spawn-time candidate ranking may add ROCm back
    /// when a self-contained third-party build (Unsloth) is detected.
    pub fn preferred_backends(&self) -> &[String] {
        &self.profile.preferred_backends
    }

    pub fn legacy_dir(&self) -> &Path {
        &self.legacy_dir
    }

    pub fn status(&self) -> Status {
        self.inner.lock().unwrap().status.clone()
    }

    fn set_state(&self, state: RuntimeState, app: Option<&AppHandle>) {
        let mut inner = self.inner.lock().unwrap();
        inner.state = state;
        inner.status.state = state;
        if let Some(h) = app {
            emit_to_frontend(h, &inner.status);
        }
    }

    fn snapshot(&self) -> Status {
        self.inner.lock().unwrap().status.clone()
    }

    /// Kick off the startup update check. Non-blocking; safe to call once.
    /// `app` is used for progress/status events to the frontend.
    pub fn check_for_update(self: Arc<Self>, app: AppHandle) {
        let mut inner = self.inner.lock().unwrap();
        if inner.update_task.is_some() {
            return; // already running
        }
        let this = self.clone();
        let handle = tauri::async_runtime::spawn(async move {
            this.run_update_check(app).await;
        });
        inner.update_task = Some(handle);
    }

    /// Awaitable variant of `check_for_update` for the startup launcher:
    /// runs the check inline when idle, or waits for an in-flight check
    /// to reach a settled state. Returns when runtime work is done —
    /// pending runtimes are already auto-activated inside the check.
    pub async fn check_for_update_awaited(self: Arc<Self>, app: AppHandle) {
        let already_running = self.inner.lock().unwrap().update_task.is_some();
        if already_running {
            // Poll until the background task leaves its busy states.
            for _ in 0..(15 * 60) {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                let busy = matches!(
                    self.status().state,
                    RuntimeState::Checking
                        | RuntimeState::Downloading
                        | RuntimeState::Verifying
                        | RuntimeState::Extracting
                        | RuntimeState::Activating
                        | RuntimeState::Cleaning
                );
                if !busy {
                    return;
                }
            }
            return;
        }
        self.run_update_check(app).await;
    }

    async fn run_update_check(self: Arc<Self>, app: AppHandle) {
        if self.custom {
            return; // custom runtime override — never touch managed assets
        }
        self.set_state(RuntimeState::Checking, Some(&app));

        // Platform gate (e.g. glibc on Linux) — fail fast, keep current runtime.
        if let Err(e) = hardware::platform_compat_check() {
            self.fail(&app, &e);
            return;
        }

        let client = GithubClient::new();
        let early_meta = install::load_meta(&self.paths);
        let rejected = early_meta.rejected_ids_for(&self.profile.fingerprint);
        let etag = early_meta.etag;
        // llama.cpp marks every binary build (bXXXX) as prerelease, so
        // /releases/latest returns marker releases without binaries. Scan the
        // recent releases (newest first) and pick the first non-draft one
        // that contains an asset compatible with this machine.
        // One automatic retry on transient network failure.
        let fetched = {
            let mut attempt = 0u8;
            loop {
                attempt += 1;
                match client.fetch_recent(etag.as_deref()).await {
                    Ok(o) => break Ok(o),
                    Err(e) if attempt < 2 => {
                        crate::logging::log_info_backend(&format!(
                            "[Runtime] release fetch failed (attempt {}), retrying: {}",
                            attempt, e
                        ));
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                    Err(e) => break Err(e),
                }
            }
        };
        let releases = match fetched {
            Ok(github::FetchListOutcome::NotModified { etag }) => {
                let mut m = install::load_meta(&self.paths);
                m.last_check_at = Some(chrono::Utc::now().to_rfc3339());
                m.etag = etag.or(m.etag);
                let has_pending = m.pending.is_some();
                let pending_tag = m.pending.as_ref().map(|p| p.tag.clone());
                let _ = install::save_meta(&self.paths, &m);
                {
                    let mut inner = self.inner.lock().unwrap();
                    inner.status.pending_version = pending_tag;
                }
                self.set_state(
                    if has_pending {
                        RuntimeState::PendingActivation
                    } else if self.paths.active_has_server() {
                        RuntimeState::Active
                    } else {
                        RuntimeState::NotInstalled
                    },
                    Some(&app),
                );
                self.emit_status(&app);
                return;
            }
            Ok(github::FetchListOutcome::Fresh { releases, etag }) => {
                let mut m = install::load_meta(&self.paths);
                m.etag = etag;
                let _ = install::save_meta(&self.paths, &m);
                releases
            }
            Err(e) => {
                let offline = e.contains("error sending")
                    || e.contains("dns")
                    || e.contains("connect")
                    || e.contains("timed out")
                    || e.contains("timeout");
                crate::logging::log_info_backend(&format!("[Runtime] update check failed: {}", e));
                self.set_state(
                    if offline {
                        RuntimeState::Offline
                    } else {
                        RuntimeState::Error
                    },
                    Some(&app),
                );
                {
                    let mut inner = self.inner.lock().unwrap();
                    inner.error = Some(e);
                    inner.status.error = inner.error.clone();
                }
                self.emit_status(&app);
                return;
            }
        };

        let mut chosen: Option<(github::GithubRelease, assets::SelectedAsset)> = None;
        for rel in releases.iter().filter(|r| !r.draft) {
            if let Ok(sel) = assets::select_asset(&rel.assets, &self.profile, &rejected) {
                chosen = Some((rel.clone(), sel));
                break;
            }
        }
        let Some((release, selected)) = chosen else {
            let msg = "no compatible llama.cpp runtime asset in recent releases".to_string();
            crate::logging::log_error_backend(&format!("[Runtime] {}", msg));
            self.set_state(RuntimeState::Error, Some(&app));
            {
                let mut inner = self.inner.lock().unwrap();
                inner.error = Some(msg.clone());
                inner.status.error = Some(msg);
            }
            self.emit_status(&app);
            return;
        };

        {
            let mut m = install::load_meta(&self.paths);
            m.last_check_at = Some(chrono::Utc::now().to_rfc3339());
            m.last_release_tag = Some(release.tag_name.clone());
            let _ = install::save_meta(&self.paths, &m);
        }

        {
            let mut inner = self.inner.lock().unwrap();
            inner.available = Some((release.tag_name.clone(), selected.class.backend.clone()));
            inner.status.available_version = Some(release.tag_name.clone());
            inner.status.available_backend = Some(selected.class.backend.clone());
        }

        // Compare with installed: same tag + same asset id + same digest → up to date.
        let meta = install::load_meta(&self.paths);
        let same = meta
            .active
            .as_ref()
            .map(|a| {
                a.tag == release.tag_name
                    && a.asset_id == selected.asset.id
                    && (a.digest.is_none()
                        || selected.asset.digest.is_none()
                        || a.digest == selected.asset.digest)
            })
            .unwrap_or(false);
        // Also treat pending==selected as already handled.
        let pending_same = meta
            .pending
            .as_ref()
            .map(|p| p.tag == release.tag_name && p.asset_id == selected.asset.id)
            .unwrap_or(false);

        if same {
            self.set_state(RuntimeState::UpToDate, Some(&app));
            self.emit_status(&app);
            return;
        }
        if pending_same {
            // A staged runtime is NOT "up to date": it still has to be
            // activated before any model can load. Reporting UpToDate
            // here made the first-run flow skip activation entirely.
            self.set_state(RuntimeState::PendingActivation, Some(&app));
            {
                let mut inner = self.inner.lock().unwrap();
                inner.status.pending_version =
                    meta.pending.as_ref().map(|p| p.tag.clone());
            }
            self.emit_status(&app);
            return;
        }

        // New compatible release → background download + install.
        self.set_state(RuntimeState::UpdateAvailable, Some(&app));
        self.emit_status(&app);

        // We are inside the background task spawned by check_for_update.
        self.set_state(RuntimeState::Downloading, Some(&app));
        self.emit_status(&app);

        // Live progress: throttled to ~2 events/sec, updates status + emits.
        let progress = Arc::new(Mutex::new((0u64, 0u64, std::time::Instant::now())));
        let progress_dl = progress.clone();
        let this_prog = self.clone();
        let app_prog = app.clone();
        let on_progress = move |done: u64, total: u64| {
            let mut p = progress_dl.lock().unwrap();
            p.0 = done;
            p.1 = total;
            if p.2.elapsed() >= std::time::Duration::from_millis(500) {
                p.2 = std::time::Instant::now();
                let mut inner = this_prog.inner.lock().unwrap();
                inner.download_bytes = done;
                inner.total_bytes = total;
                inner.status.downloaded_bytes = done;
                inner.status.total_bytes = total;
                let snap = inner.status.clone();
                drop(inner);
                emit_to_frontend(&app_prog, &snap);
            }
        };

        let stage_result = install::stage_update(
            &self.paths,
            &release,
            &selected,
            &self.profile,
            &on_progress,
        )
        .await;

        match stage_result {
            Ok((stage_dir, rmeta)) => {
                // Refresh progress into status before state transitions.
                let (d, t, _) = *progress.lock().unwrap();
                {
                    let mut inner = self.inner.lock().unwrap();
                    inner.download_bytes = d;
                    inner.total_bytes = t;
                    inner.status.downloaded_bytes = d;
                    inner.status.total_bytes = t;
                }
                self.set_state(RuntimeState::Verifying, Some(&app));
                self.emit_status(&app);
                // verify_digest already ran inside stage_update; extraction
                // done too. Mark pending.
                self.set_state(RuntimeState::Extracting, Some(&app));
                self.emit_status(&app);
                if let Err(e) = install::mark_pending(&self.paths, &stage_dir, &rmeta) {
                    self.fail(&app, &format!("mark pending: {}", e));
                    return;
                }
                // The pending runtime now targets this machine's hardware.
                machine::mark_runtime_for(&self.paths, &self.profile, &rmeta.backend);
                self.set_state(RuntimeState::PendingActivation, Some(&app));
                {
                    let mut inner = self.inner.lock().unwrap();
                    inner.status.pending_version = Some(rmeta.tag.clone());
                }
                self.emit_status(&app);
                crate::logging::log_info_backend(&format!(
                    "[Runtime] {} ready — will activate on next launch",
                    rmeta.tag
                ));
                // Cleanup old managed artifacts (not the active runtime).
                self.set_state(RuntimeState::Cleaning, Some(&app));
                clean::clean_managed(&self.paths);
                // Legacy purge: only once a managed runtime is *active*.
                // At this point pending isn't active yet, so purge is
                // deferred to post-activation next launch — handled in init.
                // The staged runtime still needs activation: report
                // PendingActivation (not UpToDate) so the first-run flow
                // activates it instead of skipping straight to models.
                let has_pending = install::load_meta(&self.paths).pending.is_some();
                self.set_state(
                    if has_pending {
                        RuntimeState::PendingActivation
                    } else {
                        RuntimeState::UpToDate
                    },
                    Some(&app),
                );
                self.emit_status(&app);

                // Auto-activate instead of waiting for the next launch:
                // the user would otherwise keep inference on the previous
                // (possibly CPU-only) backend until they restart the app.
                // mark_activated inside refreshes the status to ACTIVE.
                self.try_activate_now(&app).await;
            }
            Err(e) => {
                // Clean partial download on hard failure.
                let backend_key = if selected.class.backend_version.is_empty() {
                    selected.class.backend.clone()
                } else {
                    format!("{}-{}", selected.class.backend, selected.class.backend_version)
                };
                // Remove the staged archive whatever its extension
                // (.zip on Windows/macOS assets, .tar.gz/.tgz on Linux).
                let stage_prefix = format!(
                    "{}-{}-{}-{}",
                    sanitize_tag(&release.tag_name),
                    self.profile.platform,
                    self.profile.architecture,
                    backend_key
                );
                if let Ok(entries) = std::fs::read_dir(&self.paths.downloads) {
                    for e in entries.flatten() {
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.starts_with(&stage_prefix) {
                            let _ = std::fs::remove_file(e.path());
                        }
                    }
                }
                self.fail(&app, &e);
            }
        }
    }

    fn fail(&self, app: &AppHandle, msg: &str) {
        crate::logging::log_error_backend(&format!("[Runtime] update failed: {}", msg));
        install::set_state_error(&self.paths, msg);
        self.set_state(RuntimeState::Error, Some(app));
        {
            let mut inner = self.inner.lock().unwrap();
            inner.error = Some(msg.to_string());
            inner.status.error = Some(msg.to_string());
        }
        self.emit_status(app);
    }

    fn emit_status(&self, app: &AppHandle) {
        emit_to_frontend(app, &self.snapshot());
    }

    /// Refresh the status snapshot after an on-demand activation
    /// (first-run setup). Mirrors what init() would report on next launch.
    pub fn mark_activated(&self, app: Option<&AppHandle>) {
        let meta = install::load_meta(&self.paths);
        let active = meta.active.clone();
        {
            let mut inner = self.inner.lock().unwrap();
            inner.status.state = if self.paths.active_has_server() {
                RuntimeState::Active
            } else {
                RuntimeState::NotInstalled
            };
            inner.status.runtime_path = if self.paths.active_has_server() {
                self.paths.active.display().to_string()
            } else {
                inner.status.runtime_path.clone()
            };
            inner.status.source = if self.paths.active_has_server() {
                "managed".to_string()
            } else {
                inner.status.source.clone()
            };
            inner.status.installed_version = active.as_ref().map(|a| a.tag.clone());
            inner.status.installed_backend = active.as_ref().map(|a| a.backend.clone());
            inner.status.installed_arch = active.as_ref().map(|a| a.architecture.clone());
            inner.status.installed_at = active.as_ref().map(|a| a.installed_at.clone());
            inner.status.pending_version = None;
            // Surface the manager's recorded error (e.g. a rejected
            // pending runtime) instead of reporting a clean slate —
            // a failed on-demand activation must not look "up to date".
            inner.status.error = meta.last_error.clone();
            inner.error = meta.last_error.clone();
        }
        if let Some(h) = app {
            self.emit_status(h);
        }
    }

    /// Activate a freshly staged runtime immediately instead of waiting
    /// for the next launch. Repoints llama_path and stops any running
    /// llama-server so the next model load spawns the new backend
    /// (e.g. Vulkan instead of the CPU-only build installed at startup).
    async fn try_activate_now(&self, app: &AppHandle) {
        match activate::activate_pending(&self.paths) {
            Ok(true) => {
                crate::logging::log_info_backend(
                    "[Runtime] staged runtime activated mid-session",
                );
                let active = self.paths.active.clone();
                let state = app.state::<crate::core::AppState>();
                *state.llama_path.lock().await = active;
                // A running server still executes the OLD runtime binary —
                // stop it so the next message cold-starts on the new one.
                // NEVER kill mid-generation: an in-flight stream would die
                // with a bare TCP reset ("Failed to read chunk … os error
                // 10054"). The path is already repointed, so the old server
                // simply keeps serving until the idle watchdog (or the next
                // model/context change) replaces it on the new runtime.
                let (running, in_flight) = {
                    let llama = state.llama.lock().await;
                    let running = matches!(llama.health_check().await, Ok(true));
                    let in_flight = llama
                        .in_flight
                        .load(std::sync::atomic::Ordering::SeqCst);
                    (running, in_flight)
                };
                if running && in_flight > 0 {
                    crate::logging::log_info_backend(
                        "[Runtime] llama-server kept alive — generation in flight; swap deferred to next restart",
                    );
                } else if running {
                    let llama = state.llama.lock().await;
                    if let Err(e) = llama.stop_server().await {
                        crate::logging::log_info_backend(&format!(
                            "[Runtime] failed to stop llama-server for runtime swap: {}",
                            e
                        ));
                    } else {
                        crate::logging::log_info_backend(
                            "[Runtime] stopped llama-server — it will respawn on the new runtime",
                        );
                    }
                }
                self.mark_activated(Some(app));
            }
            Ok(false) => {}
            Err(e) => {
                crate::logging::log_info_backend(&format!(
                    "[Runtime] mid-session activation failed: {}",
                    e
                ));
            }
        }
    }

    /// Abort an in-flight update check/download. The `.part` archive is kept
    /// so a later check resumes where it stopped; state returns to a neutral
    /// value derived from what's installed.
    pub fn cancel_update(&self, app: &AppHandle) {
        let handle = {
            let mut inner = self.inner.lock().unwrap();
            inner.update_task.take()
        };
        if let Some(h) = handle {
            h.abort();
        }
        self.set_state(
            if self.paths.active_has_server() {
                RuntimeState::Active
            } else {
                RuntimeState::NotInstalled
            },
            Some(app),
        );
        self.emit_status(app);
    }
}

/// Tauri 1.x: events go through the main window, not AppHandle::emit.
fn emit_to_frontend(app: &AppHandle, status: &Status) {
    if let Some(w) = app.get_window("main") {
        let _ = w.emit("runtime_status_changed", status);
    }
}

fn sanitize_tag(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect()
}

// Re-export for commands module.

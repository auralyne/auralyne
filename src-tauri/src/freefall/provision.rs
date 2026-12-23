//! Extension payload + Python runtime provisioning for Auralyne Flow.
//!
//! Layout under `<plugins>/extensions/auralyne-freefall/`:
//!   extension.json   — manifest shipped inside the marketplace zip
//!   brain/           — the freefall Python package source (pyproject + src)
//!   venv/            — uv-managed CPython + `uv pip install ./brain`
//!   data/  runs/     — FREEFALL_DATA_DIR / FREEFALL_RUNS_DIR at runtime
//!
//! Provisioning mirrors the Blender MCP bootstrap: a standalone `uv`
//! binary lives in the shared tools dir (`<data>/Auralyne/tools/uv`),
//! fetched once from the official astral-sh release when missing. `uv`
//! then fetches a managed CPython — users never need Python installed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use tokio::process::Command;

use crate::core::AppState;
use crate::plugins::PluginManager;

pub const EXTENSION_ID: &str = "auralyne-freefall";
const READY_MARKER: &str = ".auralyne-ready";
/// Written next to `extensions/` when the user uninstalls Auralyne Flow —
/// the first-launch auto-installer must never resurrect it.
const REMOVED_MARKER: &str = ".auralyne-flow-removed";
/// The extension payload ships INSIDE the app binary (1.4 MB zip) so a
/// fresh install gets Auralyne Flow without a Marketplace round-trip.
/// Refresh this file whenever the payload version changes.
const BUNDLED_ZIP: &[u8] = include_bytes!("../../resources/freefall-extension.zip");

#[derive(Debug, Clone, Deserialize)]
pub struct ExtensionManifest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub brain_version: String,
}

pub fn ext_dir() -> PathBuf {
    PluginManager::global().root().join("extensions").join(EXTENSION_ID)
}

fn manifest_path() -> PathBuf {
    ext_dir().join("extension.json")
}

pub fn is_installed_sync() -> bool {
    manifest_path().is_file() && ext_dir().join("brain").join("pyproject.toml").is_file()
}

pub fn manifest() -> Option<ExtensionManifest> {
    let raw = std::fs::read_to_string(manifest_path()).ok()?;
    serde_json::from_str(&raw).ok()
}

/// True when the venv exists and was built for the installed payload.
pub fn is_provisioned_sync() -> bool {
    let Some(m) = manifest() else { return false };
    let ready = ext_dir().join(READY_MARKER);
    let Ok(tag) = std::fs::read_to_string(&ready) else { return false };
    python_exe().is_file() && tag.trim() == format!("{}:{}", m.version, m.brain_version)
}

pub fn python_exe() -> PathBuf {
    let venv = ext_dir().join("venv");
    if cfg!(windows) {
        venv.join("Scripts").join("python.exe")
    } else {
        venv.join("bin").join("python")
    }
}

/// The REAL interpreter behind the venv, for spawning the brain process.
/// uv-created venvs place a tiny redirector at `Scripts/python.exe` which
/// re-executes the base interpreter as a CHILD process — and that child
/// allocates its own visible console when we spawn the redirector with
/// CREATE_NO_WINDOW (the popup users saw on every launch). Spawning the
/// base interpreter directly with `__PYVENV_LAUNCHER__` pointing at the
/// venv launcher yields the identical environment with zero children.
pub fn brain_python() -> PathBuf {
    let venv = ext_dir().join("venv");
    if let Ok(cfg) = std::fs::read_to_string(venv.join("pyvenv.cfg")) {
        for line in cfg.lines() {
            if let Some(val) = line.trim().strip_prefix("home").and_then(|r| r.trim_start().strip_prefix('=')) {
                let py = PathBuf::from(val.trim()).join(if cfg!(windows) { "python.exe" } else { "python" });
                if py.is_file() {
                    return py;
                }
            }
        }
    }
    python_exe()
}

pub fn data_dir() -> PathBuf {
    ext_dir().join("data")
}

pub fn runs_dir() -> PathBuf {
    ext_dir().join("runs")
}

// ------------------------------------------------------------------
// Bundled first-launch install
// ------------------------------------------------------------------

fn removed_marker() -> PathBuf {
    PluginManager::global().root().join(REMOVED_MARKER)
}

/// True once the user uninstalled Auralyne Flow from Extensions — the
/// bundled installer stays out of the way forever after.
pub fn was_removed_by_user() -> bool {
    removed_marker().is_file()
}

/// Extract the bundled payload into the extensions dir. Runs once per
/// install: skipped when files already exist (any version — updates stay
/// a Marketplace concern) or when the user removed the extension.
/// Synchronous + blocking — call from `spawn_blocking`.
pub fn ensure_bundled_installed() -> Result<()> {
    if is_installed_sync() || was_removed_by_user() {
        return Ok(());
    }
    let plugins = PluginManager::global().root();
    let staging = plugins.join("extensions").join(".freefall-bundled-tmp");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    let zip_path = plugins.join(".freefall-bundled.zip");
    std::fs::write(&zip_path, BUNDLED_ZIP)?;
    let res = crate::runtime::download::extract_zip_safe(&zip_path, &staging)
        .map_err(|e| anyhow::anyhow!("bundled Auralyne Flow payload: {}", e));
    let _ = std::fs::remove_file(&zip_path);
    res?;
    // Only swap in when the payload looks complete — a half-extracted
    // staging dir must never masquerade as an install.
    if !staging.join("extension.json").is_file()
        || !staging.join("brain").join("pyproject.toml").is_file()
    {
        let _ = std::fs::remove_dir_all(&staging);
        bail!("bundled Auralyne Flow payload is incomplete");
    }
    let target = ext_dir();
    if target.exists() {
        std::fs::remove_dir_all(&target)?;
    }
    std::fs::rename(&staging, &target).or_else(|_| -> Result<()> {
        // Cross-volume rename can fail — fall back to a copy.
        copy_dir_all(&staging, &target)?;
        std::fs::remove_dir_all(&staging)?;
        Ok(())
    })?;
    crate::logging::log_info_backend("[FreeFall] bundled Auralyne Flow installed");
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------
// Model resolution — map Auralyne's engine selection onto a Freefall
// provider spec + environment for the brain process.
// ------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct BrainModel {
    /// `vendor:model` spec passed as --provider/--decider.
    pub provider_spec: String,
    pub decider_spec: String,
    /// Env vars injected into the brain process (keys, base URLs).
    pub env: Vec<(String, String)>,
    /// Human-readable label for the overlay/status.
    pub label: String,
    /// False when the chosen engine cannot see images — the planner
    /// needs vision, so callers should warn before starting.
    pub vision_ok: bool,
    pub vision_warning: String,
    /// Hard blocker: vision is definitively impossible (local engine
    /// without a projector — llama-server rejects image input outright).
    /// Starting anyway guarantees the brain's first screenshot call fails,
    /// so start_session refuses early with this message instead.
    pub vision_blocker: Option<String>,
}

fn vision_verdict(vision_ok: bool, reason: &str) -> (String, Option<String>) {
    let warning = if vision_ok {
        String::new()
    } else {
        format!(
            "Local model has no usable vision projector ({}). Auralyne Flow needs a vision model — pick an API model with vision or a multimodal GGUF.",
            reason
        )
    };
    // Local engine without a confirmed projector can never accept the
    // brain's screenshots — llama-server answers HTTP 500 "image
    // input is not supported". Fail fast instead of a dead session.
    let blocker = if vision_ok {
        None
    } else {
        Some(format!(
            "The local model has no vision projector ({}), so Auralyne Flow cannot understand the screen. Pick a vision-capable API model in the model picker, or use a multimodal GGUF with its mmproj.",
            reason
        ))
    };
    (warning, blocker)
}

/// Effective vision verdict for a local model: the GGUF must have a
/// usable projector AND the user's Vision toggle must be on — the spawn
/// path passes `--mmproj` only when both hold, so either failure means
/// llama-server answers HTTP 500 to the brain's screenshots.
fn local_vision_ok(detection: &crate::vision::VisionDetection, vision_enabled: bool) -> bool {
    vision_enabled
        && matches!(detection.state, crate::vision::VisionState::VisionExternal)
}

/// Reason string explaining WHY vision is unavailable, for blocker text.
fn local_vision_reason(
    detection: &crate::vision::VisionDetection,
    vision_enabled: bool,
) -> String {
    if !vision_enabled
        && matches!(detection.state, crate::vision::VisionState::VisionExternal)
    {
        "vision is turned off in the model settings".to_string()
    } else {
        detection.reason.clone()
    }
}

/// Instant, lock-free vision verdict for the currently selected local
/// model: resolves the GGUF from `current_model` and reads its metadata
/// directly. The llama mutex is held for the whole model load during a
/// switch, so going through `llama.vision_detection()` here used to
/// delay the check by minutes — exactly when the user needs the answer.
/// Returns (model_name, detection, vision_enabled); None when no model
/// is selected or its file cannot be resolved (caller falls back to
/// llama_spec).
pub async fn local_vision_precheck(
    state: &AppState,
) -> Option<(String, crate::vision::VisionDetection, bool)> {
    let model_name = state.current_model.lock().await.clone();
    if model_name.trim().is_empty() {
        return None;
    }
    let models_dir = state.model_downloader.dir().await;
    let path = crate::core::resolve_model_file(&models_dir, &model_name)?;
    let vision_enabled = state
        .db
        .get_user_settings()
        .map(|s| s.vision_enabled)
        .unwrap_or(true);
    Some((
        model_name,
        crate::vision::detect_vision(&path),
        vision_enabled,
    ))
}

async fn llama_spec(state: &AppState) -> Result<BrainModel> {
    let llama = state.llama.lock().await;
    let base = llama.base_url.clone();
    let key = llama.api_key.clone();
    let model_name = state.current_model.lock().await.clone();
    // llama-server accepts any model string; use the GGUF name for
    // legibility in logs.
    let spec_model = if model_name.trim().is_empty() {
        "auralyne-local".to_string()
    } else {
        model_name.trim().to_string()
    };
    let vision = llama.vision_detection();
    let vision_ok = local_vision_ok(&vision, llama.vision_enabled);
    // llama-server ignores auth, but the brain treats an empty key env as
    // "no key" and may refuse the provider — send a placeholder instead.
    let key = if key.trim().is_empty() {
        "auralyne-local".to_string()
    } else {
        key
    };
    let (vision_warning, vision_blocker) =
        vision_verdict(vision_ok, &local_vision_reason(&vision, llama.vision_enabled));
    Ok(BrainModel {
        provider_spec: format!("openai-compatible:{}", spec_model),
        // The offline heuristic checker: free, private, no second model
        // call per action. `structured:<spec>` exists upstream but adds
        // latency + cost without improving the safety floor.
        decider_spec: "local".to_string(),
        env: vec![
            ("FREEFALL_OPENAI_COMPATIBLE_BASE_URL".into(), format!("{}/v1", base.trim_end_matches('/'))),
            ("OPENAI_COMPATIBLE_API_KEY".into(), key),
        ],
        label: format!("Local · {}", spec_model),
        vision_ok,
        vision_warning,
        vision_blocker,
    })
}

async fn api_spec(state: &AppState, provider_id: &str, model_id: &str) -> Result<BrainModel> {
    let conn = state
        .db
        .get_api_provider(provider_id)?
        .ok_or_else(|| anyhow::anyhow!("provider {} not found", provider_id))?;
    if !conn.enabled {
        bail!("provider '{}' is disabled", conn.name);
    }
    if conn.protocol != crate::providers::ApiProtocol::OpenAiCompat
        && conn.protocol != crate::providers::ApiProtocol::Anthropic
        && conn.protocol != crate::providers::ApiProtocol::Gemini
    {
        bail!("unsupported protocol for Auralyne Flow");
    }
    let caps = state
        .db
        .get_api_model(provider_id, model_id)?
        .map(|m| m.capabilities)
        .unwrap_or_default();
    // Only an explicit "supported" counts: Unknown means the provider
    // never advertised vision, and Auralyne Flow's planner needs it.
    let vision_ok = matches!(caps.vision, crate::core::CapabilityStatus::Supported);
    let env = match conn.protocol {
        crate::providers::ApiProtocol::OpenAiCompat => vec![
            ("FREEFALL_OPENAI_COMPATIBLE_BASE_URL".to_string(), conn.base_url.clone()),
            ("OPENAI_COMPATIBLE_API_KEY".to_string(), conn.api_key.clone()),
        ],
        crate::providers::ApiProtocol::Anthropic => {
            vec![("ANTHROPIC_API_KEY".to_string(), conn.api_key.clone())]
        }
        crate::providers::ApiProtocol::Gemini => {
            vec![("GEMINI_API_KEY".to_string(), conn.api_key.clone())]
        }
    };
    let spec = match conn.protocol {
        crate::providers::ApiProtocol::OpenAiCompat => format!("openai-compatible:{}", model_id),
        crate::providers::ApiProtocol::Anthropic => format!("anthropic:{}", model_id),
        crate::providers::ApiProtocol::Gemini => format!("gemini:{}", model_id),
    };
    Ok(BrainModel {
        provider_spec: spec,
        decider_spec: "local".to_string(),
        env,
        label: format!("{} · {}", conn.name, model_id),
        vision_ok,
        vision_warning: if vision_ok {
            String::new()
        } else {
            format!("Model '{}' is not flagged as vision-capable — Auralyne Flow may fail to understand the screen.", model_id)
        },
        // API models flagged Unknown may still accept images — warn only.
        vision_blocker: None,
    })
}

/// Live `(label, vision_ok)` for the currently selected engine, used by
/// `freefall_status` so the compose screen can warn about a text-only
/// model BEFORE the user hits Start — no server, no llama mutex, works
/// while a model is still loading. Cached briefly: the overlay polls
/// status continuously and GGUF header reads are not free.
pub async fn selected_model_vision(state: &AppState) -> Option<(String, bool)> {
    static CACHE: std::sync::Mutex<
        Option<(std::time::Instant, String, Option<(String, bool)>)>,
    > = std::sync::Mutex::new(None);

    let sel = state.db.get_engine_selection().ok()?;
    // vision_enabled is part of the verdict — include it so toggling the
    // picker switch invalidates the cache immediately.
    let vision_enabled = state
        .db
        .get_user_settings()
        .map(|s| s.vision_enabled)
        .unwrap_or(true);
    let key = format!(
        "{}|vision={}",
        match sel.kind {
            crate::providers::EngineKind::Api => format!(
                "api:{}:{}",
                sel.provider_id.as_deref().unwrap_or(""),
                sel.model_id.as_deref().unwrap_or("")
            ),
            crate::providers::EngineKind::Local => {
                format!("local:{}", state.current_model.lock().await.clone())
            }
        },
        vision_enabled
    );
    {
        let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, k, v)) = cache.as_ref() {
            if *k == key && at.elapsed() < std::time::Duration::from_secs(15) {
                return v.clone();
            }
        }
    }

    let out = match sel.kind {
        crate::providers::EngineKind::Api => {
            let (pid, mid) = match (sel.provider_id, sel.model_id) {
                (Some(p), Some(m)) => (p, m),
                _ => return None,
            };
            let conn = state.db.get_api_provider(&pid).ok().flatten()?;
            let caps = state
                .db
                .get_api_model(&pid, &mid)
                .ok()
                .flatten()
                .map(|m| m.capabilities)
                .unwrap_or_default();
            Some((
                format!("{} · {}", conn.name, mid),
                matches!(caps.vision, crate::core::CapabilityStatus::Supported),
            ))
        }
        crate::providers::EngineKind::Local => {
            let (model_name, vision, vision_enabled) =
                local_vision_precheck(state).await?;
            let spec_model = if model_name.trim().is_empty() {
                "auralyne-local".to_string()
            } else {
                model_name.trim().to_string()
            };
            Some((
                format!("Local · {}", spec_model),
                local_vision_ok(&vision, vision_enabled),
            ))
        }
    };

    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((std::time::Instant::now(), key, out.clone()));
    out
}

/// Resolve the brain model from the persisted engine selection.
pub async fn resolve_model(state: &AppState) -> Result<BrainModel> {
    let sel = state.db.get_engine_selection()?;
    match sel.kind {
        crate::providers::EngineKind::Api => {
            let pid = sel
                .provider_id
                .ok_or_else(|| anyhow::anyhow!("no API provider selected"))?;
            let mid = sel
                .model_id
                .ok_or_else(|| anyhow::anyhow!("no API model selected"))?;
            api_spec(state, &pid, &mid).await
        }
        crate::providers::EngineKind::Local => {
            // Instant vision verdict BEFORE touching the llama mutex or
            // the server: during a model switch that mutex stays held
            // for the whole GGUF load, so the old order reported "model
            // must have vision" only minutes later. The file-based check
            // answers immediately — a definitive blocker bails here,
            // before any load cost is paid.
            if let Some((model_name, vision, vision_enabled)) =
                local_vision_precheck(state).await
            {
                let vision_ok = local_vision_ok(&vision, vision_enabled);
                if !vision_ok {
                    let spec_model = if model_name.trim().is_empty() {
                        "auralyne-local".to_string()
                    } else {
                        model_name.trim().to_string()
                    };
                    let (vision_warning, vision_blocker) = vision_verdict(
                        false,
                        &local_vision_reason(&vision, vision_enabled),
                    );
                    // env stays empty: start_session bails on the blocker
                    // before the brain is ever spawned.
                    return Ok(BrainModel {
                        provider_spec: format!("openai-compatible:{}", spec_model),
                        decider_spec: "local".to_string(),
                        env: vec![],
                        label: format!("Local · {}", spec_model),
                        vision_ok,
                        vision_warning,
                        vision_blocker,
                    });
                }
            }
            // Spec resolution needs no running server — do it first so a
            // vision-blocked run fails BEFORE paying the model-load cost
            // (a 28 GB GGUF takes minutes to come up).
            let spec = llama_spec(state).await?;
            if spec.vision_blocker.is_none() {
                // The brain talks to llama-server over loopback — it must
                // be up before the first planner call or every turn fails.
                let llama = state.llama.lock().await;
                llama.ensure_server_running().await?;
            }
            Ok(spec)
        }
    }
}

// ------------------------------------------------------------------
// uv provisioning (shared tools dir, same as the Blender bootstrap)
// ------------------------------------------------------------------

fn tools_dir() -> PathBuf {
    dirs::data_local_dir()
        .map(|d| d.join("Auralyne").join("tools"))
        .unwrap_or_else(|| PathBuf::from("tools"))
}

fn uv_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let name = if cfg!(windows) { "uv.exe" } else { "uv" };
    out.push(tools_dir().join("uv").join(name));
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            out.push(dir.join(name));
        }
    }
    out
}

pub fn find_uv() -> Option<PathBuf> {
    uv_candidates().into_iter().find(|p| p.is_file())
}

async fn ensure_uv() -> Result<PathBuf> {
    if let Some(p) = find_uv() {
        return Ok(p);
    }
    crate::logging::log_info_backend(
        "[FreeFall] uv not found — downloading standalone uv (no Python needed)",
    );
    let dest = tools_dir().join("uv");
    std::fs::create_dir_all(&dest)?;
    let zip_path = dest.join("uv.zip");
    let url = if cfg!(windows) {
        "https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-pc-windows-msvc.zip"
    } else if cfg!(target_arch = "aarch64") {
        "https://github.com/astral-sh/uv/releases/latest/download/uv-aarch64-unknown-linux-gnu.zip"
    } else {
        "https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-unknown-linux-gnu.zip"
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()?;
    let bytes = client
        .get(url)
        .send()
        .await
        .context("Failed to download uv release")?
        .error_for_status()
        .context("uv release download returned an error")?
        .bytes()
        .await
        .context("Failed to read uv release body")?;
    std::fs::write(&zip_path, &bytes)?;
    crate::runtime::download::extract_zip_safe(&zip_path, &dest)
        .map_err(|e| anyhow::anyhow!("Failed to extract uv: {}", e))?;
    let _ = std::fs::remove_file(&zip_path);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in ["uv", "uvx"] {
            let p = dest.join(name);
            if p.exists() {
                let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
            }
        }
    }
    find_uv().context("uv download finished but the binary is missing")
}

async fn run_uv(uv: &Path, args: &[&str], what: &str) -> Result<()> {
    // output_hidden_console gives uv a HIDDEN console: uv spawns python
    // interpreters for discovery and (for source trees) PEP 517 builds —
    // with CREATE_NO_WINDOW those grandchildren would each pop a visible
    // terminal. Blocking FFI, so it runs on the blocking pool.
    let uv = uv.to_path_buf();
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let what = what.to_string();
    let out = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(&uv);
        cmd.args(&args);
        crate::core::shell::output_hidden_console(cmd.as_std_mut())
    })
    .await
    .map_err(|e| anyhow::anyhow!("uv {} task failed: {}", what, e))?
    .with_context(|| format!("failed to run uv {}", what))?;
    if !out.success {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        bail!(
            "uv {} failed ({}): {}{}",
            what,
            out.code,
            stderr.trim(),
            if stdout.trim().is_empty() { String::new() } else { format!(" | {}", stdout.trim()) }
        );
    }
    Ok(())
}

/// Ensure the extension venv exists with the brain package installed.
/// Idempotent: a `.auralyne-ready` marker skips everything when the
/// installed payload version matches.
pub async fn ensure_provisioned(on_progress: impl Fn(&str)) -> Result<()> {
    if is_provisioned_sync() {
        return Ok(());
    }
    if !is_installed_sync() {
        bail!("Auralyne Flow is not installed — install it from the Marketplace (Extensions).");
    }
    let m = manifest().context("extension manifest unreadable")?;
    let brain = ext_dir().join("brain");
    if !brain.join("pyproject.toml").is_file() {
        bail!("extension payload is incomplete (missing brain/pyproject.toml)");
    }

    on_progress("Downloading uv…");
    let uv = ensure_uv().await?;

    on_progress("Creating Python environment…");
    let venv = ext_dir().join("venv");
    if !python_exe().is_file() {
        let _ = std::fs::remove_dir_all(&venv);
        std::fs::create_dir_all(&venv)?;
        run_uv(
            &uv,
            &["venv", "--python", "3.12", venv.to_str().unwrap_or("venv")],
            "venv",
        )
        .await?;
    }
    if !python_exe().is_file() {
        bail!("venv created but {} is missing", python_exe().display());
    }

    on_progress("Installing the Auralyne Flow brain (first run downloads ~150 MB of dependencies)…");
    let py = python_exe();
    let py_str = py.to_string_lossy().to_string();
    // Prefer the prebuilt wheel shipped in the payload (brain/dist/*.whl):
    // a wheel install never builds, so uv spawns nothing beyond its one
    // interpreter probe. Older payloads only carry the source tree —
    // installing that makes uv run a PEP 517 build (hidden console keeps
    // it silent, just slower).
    // Several payloads may have left wheels behind in brain/dist — pick the
    // highest version (filenames are freefall-X.Y.Z-*.whl), never the first
    // one read_dir happens to return.
    let wheel = std::fs::read_dir(brain.join("dist"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("whl"))
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().to_string();
            let ver = name
                .strip_prefix("freefall-")?
                .split('-')
                .next()?
                .to_string();
            Some((ver, p))
        })
        .max_by(|a, b| {
            let pa = |s: &str| {
                s.split('.')
                    .map(|x| x.parse::<u64>().unwrap_or(0))
                    .collect::<Vec<_>>()
            };
            pa(&a.0).cmp(&pa(&b.0))
        })
        .map(|(_, p)| p);
    let target_storage;
    let target: &str = match &wheel {
        Some(w) => {
            target_storage = w.to_string_lossy().to_string();
            &target_storage
        }
        None => brain.to_str().unwrap_or("brain"),
    };
    run_uv(
        &uv,
        &["pip", "install", "--python", &py_str, target],
        "pip install",
    )
    .await?;

    std::fs::create_dir_all(data_dir())?;
    std::fs::create_dir_all(runs_dir())?;
    std::fs::write(
        ext_dir().join(READY_MARKER),
        format!("{}:{}", m.version, m.brain_version),
    )?;
    on_progress("Ready.");
    Ok(())
}

// ------------------------------------------------------------------
// Sync accessors used by status()
// ------------------------------------------------------------------

static MODEL_LABEL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static VISION_OK: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

pub fn set_model_label(label: &str, vision_ok: bool) {
    *MODEL_LABEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(label.to_string());
    *VISION_OK.lock().unwrap_or_else(|e| e.into_inner()) = Some(vision_ok);
}

pub fn model_label_sync() -> String {
    MODEL_LABEL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

pub fn vision_ok_sync() -> bool {
    VISION_OK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or(false)
}

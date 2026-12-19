//! REA ("Reverse Engineer Anything", github.com/morluto/rea) runtime
//! bootstrap for its MCP connector.
//!
//! The published connector config uses `npx -y rea-agents@X mcp`, which
//! would force every user to install Node.js ≥22.23.4 themselves. Instead
//! the pack ships a `"command": "rea-runtime"` marker and this module
//! provisions everything under `<data>/Auralyne/tools` on first use:
//!
//!   1. A standalone Node.js runtime — downloaded once from nodejs.org
//!      (a user-installed Node with a compatible version is reused when
//!      present, recorded in `node/selected.txt`).
//!   2. The `rea-agents` npm tarball + `npm install --omit=dev` — the
//!      package ships its compiled `dist/` but has ~44 runtime deps
//!      (frida, etc.) that must be installed.
//!   3. Analysis backends (best-effort, non-fatal): a 64-bit JDK 25+
//!      (Temurin via Adoptium, or a compatible system JDK) and Ghidra
//!      12.x — without them REA's deep binary tools (strings, decompile,
//!      procedures) report `provider_unavailable`. When provisioned,
//!      `GHIDRA_INSTALL_DIR`/`JAVA_HOME`/`PATH` are injected into the
//!      MCP server environment at spawn.
//!
//! The connector is launched with `REA_MCP_TOOL_CATALOG_PROFILE=hot-cold`:
//! REA then advertises only 5 meta-tools (`open_binary`, `binary_session`,
//! `close_binary`, `get_evidence_bundle`, `discover_tools`) instead of all
//! ~285 — `discover_tools` loads the real tools on demand, which keeps
//! the agent's tool surface small. `runtime::refresh_session_tools`
//! re-lists tools lazily so loaded tools become callable through
//! `call_mcp_tool`.
//!
//! Provisioning is heavy (~1.1 GB first time) so it runs in a background
//! task kicked from `start_inner`: connector start fails fast with a
//! clear "installing in background" error, and when provisioning
//! finishes the connector is restarted and the tool registry re-synced
//! so the REA tools appear without an app restart.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex as AsyncMutex;

use crate::core::McpConnector;

const REA_VERSION: &str = "7.1.0";
/// Pinned Node LTS satisfying rea engines `^24.22.1`.
const NODE_VERSION: &str = "24.24.0";
/// Ghidra release provisioned for deep binary analysis (strings,
/// decompile, procedures). Platform-independent zip.
const GHIDRA_URL: &str = "https://github.com/NationalSecurityAgency/ghidra/releases/download/Ghidra_12.2_build/ghidra_12.2_PUBLIC_20261016.zip";
/// Minimum JDK major REA's Ghidra admission accepts (64-bit full JDK).
const JDK_MIN_MAJOR: u32 = 25;
/// npm install of ~44 deps (frida & co) can take several minutes.
const NPM_INSTALL_TIMEOUT: Duration = Duration::from_secs(900);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
/// Ghidra (~450 MB) and JDK (~190 MB) downloads get a longer leash.
const BACKEND_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(1800);

type LlamaHandle = Arc<tokio::sync::Mutex<crate::core::LlamaClient>>;

static LLAMA: OnceLock<LlamaHandle> = OnceLock::new();

/// Called once at startup (both AppState entry paths) so the background
/// provisioning task can re-sync the model-facing tool registry after
/// the REA server comes up.
pub fn set_llama_handle(llama: LlamaHandle) {
    let _ = LLAMA.set(llama);
}

// ------------------------------------------------------------------
// Detection
// ------------------------------------------------------------------

/// True for the REA connector — either the `"rea-runtime"` marker command
/// shipped in our pack, or any config referencing the rea-agents package
/// (e.g. a hand-written `npx -y rea-agents@… mcp` entry).
pub fn wants_rea(connector: &McpConnector) -> bool {
    let cfg = &connector.config;
    if cfg.get("command").and_then(|v| v.as_str()) == Some("rea-runtime") {
        return true;
    }
    cfg.get("args")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter().any(|x| {
                x.as_str()
                    .map(|s| s.contains("rea-agents"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

// ------------------------------------------------------------------
// Paths
// ------------------------------------------------------------------

fn tools_dir() -> PathBuf {
    // Same shared tools dir as blender_bootstrap (uv lives there too).
    dirs::data_local_dir()
        .map(|d| d.join("Auralyne").join("tools"))
        .unwrap_or_else(|| PathBuf::from("tools"))
}

fn rea_dir() -> PathBuf {
    tools_dir().join("rea-app")
}

fn package_dir() -> PathBuf {
    rea_dir().join("package")
}

fn ready_marker() -> PathBuf {
    package_dir().join(".auralyne-ready")
}

fn node_dir() -> PathBuf {
    tools_dir().join("node")
}

fn bundled_node() -> PathBuf {
    let dir = node_dir();
    if cfg!(windows) {
        dir.join("node.exe")
    } else {
        dir.join("bin").join("node")
    }
}

/// Node binary chosen by provisioning: the bundled runtime when present,
/// otherwise a user-installed Node recorded in `node/selected.txt`.
fn selected_node() -> Option<PathBuf> {
    if bundled_node().is_file() {
        return Some(bundled_node());
    }
    let p = std::fs::read_to_string(node_dir().join("selected.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)?;
    p.is_file().then_some(p)
}

/// Fast readiness check — no network, no spawning. Used by
/// `resolve_launch` so connector start stays cheap once provisioned.
fn runtime_ready() -> bool {
    ready_marker().is_file() && selected_node().is_some()
}

// ------------------------------------------------------------------
// Launch resolution (called from MCP runtime start_inner)
// ------------------------------------------------------------------

pub struct ReaLaunch {
    pub command: String,
    pub args: Vec<String>,
    /// Extra environment for the MCP server process (merged into the
    /// connector's configured env, configured keys win).
    pub env: Vec<(String, String)>,
}

/// Resolve the spawn triple for the REA MCP server. Fails fast when the
/// runtime is not provisioned yet — callers kick `kick_provisioning`
/// and surface a "first install in progress" error instead of blocking
/// the connector-start timeout on a multi-hundred-MB download.
pub async fn resolve_launch() -> Result<ReaLaunch> {
    if !runtime_ready() {
        bail!(
            "REA runtime is not provisioned yet (first install downloads ~1.1 GB: Node.js + rea-agents + JDK + Ghidra). Provisioning runs in the background — REA tools appear once it completes."
        );
    }
    let node = selected_node().context("REA node runtime missing")?;
    let pkg = package_dir();
    let entry = pkg.join("scripts").join("rea.mjs");
    if !entry.is_file() {
        bail!("REA package incomplete: {} missing", entry.display());
    }
    Ok(ReaLaunch {
        command: node.to_string_lossy().into_owned(),
        args: vec![entry.to_string_lossy().into_owned(), "mcp".to_string()],
        env: launch_env(),
    })
}

/// Environment injected into the REA MCP server: hot/cold tool catalog
/// (5 advertised meta-tools instead of ~285) plus Ghidra/JDK wiring
/// when the analysis backends have been provisioned.
fn launch_env() -> Vec<(String, String)> {
    let mut env = vec![(
        "REA_MCP_TOOL_CATALOG_PROFILE".to_string(),
        "hot-cold".to_string(),
    )];
    if let Some(jh) = analysis_java_home() {
        env.push(("JAVA_HOME".to_string(), jh.to_string_lossy().into_owned()));
        // REA probes `java` on PATH as well — prepend the JDK bin dir.
        let sep = if cfg!(windows) { ';' } else { ':' };
        let cur = std::env::var("PATH").unwrap_or_default();
        env.push((
            "PATH".to_string(),
            format!("{}{}{}", jh.join("bin").display(), sep, cur),
        ));
    }
    if let Some(gh) = ghidra_home() {
        env.push((
            "GHIDRA_INSTALL_DIR".to_string(),
            gh.to_string_lossy().into_owned(),
        ));
    }
    env
}

// ------------------------------------------------------------------
// Background provisioning
// ------------------------------------------------------------------

#[derive(Clone)]
enum ProvState {
    Idle,
    Running,
    Failed(String),
}

static STATE: OnceLock<AsyncMutex<ProvState>> = OnceLock::new();

fn state() -> &'static AsyncMutex<ProvState> {
    STATE.get_or_init(|| AsyncMutex::new(ProvState::Idle))
}

/// Kick the one-shot background provisioning task. Safe to call on every
/// connector start attempt — no-ops while a run is in flight, and after
/// success `resolve_launch` takes over so this is never needed again.
pub fn kick_provisioning(connector: &McpConnector) {
    let connector = connector.clone();
    tokio::spawn(async move {
        {
            let mut st = state().lock().await;
            match &*st {
                ProvState::Running => return,
                ProvState::Idle => *st = ProvState::Running,
                // Allow retry after a failure (e.g. transient network).
                ProvState::Failed(prev) => {
                    crate::logging::log_info_backend(&format!(
                        "[MCP/REA] retrying provisioning after previous failure: {}",
                        &prev[..prev.len().min(200)]
                    ));
                    *st = ProvState::Running;
                }
            }
        }
        crate::logging::log_info_backend(
            "[MCP/REA] Provisioning REA runtime (Node.js + rea-agents, first install ~400 MB)…",
        );
        match provision().await {
            Ok(()) => {
                crate::logging::log_info_backend(
                    "[MCP/REA] Runtime ready — starting MCP connector",
                );
                *state().lock().await = ProvState::Idle;
                restart_after_provisioning(&connector).await;
            }
            Err(e) => {
                let msg = format!("{e:#}");
                crate::logging::log_error_backend(&format!(
                    "[MCP/REA] provisioning failed: {msg}"
                ));
                *state().lock().await = ProvState::Failed(msg);
            }
        }
    });
}

async fn provision() -> Result<()> {
    let node = ensure_node().await?;
    ensure_package(&node).await?;
    Ok(())
}

/// Restart the connector and re-sync the tool registry after the
/// runtime (or its analysis backends) changed — the spawned server
/// needs the new env/command to pick them up.
async fn restart_after_provisioning(connector: &McpConnector) {
    if let Err(e) = crate::mcp::runtime::start(connector, true).await {
        crate::logging::log_error_backend(&format!(
            "[MCP/REA] connector start after provisioning failed: {e:#}"
        ));
        return;
    }
    if let Some(llama) = LLAMA.get() {
        crate::mcp::runtime::sync_registry(llama).await;
    }
}

// ------------------------------------------------------------------
// Node.js provisioning
// ------------------------------------------------------------------

fn node_version_ok(raw: &str) -> bool {
    // Accepts "v24.24.0" / "24.24.0" / "v22.23.4". Mirrors rea engines:
    // ^22.23.4 || ^24.22.1 || >=26.12.1  (23.x and 25.x are excluded).
    let v = raw.trim().trim_start_matches('v');
    let mut it = v.split('.');
    let (Some(maj), Some(min), Some(_pat)) = (
        it.next().and_then(|s| s.parse::<u32>().ok()),
        it.next().and_then(|s| s.parse::<u32>().ok()),
        it.next(),
    ) else {
        return false;
    };
    let pat: u32 = _pat
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    match maj {
        22 => (min, pat) >= (23, 4),
        24 => (min, pat) >= (22, 1),
        26 => (min, pat) >= (12, 1),
        m => m > 26,
    }
}

async fn node_version(node: &Path) -> Option<String> {
    let out = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::process::Command::new(node)
            .arg("--version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !out.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!v.is_empty()).then_some(v)
}

fn node_on_path() -> Option<PathBuf> {
    node_on_path_named(if cfg!(windows) { "node.exe" } else { "node" })
}

async fn ensure_node() -> Result<PathBuf> {
    if bundled_node().is_file() {
        return Ok(bundled_node());
    }
    // Reuse a user-installed Node when it satisfies rea's engines range —
    // record the absolute path so resolve_launch stays spawn-free.
    if let Some(p) = node_on_path() {
        if let Some(v) = node_version(&p).await {
            if node_version_ok(&v) {
                crate::logging::log_info_backend(&format!(
                    "[MCP/REA] reusing system Node.js {} at {}",
                    v,
                    p.display()
                ));
                std::fs::create_dir_all(node_dir())?;
                std::fs::write(node_dir().join("selected.txt"), p.to_string_lossy().as_bytes())?;
                return Ok(p);
            }
            crate::logging::log_info_backend(&format!(
                "[MCP/REA] system Node.js {} does not satisfy rea engines (^22.23.4 || ^24.22.1 || >=26.12.1) — provisioning bundled runtime",
                v
            ));
        }
    }
    download_node().await
}

fn node_archive_url() -> Result<String> {
    let base = format!("https://nodejs.org/dist/v{}/", NODE_VERSION);
    let name = if cfg!(windows) {
        format!("node-v{}-win-x64.zip", NODE_VERSION)
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            format!("node-v{}-darwin-arm64.tar.gz", NODE_VERSION)
        } else {
            format!("node-v{}-darwin-x64.tar.gz", NODE_VERSION)
        }
    } else if cfg!(target_arch = "aarch64") {
        format!("node-v{}-linux-arm64.tar.xz", NODE_VERSION)
    } else {
        format!("node-v{}-linux-x64.tar.xz", NODE_VERSION)
    };
    Ok(format!("{}{}", base, name))
}

async fn download_bytes(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let bytes = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Failed to download {}", url))?
        .error_for_status()
        .with_context(|| format!("Download {} returned an error", url))?
        .bytes()
        .await
        .context("Failed to read download body")?;
    Ok(bytes.to_vec())
}

async fn download_node() -> Result<PathBuf> {
    let url = node_archive_url()?;
    crate::logging::log_info_backend(&format!("[MCP/REA] downloading Node.js {}", url));
    let client = reqwest::Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .context("Cannot build HTTP client")?;
    let bytes = download_bytes(&client, &url).await?;

    let staging = tools_dir().join("node-dl");
    if staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    std::fs::create_dir_all(&staging)?;
    let archive = staging.join(if url.ends_with(".zip") { "node.zip" } else { "node.tar" });
    std::fs::write(&archive, &bytes)?;

    extract_archive(&archive, &staging)?;
    let _ = std::fs::remove_file(&archive);

    // The archive extracts to a single `node-vX-platform/` dir — move it
    // into place as tools/node.
    let dest = node_dir();
    let inner = std::fs::read_dir(&staging)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.file_name().map(|n| n.to_string_lossy().starts_with("node-v")).unwrap_or(false))
        .context("Node archive did not contain a node-v* directory")?;
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&dest);
    }
    std::fs::rename(&inner, &dest)
        .or_else(|_| {
            copy_dir_all(&inner, &dest)?;
            let _ = std::fs::remove_dir_all(&inner);
            Ok::<(), anyhow::Error>(())
        })
        .context("Cannot move Node runtime into tools dir")?;
    let _ = std::fs::remove_dir_all(&staging);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for rel in ["bin/node", "bin/npm", "bin/npx"] {
            let p = dest.join(rel);
            if p.exists() {
                let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
            }
        }
    }
    if !bundled_node().is_file() {
        bail!("Node download finished but {} is missing", bundled_node().display());
    }
    Ok(bundled_node())
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir_all(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------
// rea-agents package provisioning
// ------------------------------------------------------------------

async fn ensure_package(node: &Path) -> Result<()> {
    if runtime_ready() {
        return Ok(());
    }
    let pkg = package_dir();
    if pkg.join("scripts").join("rea.mjs").is_file() && pkg.join("node_modules").is_dir() {
        // Extracted + installed previously but the marker write was
        // interrupted — re-verify cheaply instead of reinstalling.
        std::fs::write(ready_marker(), b"ok")?;
        return Ok(());
    }

    let url = format!(
        "https://registry.npmjs.org/rea-agents/-/rea-agents-{}.tgz",
        REA_VERSION
    );
    crate::logging::log_info_backend(&format!("[MCP/REA] downloading rea-agents {}", url));
    let client = reqwest::Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .context("Cannot build HTTP client")?;
    let bytes = download_bytes(&client, &url).await?;

    let staging = rea_dir().join("dl");
    if staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    std::fs::create_dir_all(&staging)?;
    let tgz = staging.join("rea-agents.tgz");
    std::fs::write(&tgz, &bytes)?;
    extract_archive(&tgz, &staging)?;
    let _ = std::fs::remove_file(&tgz);

    // npm tarballs extract to `package/` — move contents into place.
    let inner = staging.join("package");
    if !inner.is_dir() {
        bail!("rea-agents tarball did not contain a package/ directory");
    }
    if pkg.exists() {
        let _ = std::fs::remove_dir_all(&pkg);
    }
    std::fs::rename(&inner, &pkg)
        .or_else(|_| {
            copy_dir_all(&inner, &pkg)?;
            Ok::<(), anyhow::Error>(())
        })
        .context("Cannot move rea-agents package into place")?;
    let _ = std::fs::remove_dir_all(&staging);

    npm_install(node, &pkg).await?;
    std::fs::write(ready_marker(), b"ok")?;
    Ok(())
}

/// Locate npm-cli.js next to the chosen node binary. Layouts differ:
/// node dist → `node_modules/npm`, unix installs → `lib/node_modules/npm`.
fn npm_cli_candidates(node: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = node.parent() {
        // Bundled node dist layout (all platforms).
        out.push(dir.join("node_modules").join("npm").join("bin").join("npm-cli.js"));
        // Unix distro / nvm layout: <root>/bin/node → <root>/lib/node_modules/npm.
        out.push(
            dir.join("..")
                .join("lib")
                .join("node_modules")
                .join("npm")
                .join("bin")
                .join("npm-cli.js"),
        );
    }
    out
}

async fn npm_install(node: &Path, pkg: &Path) -> Result<()> {
    let npm_cli = npm_cli_candidates(node)
        .into_iter()
        .find(|p| p.is_file())
        .context("Cannot locate npm-cli.js next to the Node.js runtime")?;
    crate::logging::log_info_backend(&format!(
        "[MCP/REA] installing rea-agents dependencies (npm install --omit=dev)…"
    ));
    let mut cmd = tokio::process::Command::new(node);
    cmd.arg(&npm_cli)
        .arg("install")
        .arg("--omit=dev")
        .arg("--no-audit")
        .arg("--no-fund")
        .arg("--loglevel=warn")
        .current_dir(pkg)
        .env("npm_config_update_notifier", "false")
        .env("npm_config_fund", "false")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    crate::core::shell::no_console(cmd.as_std_mut());

    let out = tokio::time::timeout(NPM_INSTALL_TIMEOUT, cmd.output())
        .await
        .context("rea-agents npm install timed out")?
        .context("Failed to run npm install")?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    crate::logging::log_info_backend(&format!(
        "[MCP/REA] npm install exit={:?}\n{}{}",
        out.status.code(),
        &stdout[stdout.len().saturating_sub(3000)..],
        &stderr[stderr.len().saturating_sub(3000)..],
    ));
    if !out.status.success() {
        let tail: String = stderr
            .trim()
            .chars()
            .rev()
            .take(500)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        bail!("rea-agents dependency install failed (exit {:?}): {}", out.status.code(), tail);
    }
    Ok(())
}

// ------------------------------------------------------------------
// Archive extraction (zip / tar.gz / tar.xz) with top-dir handling
// ------------------------------------------------------------------

fn safe_join(dest: &Path, name: &str) -> Result<PathBuf> {
    let path = Path::new(name);
    let safe = !path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir))
        && !name.contains("..")
        && !name.contains(':')
        && !name.starts_with('/')
        && !name.starts_with('\\');
    if !safe {
        bail!("unsafe archive entry rejected: {}", name);
    }
    Ok(dest.join(path))
}

/// Extract an archive into `dest`, keeping entries as-is. Callers that
/// need the inner `node-v*/` or `package/` dir move it afterwards.
fn extract_archive(archive: &Path, dest: &Path) -> Result<()> {
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name.ends_with(".zip") {
        extract_zip(archive, dest)
    } else {
        extract_tar(archive, dest)
    }
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file).context("invalid zip archive")?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let ename = entry.name().map_err(|e| anyhow::anyhow!("{}", e))?.into_owned();
        let out = safe_join(dest, &ename)?;
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut f = std::fs::File::create(&out)?;
            std::io::copy(&mut entry, &mut f)?;
        }
    }
    Ok(())
}

fn extract_tar(archive: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(archive)?;
    let lname = archive
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let gz = lname.ends_with(".gz") || lname.ends_with(".tgz");
    let xz = lname.ends_with(".xz");
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = xz; // silence unused on platforms that never see .tar.xz
    let reader: Box<dyn std::io::Read> = if gz {
        Box::new(flate2::read::GzDecoder::new(file))
    } else if xz {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Box::new(xz2::read::XzDecoder::new(file))
        }
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        {
            bail!(".tar.xz archives are only supported on Linux/*BSD")
        }
    } else {
        Box::new(file)
    };
    let mut ar = tar::Archive::new(reader);
    for entry in ar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let s = path.to_string_lossy().to_string();
        let out = safe_join(dest, &s)?;
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        // unpack() handles regular files, symlinks and exec modes.
        entry.unpack(&out)?;
    }
    Ok(())
}

// ------------------------------------------------------------------
// Analysis backends: JDK 25+ and Ghidra 12.x (best-effort)
// ------------------------------------------------------------------
//
// Deep binary tools (list_strings, search_strings, list_procedures,
// decompile_*, xrefs) report `provider_unavailable` without one of
// Hopper/Ghidra/IDA/Kuna. We provision Ghidra + a full JDK automatically;
// IDA stays manual (commercial license) — REA_IDA_MCP_CONFIG simply
// passes through the inherited environment.

fn jdk_dir() -> PathBuf {
    tools_dir().join("jdk")
}

fn jdk_selected_file() -> PathBuf {
    tools_dir().join("jdk-selected.txt")
}

fn ghidra_root() -> PathBuf {
    tools_dir().join("ghidra")
}

fn java_bin_name() -> &'static str {
    if cfg!(windows) { "java.exe" } else { "java" }
}

/// Provisioned JDK home (tools/jdk) or a compatible system JDK
/// recorded in jdk-selected.txt during provisioning.
fn analysis_java_home() -> Option<PathBuf> {
    let bundled = jdk_dir();
    if bundled.join("bin").join(java_bin_name()).is_file() {
        return Some(bundled);
    }
    let recorded = std::fs::read_to_string(jdk_selected_file())
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)?;
    let java = recorded.join("bin").join(java_bin_name());
    java.is_file().then_some(recorded)
}

/// The extracted `ghidra_*_PUBLIC` directory inside tools/ghidra.
fn ghidra_home() -> Option<PathBuf> {
    let entries = std::fs::read_dir(ghidra_root()).ok()?;
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| {
            p.is_dir()
                && p.file_name()
                    .map(|n| n.to_string_lossy().starts_with("ghidra_"))
                    .unwrap_or(false)
                && p.join("support").is_dir()
        })
}

/// True once JDK + Ghidra are both usable — checked cheaply on every
/// connector start so a failed/partial backend run retries naturally.
pub fn backends_ready() -> bool {
    analysis_java_home().is_some() && ghidra_home().is_some()
}

#[derive(Clone)]
enum BackendState {
    Idle,
    Running,
    Done,
    Failed(String),
}

static BACKENDS: OnceLock<AsyncMutex<BackendState>> = OnceLock::new();

fn backends_state() -> &'static AsyncMutex<BackendState> {
    BACKENDS.get_or_init(|| AsyncMutex::new(BackendState::Idle))
}

/// Kick the background JDK+Ghidra provisioning task. No-ops while a run
/// is in flight or once both backends are usable; retries after failure.
/// On success the connector is restarted so the new env vars apply.
pub fn kick_backends(connector: &McpConnector) {
    if backends_ready() {
        return;
    }
    let connector = connector.clone();
    tokio::spawn(async move {
        {
            let mut st = backends_state().lock().await;
            match &*st {
                // Done is not terminal: backends_ready() above already
                // returned false, so a Done state here means the files
                // disappeared — reprovision.
                BackendState::Running => return,
                BackendState::Idle | BackendState::Done => *st = BackendState::Running,
                BackendState::Failed(prev) => {
                    crate::logging::log_info_backend(&format!(
                        "[MCP/REA] retrying backend provisioning after previous failure: {}",
                        &prev[..prev.len().min(200)]
                    ));
                    *st = BackendState::Running;
                }
            }
        }
        crate::logging::log_info_backend(
            "[MCP/REA] Provisioning analysis backends (JDK + Ghidra, first install ~640 MB)…",
        );
        match provision_backends().await {
            Ok(()) => {
                crate::logging::log_info_backend(
                    "[MCP/REA] Analysis backends ready (JDK + Ghidra) — restarting connector",
                );
                *backends_state().lock().await = BackendState::Done;
                restart_after_provisioning(&connector).await;
            }
            Err(e) => {
                let msg = format!("{e:#}");
                crate::logging::log_error_backend(&format!(
                    "[MCP/REA] backend provisioning failed: {msg}"
                ));
                *backends_state().lock().await = BackendState::Failed(msg);
            }
        }
    });
}

async fn provision_backends() -> Result<()> {
    ensure_jdk().await?;
    ensure_ghidra().await?;
    Ok(())
}

// -- JDK -----------------------------------------------------------------

fn jdk_download_url() -> String {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };
    format!(
        "https://api.adoptium.net/v3/binary/latest/{}/ga/{}/{}/jdk/hotspot/normal/eclipse",
        JDK_MIN_MAJOR, os, arch
    )
}

/// `java -XshowSettings:properties -version` prints java.home and
/// java.version on stderr — one spawn gives us both.
async fn system_jdk_home() -> Option<(PathBuf, u32)> {
    let found = node_on_path_named(java_bin_name())?;
    let out = tokio::time::timeout(
        Duration::from_secs(15),
        tokio::process::Command::new(&found)
            .args(["-XshowSettings:properties", "-version"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let mut home = None;
    let mut major = 0u32;
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("java.home =") {
            home = Some(PathBuf::from(v.trim()));
        } else if let Some(v) = line.strip_prefix("java.version =") {
            major = v
                .trim()
                .split('.')
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        }
    }
    match (home, major) {
        (Some(h), m) if m >= JDK_MIN_MAJOR => Some((h, m)),
        _ => None,
    }
}

fn node_on_path_named(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

async fn ensure_jdk() -> Result<()> {
    if analysis_java_home().is_some() {
        return Ok(());
    }
    // Reuse a system JDK ≥ 25 when present — record java.home so
    // resolve_launch stays spawn-free.
    if let Some((home, major)) = system_jdk_home().await {
        crate::logging::log_info_backend(&format!(
            "[MCP/REA] reusing system JDK {} at {}",
            major,
            home.display()
        ));
        std::fs::write(jdk_selected_file(), home.to_string_lossy().as_bytes())?;
        return Ok(());
    }
    download_jdk().await
}

async fn download_jdk() -> Result<()> {
    let url = jdk_download_url();
    crate::logging::log_info_backend(&format!("[MCP/REA] downloading JDK 25+ ({})", url));
    let staging = tools_dir().join("jdk-dl");
    if staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    std::fs::create_dir_all(&staging)?;
    // Adoptium serves .zip on Windows, .tar.gz elsewhere.
    let ext = if cfg!(windows) { "zip" } else { "tar.gz" };
    let archive = staging.join(format!("jdk.{}", ext));
    download_to_file(&url, &archive).await?;

    let inner_root = staging.join("x");
    std::fs::create_dir_all(&inner_root)?;
    extract_archive(&archive, &inner_root)?;
    let _ = std::fs::remove_file(&archive);

    // The archive extracts to a single `jdk-<ver>/` dir — move it into
    // place as tools/jdk so JAVA_HOME is stable.
    let inner = std::fs::read_dir(&inner_root)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.join("bin").join(java_bin_name()).is_file())
        .context("JDK archive did not contain a jdk-*/ directory with bin/java")?;
    let dest = jdk_dir();
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&dest);
    }
    std::fs::rename(&inner, &dest)
        .or_else(|_| {
            copy_dir_all(&inner, &dest)?;
            Ok::<(), anyhow::Error>(())
        })
        .context("Cannot move JDK into tools dir")?;
    let _ = std::fs::remove_dir_all(&staging);
    if !jdk_dir().join("bin").join(java_bin_name()).is_file() {
        bail!("JDK download finished but java binary is missing");
    }
    Ok(())
}

// -- Ghidra ---------------------------------------------------------------

async fn ensure_ghidra() -> Result<()> {
    if ghidra_home().is_some() {
        return Ok(());
    }
    crate::logging::log_info_backend(&format!("[MCP/REA] downloading Ghidra ({})", GHIDRA_URL));
    let staging = tools_dir().join("ghidra-dl");
    if staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    std::fs::create_dir_all(&staging)?;
    let archive = staging.join("ghidra.zip");
    download_to_file(GHIDRA_URL, &archive).await?;

    // The zip contains a single `ghidra_<ver>_PUBLIC/` dir — extract
    // straight into tools/ghidra so ghidra_home() finds it.
    let root = ghidra_root();
    std::fs::create_dir_all(&root)?;
    extract_archive(&archive, &root)?;
    let _ = std::fs::remove_file(&archive);
    let _ = std::fs::remove_dir_all(&staging);

    if ghidra_home().is_none() {
        bail!("Ghidra download finished but no ghidra_*_PUBLIC directory with support/ was found");
    }
    Ok(())
}

/// Stream a download straight to disk — Ghidra is ~450 MB, far too big
/// for the in-memory `download_bytes` path used for Node/rea-agents.
async fn download_to_file(url: &str, dest: &Path) -> Result<()> {
    let client = reqwest::Client::builder()
        .timeout(BACKEND_DOWNLOAD_TIMEOUT)
        .build()
        .context("Cannot build HTTP client")?;
    let resp = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Failed to download {}", url))?
        .error_for_status()
        .with_context(|| format!("Download {} returned an error", url))?;
    let mut file = tokio::fs::File::create(dest)
        .await
        .with_context(|| format!("Cannot create {}", dest.display()))?;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("Download stream error")?;
        file.write_all(&chunk)
            .await
            .context("Failed writing download")?;
    }
    file.flush().await.ok();
    Ok(())
}

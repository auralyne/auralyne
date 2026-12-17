//! Blender bootstrap for MCP connectors that drive Blender (the
//! `mcp-for-blender` package from ahujasid/mcp-for-blender).
//!
//! The MCP server (`uvx mcp-for-blender`) is only a JSON-RPC bridge — the
//! real work happens inside Blender through an addon that listens on
//! 127.0.0.1:9876. For the connector to be useful out of the box this
//! module makes sure, in order:
//!
//!   1. `uv`/`uvx` exists — uv is a standalone binary (no Python needed);
//!      when missing it is downloaded once into the shared tools dir.
//!   2. `blender.exe` exists — standard install locations are probed.
//!   3. The Blender addon is installed AND enabled — delegated to
//!      `uvx mcp-for-blender install-addon`, which uses Blender's own
//!      bundled Python (users never need Python installed).
//!   4. Blender is running — launched detached when the addon port is
//!      closed; the addon starts its server automatically on load.
//!
//! Everything is best-effort but loud: a missing Blender produces a
//! clear connector error instead of a cryptic socket failure at call
//! time.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};

use crate::core::McpConnector;

const ADDON_PORT: u16 = 9876;
const ADDON_PACKAGE: &str = "mcp-for-blender";
/// Must match `EXPECTED_ADDON_PROTOCOL_VERSION` in the `mcp-for-blender`
/// package (addon_manager.py). Older addons speak a different command
/// set — the MCP server starts but every tool call fails.
const EXPECTED_ADDON_PROTOCOL: i64 = 22;

/// Generous: first `uvx` run downloads the package + a managed Python.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);
/// Blender cold start + addon init on a slow machine.
const PORT_TIMEOUT: Duration = Duration::from_secs(120);

/// True when this connector is the Blender bridge — either flagged in
/// config (`"autostart_blender": true`) or recognizable by its package.
pub fn wants_blender(connector: &McpConnector) -> bool {
    let cfg = &connector.config;
    if cfg.get("autostart_blender").and_then(|v| v.as_bool()) == Some(true) {
        return true;
    }
    let args = cfg.get("args").and_then(|v| v.as_array());
    args.map(|a| {
        a.iter().any(|x| {
            x.as_str()
                .map(|s| s.contains(ADDON_PACKAGE))
                .unwrap_or(false)
        })
    })
    .unwrap_or(false)
}

/// Resolve the `uvx` binary used to spawn the MCP server WITHOUT touching
/// Blender. Called at connector start so the stdio server can launch;
/// Blender itself is only provisioned lazily on the first tool call
/// (`ensure_blender_ready`) — the app must not spawn Blender at boot.
pub async fn resolve_server_binary() -> Result<PathBuf> {
    resolve_uvx().await
}

/// Ensure Blender + addon are up and answering on the addon port.
/// Idempotent and cheap when the addon is already reachable (one TCP
/// probe); launches Blender and waits for the port otherwise. Called
/// lazily from the MCP tool-call path, never at app startup.
pub async fn ensure_blender_ready(connector: &McpConnector) -> Result<()> {
    let uvx = resolve_uvx().await?;
    ensure_blender_inner(connector, &uvx).await.map(|_| ())
}

async fn ensure_blender_inner(connector: &McpConnector, uvx: &Path) -> Result<PathBuf> {
    let uvx = uvx.to_path_buf();

    match probe_addon().await {
        // Fast path: addon server answers with a compatible protocol.
        AddonProbe::Ready => return Ok(uvx),
        // Port is up but the addon is too old — refresh it, then Blender
        // must be restarted to load the new code (we never kill it:
        // unsaved work would be lost).
        AddonProbe::Stale => {
            crate::logging::log_info_backend(
                "[MCP/Blender] Running Blender has an outdated MCP addon — updating files",
            );
            run_install_addon(&uvx).await?;
            bail!(
                "Blender's MCP addon was updated but Blender is still running the old \
                 version. Restart Blender (the addon auto-starts its server), then \
                 reconnect '{}'",
                connector.id
            );
        }
        AddonProbe::Unreachable => {}
    }

    let blender = find_blender().ok_or_else(|| {
        anyhow::anyhow!(
            "Blender not found. Install it from https://www.blender.org/download/ \
             (or set 'blender_path' in the connector config), then reconnect '{}'",
            connector.id
        )
    })?;

    // Addon files absent → install+enable via Blender's own Python.
    // (Presence doesn't prove the version is current; the post-launch
    // probe below catches a stale addon and asks for a restart.)
    if !addon_installed() {
        crate::logging::log_info_backend(&format!(
            "[MCP/Blender] Installing addon via `{} {}`",
            uvx.display(),
            ADDON_PACKAGE
        ));
        run_install_addon(&uvx).await?;
    }

    if !blender_running() {
        crate::logging::log_info_backend(&format!(
            "[MCP/Blender] Launching Blender: {}",
            blender.display()
        ));
        launch_blender(&blender)?;
    } else {
        crate::logging::log_info_backend(
            "[MCP/Blender] Blender is running but the addon server is not — \
             if it stays down, enable 'Interface: MCP for Blender' in \
             Blender Preferences → Add-ons",
        );
    }

    // Wait for the addon socket, then verify the protocol handshake.
    let deadline = std::time::Instant::now() + PORT_TIMEOUT;
    while std::time::Instant::now() < deadline {
        match probe_addon().await {
            AddonProbe::Ready => {
                crate::logging::log_info_backend("[MCP/Blender] Addon server is up");
                return Ok(uvx);
            }
            AddonProbe::Stale => {
                // Blender launched with the old addon still in memory —
                // refresh the files so the next restart picks them up.
                let _ = run_install_addon(&uvx).await;
                bail!(
                    "Blender's MCP addon was updated but the running Blender still has \
                     the old version. Restart Blender (the addon auto-starts its \
                     server), then reconnect '{}'",
                    connector.id
                );
            }
            AddonProbe::Unreachable => {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
    bail!(
        "Blender did not open the MCP addon port {} within {}s. \
         In Blender: Preferences → Add-ons → enable 'Interface: MCP for Blender', \
         or click Connect in the 3D Viewport sidebar (N → MCP for Blender).",
        ADDON_PORT,
        PORT_TIMEOUT.as_secs()
    )
}

// ------------------------------------------------------------------
// Probes
// ------------------------------------------------------------------

enum AddonProbe {
    /// Port answers and speaks a compatible protocol.
    Ready,
    /// Port answers but the addon is too old (or not the MCP addon at
    /// all) — `get_addon_info` is unknown or reports an old protocol.
    Stale,
    /// Nothing listening on the addon port.
    Unreachable,
}

/// One-shot JSON-RPC probe against the addon's TCP socket: send
/// `{"type":"get_addon_info"}` and read the single JSON response (the
/// addon protocol is one request → one response, no framing).
async fn probe_addon() -> AddonProbe {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut stream = match tokio::net::TcpStream::connect(("127.0.0.1", ADDON_PORT)).await {
        Ok(s) => s,
        Err(_) => return AddonProbe::Unreachable,
    };
    let _ = stream.set_nodelay(true);

    if stream
        .write_all(br#"{"type":"get_addon_info","params":{}}"#)
        .await
        .is_err()
    {
        return AddonProbe::Unreachable;
    }

    // The addon answers with one JSON object; bound the whole exchange.
    let read = async {
        let mut buf = Vec::with_capacity(8192);
        let mut chunk = [0u8; 8192];
        for _ in 0..16 {
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if serde_json::from_slice::<serde_json::Value>(&buf).is_ok() {
                        break;
                    }
                }
            }
        }
        buf
    };
    let Ok(buf) = tokio::time::timeout(Duration::from_secs(5), read).await else {
        return AddonProbe::Unreachable;
    };
    let Ok(resp) = serde_json::from_slice::<serde_json::Value>(&buf) else {
        return AddonProbe::Unreachable;
    };
    if resp.get("status").and_then(|v| v.as_str()) != Some("success") {
        return AddonProbe::Stale;
    }
    let result = resp.get("result").cloned().unwrap_or(serde_json::Value::Null);
    let protocol = result
        .get("protocol_version")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if protocol >= EXPECTED_ADDON_PROTOCOL {
        AddonProbe::Ready
    } else {
        AddonProbe::Stale
    }
}

fn blender_running() -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq blender.exe", "/NH", "/FO", "CSV"])
            .output()
            .map(|o| {
                let s = String::from_utf8_lossy(&o.stdout).to_lowercase();
                s.contains("blender.exe")
            })
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("pgrep")
            .args(["-x", "blender"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

fn launch_blender(exe: &Path) -> Result<()> {
    let mut cmd = std::process::Command::new(exe);
    crate::core::shell::no_console(&mut cmd);
    // Detached: Blender must outlive any MCP session restart.
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.spawn()
        .with_context(|| format!("Cannot launch Blender at {}", exe.display()))?;
    Ok(())
}

// ------------------------------------------------------------------
// uv / uvx provisioning (no Python required — uv is self-contained)
// ------------------------------------------------------------------

fn tools_dir() -> PathBuf {
    dirs::data_local_dir()
        .map(|d| d.join("Auralyne").join("tools"))
        .unwrap_or_else(|| PathBuf::from("tools"))
}

fn bundled_uvx() -> PathBuf {
    tools_dir().join("uv").join(if cfg!(windows) { "uvx.exe" } else { "uvx" })
}

fn uvx_on_path() -> Option<PathBuf> {
    let name = if cfg!(windows) { "uvx.exe" } else { "uvx" };
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    // Windows also ships uvx as a .cmd shim next to uv.exe on PATH.
    #[cfg(windows)]
    {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join("uvx.cmd");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

async fn resolve_uvx() -> Result<PathBuf> {
    if let Some(p) = uvx_on_path() {
        return Ok(p);
    }
    let bundled = bundled_uvx();
    if bundled.is_file() {
        return Ok(bundled);
    }

    crate::logging::log_info_backend(
        "[MCP/Blender] uvx not found — downloading standalone uv (no Python needed)",
    );
    download_uv().await?;
    if bundled.is_file() {
        Ok(bundled)
    } else {
        bail!("uv download finished but {} is missing", bundled.display())
    }
}

async fn download_uv() -> Result<()> {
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
        .build()
        .context("Cannot build HTTP client")?;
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
    Ok(())
}

// ------------------------------------------------------------------
// Blender detection + addon install
// ------------------------------------------------------------------

fn candidate_blender_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let root = PathBuf::from(base).join("Blender Foundation");
                if let Ok(rd) = std::fs::read_dir(&root) {
                    for e in rd.flatten() {
                        let p = e.path().join("blender.exe");
                        if p.is_file() {
                            out.push(p);
                        }
                    }
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        out.push(PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for p in ["/usr/bin/blender", "/usr/local/bin/blender", "/opt/blender/blender"] {
            out.push(PathBuf::from(p));
        }
    }
    out.sort();
    out.reverse(); // newest version dir first on Windows (5.3 > 4.5 …)
    out
}

fn find_blender() -> Option<PathBuf> {
    candidate_blender_paths().into_iter().find(|p| p.is_file())
}

/// Blender's per-version user addon dir: newest version wins, matching
/// what `install-addon` targets.
fn addon_dirs() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(appdata).join("Blender Foundation").join("Blender"));
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(
            PathBuf::from(home)
                .join("Library/Application Support/Blender"),
        );
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".config/blender"));
    }

    let mut dirs = Vec::new();
    for root in roots {
        if let Ok(rd) = std::fs::read_dir(&root) {
            for e in rd.flatten() {
                dirs.push(e.path().join("scripts").join("addons"));
            }
        }
    }
    dirs.sort();
    dirs.reverse();
    dirs
}

fn addon_installed() -> bool {
    addon_dirs().iter().any(|dir| {
        let single = dir.join("blender_mcp.py");
        let pkg = dir.join("blender_mcp");
        let legacy = dir.join("mcp_for_blender.py");
        single.is_file() || pkg.is_dir() || legacy.is_file()
    })
}

async fn run_install_addon(uvx: &Path) -> Result<()> {
    let mut cmd = tokio::process::Command::new(uvx);
    cmd.arg(ADDON_PACKAGE)
        .arg("install-addon")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    crate::core::shell::no_console(cmd.as_std_mut());

    let out = tokio::time::timeout(INSTALL_TIMEOUT, cmd.output())
        .await
        .context("install-addon timed out")?
        .context("Failed to run install-addon")?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    crate::logging::log_info_backend(&format!(
        "[MCP/Blender] install-addon exit={:?}\n{}{}",
        out.status.code(),
        &stdout[stdout.len().saturating_sub(2000)..],
        &stderr[stderr.len().saturating_sub(2000)..],
    ));
    if !out.status.success() {
        bail!(
            "`uvx {} install-addon` failed (exit {:?}): {}",
            ADDON_PACKAGE,
            out.status.code(),
            stderr.trim().chars().rev().take(400).collect::<String>().chars().rev().collect::<String>()
        );
    }
    Ok(())
}

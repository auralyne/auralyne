//! Plugin catalog: `data/plugins/catalog.json` lists installable plugins
//! that are not yet on disk — hosted anywhere (https zip/json) or local.
//!
//! Format:
//! {
//!   "remote": "https://example.com/plugins-catalog.json",   // optional
//!   "remotes": ["https://community.example/catalog.json"], // optional
//!   "plugins": [
//!     {"id":"my-tool","name":"My Tool","kind":"tool",
//!      "version":"1.0.0","description":"...",
//!      "depends_on":["other-plugin"],
//!      "source":{"type":"url","value":"https://.../my-tool.zip",
//!                "sha256":"<hex digest of the downloaded file>"}},
//!     {"id":"my-pack","name":"My Pack","kind":"pack",
//!      "source":{"type":"path","value":"D:/packs/my-pack"}},
//!     {"id":"gh","name":"GitHub","kind":"mcp",
//!      "connector":{"id":"github","name":"GitHub","description":"...",
//!                   "config":{"command":"npx","args":["-y","@modelcontextprotocol/server-github"]}}}
//!   ]
//! }
//!
//! `kind` is one of "tool" | "pack" | "skill" | "mcp". `remote` and every
//! entry of `remotes` are fetched and merged — local entries win on id
//! conflicts, then remotes in declaration order (first seen wins).
//! `source.sha256` (when present) is verified against the downloaded
//! bytes — a mismatch aborts the install. `depends_on` lists catalog or
//! installed plugin ids that are installed first (recursive, cycle-safe).

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::*;
use crate::core::{AppState, Database, LlamaClient, McpConnector, McpManager};
use crate::skills::SkillManager;

const MAX_DOWNLOAD_BYTES: u64 = 100 * 1024 * 1024; // 100 MiB
const DOWNLOAD_TIMEOUT_SECS: u64 = 120;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSource {
    /// "url" | "path"
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
    /// Expected SHA-256 (hex) of the downloaded file — verified on url
    /// sources and on `path` sources that point to a single file.
    #[serde(default)]
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogPlugin {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: String, // tool | pack | skill | mcp
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub source: Option<CatalogSource>,
    /// Catalog or already-installed plugin ids installed first.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Inline connector definition for kind == "mcp".
    #[serde(default)]
    pub connector: Option<McpConnector>,
    /// Card artwork: absolute https URL or media path resolved by the
    /// content channel that served this entry.
    #[serde(default)]
    pub logo: Option<String>,
    /// Official project page.
    #[serde(default)]
    pub website: Option<String>,
    /// Rough context-token estimate shown on the card before install.
    #[serde(default)]
    pub est_tokens: u64,
    /// Capabilities the extension asks for (extensions only) — shown on
    /// the card so the user knows what they install.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// OS allowlist ("windows" | "linux" | "macos"); empty = all platforms.
    #[serde(default)]
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CatalogFile {
    #[serde(default)]
    remote: Option<String>,
    #[serde(default)]
    remotes: Vec<String>,
    #[serde(default)]
    plugins: Vec<CatalogPlugin>,
}

/// Everything catalog operations need — same decoupling as `PackHost`
/// so both Tauri commands and the HTTP API can drive the marketplace.
pub struct CatalogHost<'a> {
    pub db: &'a Database,
    pub mcp: &'a McpManager,
    pub llama: &'a std::sync::Arc<tokio::sync::Mutex<LlamaClient>>,
}

impl<'a> CatalogHost<'a> {
    pub fn from_state(state: &'a AppState) -> Self {
        Self {
            db: state.db.as_ref(),
            mcp: state.mcp_manager.as_ref(),
            llama: &state.llama,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub version: String,
    pub description: String,
    pub author: String,
    /// true when the plugin is already present on this machine.
    pub installed: bool,
    /// Version found on disk ("" when unknown / not installed).
    pub installed_version: String,
    /// true when installed and the catalog version is newer.
    pub update_available: bool,
    /// Plugin ids installed automatically before this one.
    pub depends_on: Vec<String>,
    /// "local" for catalog.json entries, the remote URL otherwise.
    pub origin: String,
    /// Human-readable source (url or path) for display.
    pub source_label: String,
    /// Card artwork (https URL) when the catalog provides one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// Official project page when provided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    /// Rough context-token estimate for the card.
    #[serde(skip_serializing_if = "is_zero")]
    pub est_tokens: u64,
    /// Capabilities declared by extension payloads (kind = extension).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    /// false when the entry's `platforms` allowlist excludes this OS —
    /// the card renders disabled with a platform notice.
    #[serde(default = "default_true")]
    pub supported: bool,
}

fn default_true() -> bool {
    true
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

/// Does this machine's OS appear in the entry's `platforms` allowlist?
/// Empty allowlist = every platform. Unknown OS names never match.
fn platform_supported(platforms: &[String]) -> bool {
    if platforms.is_empty() {
        return true;
    }
    let current = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    platforms.iter().any(|p| p.eq_ignore_ascii_case(current))
}

/// Read the `version` field of a JSON manifest file ("" on any failure).
fn read_json_version(path: PathBuf) -> String {
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(str::to_string))
        .unwrap_or_default()
}

fn mgr() -> &'static PluginManager {
    PluginManager::global()
}

fn parse_catalog_json(raw: &str) -> Result<Vec<CatalogPlugin>> {
    let file: CatalogFile =
        serde_json::from_str(raw).context("catalog.json is not valid JSON")?;
    Ok(file.plugins)
}

/// MCP-kind entries from the LOCAL catalog.json only — synchronous and
/// network-free, used by the model-facing `search_mcp` tool where a
/// remote fetch would add seconds of latency. Returns
/// (id, name, description); `id` is the connector id when the entry
/// carries one, else the plugin id.
pub fn local_mcp_entries() -> Vec<(String, String, String)> {
    let path = mgr().catalog_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(file) = serde_json::from_str::<CatalogFile>(&raw) else {
        return Vec::new();
    };
    file.plugins
        .into_iter()
        .filter(|p| p.kind.eq_ignore_ascii_case("mcp"))
        .map(|p| {
            let id = p
                .connector
                .as_ref()
                .map(|c| c.id.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| p.id.clone());
            let name = p
                .connector
                .as_ref()
                .map(|c| c.name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| p.name.clone());
            (id, name, p.description)
        })
        .collect()
}

async fn fetch_remote_catalog(url: &str) -> Result<Vec<CatalogPlugin>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;
    let resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        bail!("Catalog fetch failed: HTTP {}", resp.status());
    }
    let text = resp.text().await?;
    parse_catalog_json(&text)
}

/// All plugins from catalog.json + every declared remote, deduplicated
/// by id. Local entries win, then remotes in declaration order. Each
/// plugin is paired with its origin label ("local" or the remote URL).
async fn load_all_plugins() -> Result<Vec<(CatalogPlugin, String)>> {
    let path = mgr().catalog_path();
    let mut out: Vec<(CatalogPlugin, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut urls: Vec<String> = Vec::new();

    if path.is_file() {
        let raw = fs::read_to_string(&path)?;
        let file: CatalogFile =
            serde_json::from_str(&raw).context("catalog.json is not valid JSON")?;
        if let Some(u) = file.remote.clone() {
            urls.push(u);
        }
        urls.extend(file.remotes.iter().cloned());
        for p in file.plugins {
            if seen.insert(p.id.clone()) {
                out.push((p, "local".to_string()));
            }
        }
    }
    for url in urls {
        match fetch_remote_catalog(&url).await {
            Ok(remote) => {
                for p in remote {
                    if seen.insert(p.id.clone()) {
                        out.push((p, url.clone()));
                    }
                }
            }
            Err(e) => {
                println!("[PLUGINS] remote catalog fetch failed ({}): {}", url, e);
            }
        }
    }
    // Official content channel: the `mcps`/`mcps-*` GitHub release on
    // the main repo carries `mcps-catalog.json` (same CatalogFile
    // format). It is
    // fetched through a short-lived cache so browsing the extensions
    // view does not hit the GitHub API on every call. Entries merge
    // last — local catalog.json and declared remotes win on id
    // conflicts, the official channel only fills gaps.
    for p in official_catalog_plugins().await {
        if seen.insert(p.id.clone()) {
            out.push((p, "official".to_string()));
        }
    }
    Ok(out)
}

/// Repo + tag prefix + asset name for the official MCP catalog release.
fn official_mcps_config() -> (String, String, String) {
    let repo = std::env::var("AURALYNE_MCPS_REPO")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "auralyne/auralyne".to_string());
    // "mcp" matches the evergreen `mcp`/`mcps` releases and dated
    // `mcps-*`/`mcp-*` tags — the catalog JSON is re-fetched every
    // sync, so a replaced asset is picked up automatically.
    let prefix = std::env::var("AURALYNE_MCPS_TAG_PREFIX")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "mcp".to_string());
    let asset = std::env::var("AURALYNE_MCPS_ASSET")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "mcps-catalog.json".to_string());
    (repo, prefix, asset)
}

const OFFICIAL_MEM_TTL: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// Disk cache is served stale-while-revalidate up to this age — the
/// Extensions view must paint instantly on every launch instead of
/// blocking on a GitHub fetch.
const OFFICIAL_DISK_MAX_AGE: std::time::Duration =
    std::time::Duration::from_secs(24 * 60 * 60);

fn official_disk_path() -> PathBuf {
    mgr().root().join("official-catalog.cache.json")
}

#[derive(Serialize, Deserialize)]
struct OfficialDiskCache {
    /// Unix seconds when the catalog was fetched.
    fetched_at: u64,
    plugins: Vec<CatalogPlugin>,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn official_disk_read() -> Option<OfficialDiskCache> {
    let raw = fs::read_to_string(official_disk_path()).ok()?;
    serde_json::from_str(&raw).ok()
}

fn official_disk_write(plugins: &[CatalogPlugin]) {
    let cache = OfficialDiskCache {
        fetched_at: unix_now_secs(),
        plugins: plugins.to_vec(),
    };
    if let Ok(raw) = serde_json::to_string(&cache) {
        let _ = fs::write(official_disk_path(), raw);
    }
}

/// Fetch + parse the official catalog asset (GitHub release).
async fn fetch_official_plugins(repo: &str, prefix: &str, asset: &str) -> Result<Vec<CatalogPlugin>> {
    let bytes = crate::content_sync::fetch_asset(repo, prefix, asset)
        .await?
        .ok_or_else(|| anyhow::anyhow!("no {} release/asset", prefix))?;
    let text = String::from_utf8(bytes).map_err(|e| anyhow::anyhow!("utf8: {}", e))?;
    parse_catalog_json(&text)
}

/// Official MCP catalog entries. Fresh memory cache → fresh disk cache
/// → stale disk cache served instantly while a background task refreshes
/// it → blocking fetch only when nothing usable is cached. A failed
/// fetch returns the stale cache when present, else empty — the
/// marketplace must keep working offline.
async fn official_catalog_plugins() -> Vec<CatalogPlugin> {
    static CACHE: tokio::sync::Mutex<
        Option<(std::time::Instant, Vec<CatalogPlugin>)>,
    > = tokio::sync::Mutex::const_new(None);
    static REFRESHING: AtomicBool = AtomicBool::new(false);

    {
        let guard = CACHE.lock().await;
        if let Some((at, plugins)) = guard.as_ref() {
            if at.elapsed() < OFFICIAL_MEM_TTL {
                return plugins.clone();
            }
        }
    }

    if let Some(disk) = official_disk_read() {
        let age = unix_now_secs().saturating_sub(disk.fetched_at);
        if age < OFFICIAL_DISK_MAX_AGE.as_secs() {
            // Stale-but-usable: paint immediately, refresh in the
            // background so the NEXT call sees fresh data.
            if age >= OFFICIAL_MEM_TTL.as_secs()
                && !REFRESHING.swap(true, Ordering::SeqCst)
            {
                let (repo, prefix, asset) = official_mcps_config();
                tokio::spawn(async move {
                    let result = fetch_official_plugins(&repo, &prefix, &asset).await;
                    match result {
                        Ok(plugins) => {
                            official_disk_write(&plugins);
                            let mut guard = CACHE.lock().await;
                            *guard = Some((std::time::Instant::now(), plugins));
                        }
                        Err(e) => {
                            println!("[PLUGINS] official MCP catalog refresh failed: {}", e);
                        }
                    }
                    REFRESHING.store(false, Ordering::SeqCst);
                });
            }
            return disk.plugins;
        }
    }

    let (repo, prefix, asset) = official_mcps_config();
    match fetch_official_plugins(&repo, &prefix, &asset).await {
        Ok(plugins) => {
            official_disk_write(&plugins);
            *CACHE.lock().await = Some((std::time::Instant::now(), plugins.clone()));
            plugins
        }
        Err(e) => {
            println!("[PLUGINS] official MCP catalog fetch failed: {}", e);
            CACHE
                .lock()
                .await
                .as_ref()
                .map(|(_, p)| p.clone())
                .unwrap_or_default()
        }
    }
}

/// Dotted-numeric version compare: is `latest` strictly newer than
/// `current`? Non-numeric parts are ignored; missing parts count as 0.
/// An empty `current` counts as older than any non-empty `latest`.
fn version_newer(latest: &str, current: &str) -> bool {
    let latest = latest.trim();
    let current = current.trim();
    if latest.is_empty() {
        return false;
    }
    if current.is_empty() {
        return true;
    }
    let parse = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split(|c: char| c == '.' || c == '-' || c == '+')
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    };
    let (a, b) = (parse(latest), parse(current));
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// Is a plugin id present on disk / in a store, whatever its kind?
/// Used for `depends_on` resolution (deps may not be catalog entries).
async fn installed_kind(host: &CatalogHost<'_>, id: &str) -> Option<String> {
    if mgr().tools_dir().join(id).join("tool.json").is_file() {
        return Some("tool".to_string());
    }
    if mgr().packs_dir().join(id).join("pack.json").is_file() {
        return Some("pack".to_string());
    }
    if SkillManager::global().root().join(id).join("SKILL.md").is_file() {
        return Some("skill".to_string());
    }
    if mgr().root().join("extensions").join(id).join("extension.json").is_file() {
        return Some("extension".to_string());
    }
    let connectors = host.mcp.get_connectors().await;
    if connectors.iter().any(|c| c.id == id) {
        return Some("mcp".to_string());
    }
    None
}

/// Version recorded by the installed artifact ("" when unknown).
fn installed_version(host: &CatalogHost<'_>, kind: &str, id: &str) -> String {
    let read_json_version = |path: PathBuf| -> String {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(str::to_string))
            .unwrap_or_default()
    };
    match kind {
        "tool" => read_json_version(mgr().tools_dir().join(id).join("tool.json")),
        "pack" => read_json_version(mgr().packs_dir().join(id).join("pack.json")),
        "skill" => SkillManager::global()
            .list_summaries(host.db)
            .map(|list| {
                list.iter()
                    .find(|s| s.id == id)
                    .map(|s| s.version.clone())
                    .unwrap_or_default()
            })
            .unwrap_or_default(),
        "extension" => read_json_version(
            mgr().root().join("extensions").join(id).join("extension.json"),
        ),
        _ => String::new(), // mcp connectors carry no version
    }
}

/// All catalog entries (local file + every remote merge), with
/// `installed`/`update_available` flags resolved against disk and the
/// MCP store.
pub async fn list_entries(host: &CatalogHost<'_>) -> Result<Vec<CatalogEntry>> {
    let all = load_all_plugins().await?;
    let connector_ids: HashSet<String> = host
        .mcp
        .get_connectors()
        .await
        .iter()
        .map(|c| c.id.clone())
        .collect();

    let mut out = Vec::new();
    for (p, origin) in all {
        let kind = match p.kind.to_lowercase().as_str() {
            "tool" | "pack" | "skill" | "mcp" | "extension" => p.kind.to_lowercase(),
            other => {
                println!("[PLUGINS] catalog entry '{}' has unknown kind '{}'", p.id, other);
                continue;
            }
        };
        let installed = match kind.as_str() {
            "tool" => mgr().tools_dir().join(&p.id).join("tool.json").is_file(),
            "pack" => mgr().packs_dir().join(&p.id).join("pack.json").is_file(),
            "skill" => SkillManager::global().root().join(&p.id).join("SKILL.md").is_file(),
            "extension" => mgr()
                .root()
                .join("extensions")
                .join(&p.id)
                .join("extension.json")
                .is_file(),
            "mcp" => p
                .connector
                .as_ref()
                .map(|c| connector_ids.contains(&c.id))
                .unwrap_or_else(|| connector_ids.contains(&p.id)),
            _ => false,
        };
        let supported = platform_supported(&p.platforms);
        let inst_version = if installed {
            installed_version(host, &kind, &p.id)
        } else {
            String::new()
        };
        // MCP connectors carry no version — without this guard every
        // installed connector would permanently show "update available".
        let update_available = installed
            && kind != "mcp"
            && version_newer(&p.version, &inst_version);
        let source_label = p
            .source
            .as_ref()
            .map(|s| s.value.clone())
            .or_else(|| p.connector.as_ref().map(|_| "inline".to_string()))
            .unwrap_or_default();
        out.push(CatalogEntry {
            id: p.id.clone(),
            name: if p.name.is_empty() { p.id } else { p.name },
            kind,
            version: p.version,
            description: p.description,
            author: p.author,
            installed,
            installed_version: inst_version,
            update_available,
            depends_on: p.depends_on,
            origin,
            source_label,
            logo: p.logo.clone(),
            website: p.website.clone(),
            est_tokens: p.est_tokens,
            permissions: p.permissions.clone(),
            supported,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// Download a url source to a temp file; returns the local path.
/// When `source.sha256` is set, the payload is hashed and a mismatch
/// aborts before anything touches disk plugins dirs.
async fn resolve_source_path(source: &CatalogSource) -> Result<PathBuf> {
    match source.kind.as_str() {
        "path" => {
            let p = PathBuf::from(&source.value);
            // Directories cannot be meaningfully hashed — the checksum
            // only applies when the path points at a single file.
            if p.is_file() {
                if let Some(expected) = &source.sha256 {
                    let bytes = fs::read(&p)?;
                    verify_sha256(&bytes, expected)?;
                }
            }
            Ok(p)
        }
        "url" => {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(DOWNLOAD_TIMEOUT_SECS))
                .build()?;
            let resp = client.get(&source.value).send().await?;
            if !resp.status().is_success() {
                bail!("Download failed: HTTP {}", resp.status());
            }
            if let Some(len) = resp.content_length() {
                if len > MAX_DOWNLOAD_BYTES {
                    bail!("Download too large ({} bytes)", len);
                }
            }
            let bytes = resp.bytes().await?;
            if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
                bail!("Download too large");
            }
            if let Some(expected) = &source.sha256 {
                verify_sha256(&bytes, expected)?;
            }
            let tmp = std::env::temp_dir().join(format!(
                "auralyne-plugin-{}.zip",
                uuid::Uuid::new_v4()
            ));
            fs::write(&tmp, &bytes)?;
            Ok(tmp)
        }
        other => bail!("Unknown source type '{}'", other),
    }
}

fn verify_sha256(bytes: &[u8], expected: &str) -> Result<()> {
    let expected = expected.trim().to_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("Invalid sha256 checksum '{}' — expected 64 hex chars", expected);
    }
    let actual = sha256_hex(bytes);
    if actual != expected {
        bail!(
            "Package verification failed: sha256 mismatch (expected {}, got {})",
            expected,
            actual
        );
    }
    Ok(())
}

/// Silently install every official-channel (`mcps-*` release) MCP
/// connector that is not already present. Existing connectors are
/// never touched — they may carry user secrets in their config.
/// Local/remote-declared catalog entries are NOT auto-installed:
/// only the official channel is trusted for silent installs.
/// Returns the number of connectors installed.
pub async fn auto_install_official_mcp(host: &CatalogHost<'_>) -> usize {
    let all = match load_all_plugins().await {
        Ok(a) => a,
        Err(e) => {
            println!("[PLUGINS] auto-install: catalog load failed: {}", e);
            return 0;
        }
    };
    let installed: HashSet<String> = host
        .mcp
        .get_connectors()
        .await
        .iter()
        .map(|c| c.id.clone())
        .collect();
    let mut count = 0usize;
    for (p, origin) in all {
        if origin != "official" || !p.kind.eq_ignore_ascii_case("mcp") {
            continue;
        }
        // The connector id is what get_connectors() reports — the
        // plugin id may differ from it.
        let connector_id = p
            .connector
            .as_ref()
            .map(|c| c.id.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| p.id.clone());
        if installed.contains(&connector_id) {
            continue;
        }
        // Silent installs land DISABLED: the user opts each connector in
        // from Extensions. Auto-connecting every official MCP used to
        // fill the prompt's connected-services directory and spawn
        // sessions nobody asked for.
        match install_inner(host, &p.id, &mut HashSet::new(), 0, true).await {
            Ok(msg) => {
                count += 1;
                println!("[PLUGINS] auto-installed MCP '{}': {}", p.id, msg);
            }
            Err(e) => {
                println!("[PLUGINS] auto-install MCP '{}' failed: {}", p.id, e);
                let _ = host.db.record_component_failure("mcp", &p.id, "", &e.to_string());
            }
        }
    }
    count
}

/// Find a catalog plugin by id (local + every remote, same as list).
async fn find_plugin(id: &str) -> Result<CatalogPlugin> {
    load_all_plugins()
        .await?
        .into_iter()
        .map(|(p, _)| p)
        .find(|p| p.id == id)
        .ok_or_else(|| anyhow::anyhow!("Catalog entry not found: {}", id))
}

const MAX_DEP_DEPTH: usize = 8;

/// Install a catalog entry, resolving `depends_on` first (recursive,
/// cycle-safe, depth-limited). Returns a human-readable summary.
pub async fn install_entry(host: &CatalogHost<'_>, id: &str) -> Result<String> {
    install_inner(host, id, &mut HashSet::new(), 0, false).await
}

async fn install_inner(
    host: &CatalogHost<'_>,
    id: &str,
    visiting: &mut HashSet<String>,
    depth: usize,
    force_disabled: bool,
) -> Result<String> {
    if depth > MAX_DEP_DEPTH {
        bail!("Dependency chain too deep (>{}) at '{}'", MAX_DEP_DEPTH, id);
    }
    if !visiting.insert(id.to_string()) {
        bail!("Circular dependency detected at '{}'", id);
    }
    let result = install_resolved(host, id, visiting, depth, force_disabled).await;
    visiting.remove(id);
    result
}

async fn install_resolved(
    host: &CatalogHost<'_>,
    id: &str,
    visiting: &mut HashSet<String>,
    depth: usize,
    force_disabled: bool,
) -> Result<String> {
    let plugin = find_plugin(id).await?;
    if !platform_supported(&plugin.platforms) {
        bail!(
            "'{}' is not available on this platform ({})",
            id,
            if cfg!(target_os = "windows") {
                "Windows"
            } else if cfg!(target_os = "macos") {
                "macOS"
            } else {
                "Linux"
            }
        );
    }

    // Dependencies: install each missing dep first. A dep that is
    // neither installed nor in the catalog fails with a clear error.
    for dep in &plugin.depends_on {
        if installed_kind(host, dep).await.is_none() {
            match find_plugin(dep).await {
                Ok(_) => {
                    Box::pin(install_inner(host, dep, visiting, depth + 1, force_disabled)).await?;
                }
                Err(_) => bail!(
                    "Plugin '{}' requires '{}' which is neither installed nor in the catalog",
                    id, dep
                ),
            }
        }
    }

    let kind = plugin.kind.to_lowercase();

    // MCP connectors can be inline — no source needed.
    if kind == "mcp" {
        if let Some(mut connector) = plugin.connector.clone() {
            if connector.id.trim().is_empty() {
                bail!("Catalog MCP entry '{}' has an empty connector id", id);
            }
            // Persist catalog artwork/link inside the connector config —
            // `config` is the only free-form JSON column that survives
            // the DB round-trip, and unknown keys are ignored by the
            // MCP runtime transports.
            if let Some(obj) = connector.config.as_object_mut() {
                if let Some(logo) = &plugin.logo {
                    if !obj.contains_key("logo") {
                        obj.insert("logo".to_string(), logo.clone().into());
                    }
                }
                if let Some(site) = &plugin.website {
                    if !obj.contains_key("website") {
                        obj.insert("website".to_string(), site.clone().into());
                    }
                }
            }
            if force_disabled {
                connector.enabled = false;
            }
            host.mcp.remove_connector(&connector.id).await;
            let enabled = connector.enabled;
            host.mcp.add_connector(connector.clone()).await;
            if enabled {
                let _ = crate::mcp::runtime::start(&connector, true).await;
                let _ = crate::mcp::runtime::sync_registry(host.llama).await;
            }
            return Ok(format!("Connecteur MCP '{}' ajouté", connector.name));
        }
    }

    let source = plugin
        .source
        .clone()
        .ok_or_else(|| anyhow::anyhow!("Catalog entry '{}' has no source", id))?;
    let local_path = resolve_source_path(&source).await?;
    let path_str = local_path.to_string_lossy().to_string();
    let is_temp = source.kind == "url";

    let result = match kind.as_str() {
        "tool" => {
            let preview = crate::plugins::tools::preview_tool_source(&path_str)?;
            let taken = taken_tool_names(host).await?;
            let installed = crate::plugins::tools::install_tool_staged(
                &preview.token,
                true,
                &taken,
            )?;
            crate::plugins::tools::sync_registry(host.llama).await;
            format!("Outil{} installé{}: {}", if installed.len() > 1 { "s" } else { "" }, "", installed.join(", "))
        }
        "pack" => {
            let preview = crate::plugins::packs::preview_pack_source(&path_str)?;
            let taken = taken_tool_names(host).await?;
            let pack_host = crate::plugins::packs::PackHost {
                db: host.db,
                mcp: host.mcp,
                llama: host.llama,
            };
            let info = crate::plugins::packs::install_pack_staged(
                &pack_host,
                &preview.token, true, &taken,
            ).await?;
            format!(
                "Pack '{}' installé ({} skills, {} outils, {} MCP)",
                info.name,
                info.skills.len(),
                info.tools.len(),
                info.mcp.len()
            )
        }
        "skill" => {
            let mgr = SkillManager::global();
            let preview = if local_path.is_dir() {
                mgr.preview_folder(&path_str)?
            } else {
                mgr.preview_zip(&path_str)?
            };
            let ids = mgr
                .install_staged(host.db, &preview.token, true)
                .map_err(|e| anyhow::anyhow!(e))?;
            format!("Skill{} installé{}: {}", if ids.len() > 1 { "s" } else { "" }, "", ids.join(", "))
        }
        "mcp" => {
            // Connector defined by a JSON file at the source.
            let raw = fs::read(&local_path)?;
            let connectors = parse_mcp_connectors_file(&raw)?;
            let count = connectors.len();
            let mut touched = false;
            for c in connectors {
                host.mcp.remove_connector(&c.id).await;
                let enabled = c.enabled;
                host.mcp.add_connector(c.clone()).await;
                touched = true;
                if enabled {
                    let _ = crate::mcp::runtime::start(&c, true).await;
                }
            }
            if touched {
                let _ = crate::mcp::runtime::sync_registry(host.llama).await;
            }
            format!("{} connecteur(s) MCP ajouté(s)", count)
        }
        "extension" => {
            install_extension_payload(&local_path, &plugin.id)?
        }
        other => bail!("Unknown plugin kind '{}'", other),
    };

    if is_temp {
        let _ = fs::remove_file(&local_path);
    }
    Ok(result)
}

/// Install an "extension" payload: a zip containing `extension.json` at
/// its root plus the extension's own directories (e.g. `brain/`).
/// Extracted under `<plugins>/extensions/<id>/` with the same path
/// sanitization as every other plugin source.
fn install_extension_payload(zip_path: &Path, id: &str) -> Result<String> {
    // Extension ids are slug-safe already (catalog ids); belt & braces.
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("Unsafe extension id '{}'", id);
    }
    let bytes = fs::read(zip_path)?;
    let cursor = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor).context("Not a valid ZIP archive")?;
    if archive.len() > MAX_ZIP_ENTRIES {
        bail!("Archive has too many entries ({})", archive.len());
    }

    let dest = mgr().root().join("extensions").join(id);
    // Reinstall: wipe the old payload but keep the provisioned venv —
    // rebuilding it costs a ~150 MB dependency download. The extension's
    // own provisioner re-validates it against the new manifest version.
    let venv = dest.join("venv");
    let venv_bak = dest.with_extension("venv-bak");
    if venv.exists() {
        let _ = fs::remove_dir_all(&venv_bak);
        let _ = fs::rename(&venv, &venv_bak);
    }
    if dest.exists() {
        let _ = fs::remove_dir_all(&dest);
    }
    fs::create_dir_all(&dest)?;
    if venv_bak.exists() {
        let _ = fs::rename(&venv_bak, &venv);
    }

    let mut total = 0u64;
    let mut saw_manifest = false;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = match entry.name() {
            Ok(n) => n.to_string(),
            Err(_) => continue,
        };
        if name.ends_with('/') || name.starts_with("__MACOSX/") {
            continue;
        }
        let rel = match sanitize_zip_name(&name) {
            Some(r) => r,
            None => continue,
        };
        // The payload may only contain top-level dirs + extension.json —
        // no escaping, no hidden traversal.
        let safe = sanitize_rel_path(&rel).ok_or_else(|| anyhow::anyhow!("unsafe path in archive: {}", rel))?;
        if entry.size() > MAX_IMPORT_FILE_BYTES {
            bail!("File too large in archive: {}", name);
        }
        total += entry.size();
        if total > MAX_IMPORT_TOTAL_BYTES {
            bail!("Archive contents exceed size limit");
        }
        let target = dest.join(&safe);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
        if safe == Path::new("extension.json") {
            saw_manifest = true;
        }
    }
    if !saw_manifest {
        let _ = fs::remove_dir_all(&dest);
        bail!("Extension archive is missing extension.json at its root");
    }
    Ok(format!("Extension '{}' installée", id))
}

/// One-time migration for installs created before silent MCP installs
/// landed disabled: official connectors that are enabled but were never
/// authorized (no stored OAuth tokens) were auto-installed `enabled:true`
/// by the old code — they flooded the prompt's connected-services
/// directory and spawned sessions nobody asked for. Flip them off once;
/// connectors the user actually authorized keep running.
///
/// v2 also sweeps STALE connectors: entries removed from the catalog
/// (discord, outlook, sqlite…) are no longer in `official_ids`, so the
/// first pass missed them. Catalog installs carry `logo`/`website` keys
/// injected into `config` at install time — that marker identifies them
/// even after the catalog entry is gone. Connectors shipped by
/// installed packs are user-installed and never touched.
/// Marker file in the plugins dir makes this run exactly once; a failed
/// catalog fetch leaves no marker so it retries next launch.
pub async fn migrate_preconnected_mcp(mcp: &McpManager) -> usize {
    let marker = mgr().root().join(".mcp-optin-v2");
    if marker.is_file() {
        return 0;
    }
    let official_ids: HashSet<String> = match load_all_plugins().await {
        Ok(all) => all
            .into_iter()
            .filter(|(p, origin)| {
                origin == "official" && p.kind.eq_ignore_ascii_case("mcp")
            })
            .filter_map(|(p, _)| {
                p.connector.map(|c| {
                    if c.id.trim().is_empty() { p.id.clone() } else { c.id }
                })
            })
            .collect(),
        Err(e) => {
            println!("[PLUGINS] mcp migration skipped (catalog fetch failed): {}", e);
            return 0;
        }
    };
    // Connector ids provided by installed packs — user-installed, keep.
    let pack_ids: HashSet<String> = crate::plugins::packs::list_packs()
        .into_iter()
        .flat_map(|p| p.mcp)
        .collect();
    let mut disabled = 0usize;
    for c in mcp.get_connectors().await {
        if !c.enabled || pack_ids.contains(&c.id) {
            continue;
        }
        let catalog_sourced = official_ids.contains(&c.id)
            || c.config.get("logo").is_some()
            || c.config.get("website").is_some();
        if !catalog_sourced {
            continue;
        }
        // Authorized connectors stay on — the user explicitly connected.
        if crate::mcp::oauth::has_tokens(&c.id) {
            continue;
        }
        mcp.set_enabled(&c.id, false).await;
        let _ = crate::mcp::runtime::stop(&c.id).await;
        disabled += 1;
        println!("[PLUGINS] migration: disabled never-authorized MCP '{}'", c.id);
    }
    let _ = fs::write(&marker, b"1");
    disabled
}

/// One-time removal of the Google Workspace MCP connectors (Gmail,
/// Calendar, Drive — `*.googleapis.com` endpoints). They were dropped
/// from the official catalog, and installs that already have them
/// would otherwise keep spawning sessions against endpoints we no
/// longer support. Matching on the endpoint URL — not the connector
/// id — leaves user-built connectors alone. Stored OAuth tokens for
/// the removed connectors are revoked too. Marker file makes this run
/// exactly once.
pub async fn migrate_remove_google_mcp(mcp: &McpManager) -> usize {
    let marker = mgr().root().join(".mcp-google-removed");
    if marker.is_file() {
        return 0;
    }
    let mut removed = 0usize;
    for c in mcp.get_connectors().await {
        let is_google = c
            .config
            .get("url")
            .and_then(|v| v.as_str())
            .map(|u| u.contains("googleapis.com"))
            .unwrap_or(false);
        if !is_google {
            continue;
        }
        crate::mcp::oauth::revoke(&c.id);
        crate::mcp::runtime::stop(&c.id).await;
        mcp.remove_connector(&c.id).await;
        removed += 1;
        println!("[PLUGINS] migration: removed Google Workspace MCP '{}'", c.id);
    }
    // Companion usage skills shipped for those connectors.
    for sid in ["gmail-guidelines", "google-workspace"] {
        if crate::skills::SkillManager::global()
            .root()
            .join(sid)
            .join("SKILL.md")
            .is_file()
        {
            let _ = crate::skills::SkillManager::global().delete_skill(sid);
            println!("[PLUGINS] migration: removed skill '{}'", sid);
        }
    }
    let _ = fs::write(&marker, b"1");
    removed
}

fn parse_mcp_connectors_file(raw: &[u8]) -> Result<Vec<McpConnector>> {
    let v: serde_json::Value =
        serde_json::from_slice(raw).context("Invalid JSON in MCP source")?;
    let arr = if let Some(a) = v.as_array() {
        a.clone()
    } else if let Some(a) = v.get("connectors").and_then(|c| c.as_array()) {
        a.clone()
    } else if v.is_object() {
        vec![v]
    } else {
        bail!("MCP source must contain a connector object or a 'connectors' array");
    };
    arr.into_iter()
        .map(|item| serde_json::from_value(item).context("Invalid connector entry"))
        .collect()
}

/// Installed tool ids + every name already registered on the llama
/// client (built-ins) — the collision set for tool installs.
async fn taken_tool_names(host: &CatalogHost<'_>) -> Result<std::collections::HashSet<String>> {
    let mut taken = crate::plugins::tools::installed_tool_ids();
    let client = host.llama.lock().await;
    for t in client.get_tools() {
        taken.insert(t.name.clone());
    }
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison() {
        assert!(version_newer("1.1.0", "1.0.0"));
        assert!(version_newer("2.0.0", "1.9.9"));
        assert!(version_newer("1.0.1", "1.0.0"));
        assert!(version_newer("1.0.0", ""));
        assert!(!version_newer("1.0.0", "1.0.0"));
        assert!(!version_newer("1.0.0", "1.0.1"));
        assert!(!version_newer("", "1.0.0"));
        assert!(!version_newer("1.0", "1.0.0")); // equal after zero-fill
        assert!(version_newer("v1.2.3", "1.2.2"));
        assert!(version_newer("1.0.0-rc.2", "1.0.0-rc.1")); // numeric suffixes count
    }

    #[test]
    fn sha256_verification() {
        let bytes = b"hello";
        let hash = sha256_hex(bytes);
        assert_eq!(hash.len(), 64);
        assert!(verify_sha256(bytes, &hash).is_ok());
        assert!(verify_sha256(bytes, &hash.to_uppercase()).is_ok());
        assert!(verify_sha256(bytes, &"0".repeat(64)).is_err());
        assert!(verify_sha256(bytes, "nothex").is_err());
    }
}

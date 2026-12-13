//! Plugin packs: a folder/zip bundling skills, tools and MCP connectors.
//!
//! Expected layout inside the pack source:
//!   pack.json            (optional) {"id","name","description","version","author"}
//!   skills/<dir>/SKILL.md...
//!   tools/<dir>/tool.json...
//!   mcp.json             connector object | {"connectors":[...]} | array
//!   mcp/<name>.json      same shapes, one file per connector set
//!
//! Installing distributes each part into its own store (skills tree,
//! `data/plugins/tools`, `mcp_connectors.json`) and records the
//! installed ids in `packs/<id>/pack.json` so the pack can be removed
//! later without touching unrelated user data.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::*;
use crate::core::{AppState, Database, LlamaClient, McpConnector, McpManager};
use crate::skills::SkillManager;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PackManifest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    /// Master switch: when false the pack's components (tools, skills,
    /// MCP connectors it installed) are disabled. Default true.
    #[serde(default = "default_pack_enabled")]
    pub enabled: bool,
    /// Ids installed by this pack — written at install time.
    #[serde(default)]
    pub installed: PackInstalled,
}

fn default_pack_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PackInstalled {
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub mcp: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginPackInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub enabled: bool,
    pub skills: Vec<String>,
    pub tools: Vec<String>,
    pub mcp: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackPreview {
    pub token: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub skills: Vec<String>,
    pub tools: Vec<String>,
    pub mcp: Vec<String>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

fn mgr() -> &'static PluginManager {
    PluginManager::global()
}

// ------------------------------------------------------------------
// Listing installed packs
// ------------------------------------------------------------------

pub fn list_packs() -> Vec<PluginPackInfo> {
    let mut out = Vec::new();
    let read = match fs::read_dir(mgr().packs_dir()) {
        Ok(r) => r,
        Err(_) => return out,
    };
    for item in read.flatten() {
        let dir = item.path();
        if !dir.is_dir() {
            continue;
        }
        let id = item.file_name().to_string_lossy().to_string();
        if id.starts_with('.') {
            continue;
        }
        let manifest_path = dir.join("pack.json");
        match fs::read_to_string(&manifest_path)
            .ok()
            .and_then(|s| serde_json::from_str::<PackManifest>(&s).ok())
        {
            Some(m) => out.push(PluginPackInfo {
                id: if m.id.is_empty() { id.clone() } else { m.id },
                name: if m.name.is_empty() { id.clone() } else { m.name },
                description: m.description,
                version: m.version,
                author: m.author,
                enabled: m.enabled,
                skills: m.installed.skills,
                tools: m.installed.tools,
                mcp: m.installed.mcp,
                error: None,
            }),
            None => out.push(PluginPackInfo {
                id,
                name: String::new(),
                description: String::new(),
                version: String::new(),
                author: String::new(),
                enabled: false,
                skills: Vec::new(),
                tools: Vec::new(),
                mcp: Vec::new(),
                error: Some("pack.json missing or unreadable".to_string()),
            }),
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

// ------------------------------------------------------------------
// Preview
// ------------------------------------------------------------------

fn child_dirs_with(dir: &Path, marker: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let read = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return out,
    };
    for item in read.flatten() {
        let name = item.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let p = item.path();
        if !p.is_dir() {
            continue;
        }
        let has = fs::read_dir(&p).map(|r| {
            r.flatten().any(|i| {
                i.file_name().to_string_lossy().eq_ignore_ascii_case(marker)
                    && i.path().is_file()
            })
        }).unwrap_or(false);
        if has {
            out.push(p);
        }
    }
    out.sort();
    out
}

fn dir_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Extract connector objects from an mcp json file's bytes.
/// Accepts: a single connector object, {"connectors":[...]}, or a bare array.
pub(crate) fn parse_mcp_file(bytes: &[u8]) -> Result<Vec<McpConnector>> {
    let v: serde_json::Value =
        serde_json::from_slice(bytes).context("Invalid JSON in MCP connector file")?;
    let arr = if let Some(a) = v.as_array() {
        a.clone()
    } else if let Some(a) = v.get("connectors").and_then(|c| c.as_array()) {
        a.clone()
    } else if v.is_object() {
        vec![v]
    } else {
        bail!("MCP file must contain a connector object or a 'connectors' array");
    };
    let mut out = Vec::new();
    for item in arr {
        let c: McpConnector = serde_json::from_value(item)
            .context("Connector entry missing id/name/config fields")?;
        out.push(c);
    }
    Ok(out)
}

/// Collect every MCP connector defined by the staged pack source.
fn collect_mcp(src: &Path) -> Result<Vec<McpConnector>> {
    let mut out = Vec::new();
    let mcp_json = src.join("mcp.json");
    if mcp_json.is_file() {
        out.extend(parse_mcp_file(&fs::read(&mcp_json)?)?);
    }
    let mcp_dir = src.join("mcp");
    if mcp_dir.is_dir() {
        let mut files: Vec<PathBuf> = fs::read_dir(&mcp_dir)?
            .flatten()
            .map(|i| i.path())
            .filter(|p| p.is_file() && p.extension().map(|e| e == "json").unwrap_or(false))
            .collect();
        files.sort();
        for f in files {
            out.extend(parse_mcp_file(&fs::read(&f)?)?);
        }
    }
    Ok(out)
}

/// Preview a pack source (folder or zip). Stages files under
/// `.staging/<token>/src` for `install_pack_staged`.
pub fn preview_pack_source(path: &str) -> Result<PackPreview> {
    let files = load_source_files(path)?;
    let token = uuid::Uuid::new_v4().to_string();
    let src = stage_files(&token, &files)?;

    let mut warnings = Vec::new();
    let mut errors = Vec::new();

    // Optional pack.json metadata at the source root.
    let mut name = String::new();
    let mut description = String::new();
    let mut version = String::new();
    let manifest_path = src.join("pack.json");
    if manifest_path.is_file() {
        match fs::read_to_string(&manifest_path)
            .ok()
            .and_then(|s| serde_json::from_str::<PackManifest>(&s).ok())
        {
            Some(m) => {
                name = m.name;
                description = m.description;
                version = m.version;
            }
            None => warnings.push("pack.json is not valid JSON — using defaults".to_string()),
        }
    }
    if name.is_empty() {
        // Fall back to the source folder/zip basename.
        name = PathBuf::from(path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Pack".to_string());
    }

    let skill_dirs = child_dirs_with(&src.join("skills"), "SKILL.md");
    let tool_dirs = child_dirs_with(&src.join("tools"), "tool.json");
    let mcp = match collect_mcp(&src) {
        Ok(c) => c,
        Err(e) => {
            errors.push(format!("MCP section: {}", e));
            Vec::new()
        }
    };

    let skills: Vec<String> = skill_dirs.iter().map(|d| dir_name(d)).collect();
    let tools: Vec<String> = tool_dirs.iter().map(|d| dir_name(d)).collect();
    let mcp_ids: Vec<String> = mcp.iter().map(|c| c.id.clone()).collect();

    if skills.is_empty() && tools.is_empty() && mcp.is_empty() {
        let _ = fs::remove_dir_all(mgr().staging_dir().join(&token));
        bail!("Not a plugin pack — expected skills/, tools/ or mcp.json inside");
    }
    if !skills.is_empty() && !src.join("skills").is_dir() {
        warnings.push("skills/ entries found outside skills/ are ignored".to_string());
    }

    // Persist preview metadata so install can recover the display name
    // even when the pack has no pack.json.
    let preview_meta = serde_json::json!({
        "name": name, "description": description, "version": version,
    });
    let _ = fs::write(
        mgr().staging_dir().join(&token).join("preview.json"),
        serde_json::to_string(&preview_meta).unwrap_or_default(),
    );

    Ok(PackPreview {
        token,
        name,
        description,
        version,
        skills,
        tools,
        mcp: mcp_ids,
        warnings,
        errors,
    })
}

// ------------------------------------------------------------------
// Install / delete
// ------------------------------------------------------------------

/// The services a pack install/delete needs — decoupled from `AppState`
/// so both the Tauri commands and the HTTP API can drive packs.
pub struct PackHost<'a> {
    pub db: &'a Database,
    pub mcp: &'a McpManager,
    pub llama: &'a std::sync::Arc<tokio::sync::Mutex<LlamaClient>>,
}

impl<'a> PackHost<'a> {
    pub fn from_state(state: &'a AppState) -> Self {
        Self {
            db: state.db.as_ref(),
            mcp: state.mcp_manager.as_ref(),
            llama: &state.llama,
        }
    }
}

/// Install a staged pack. `taken_tools` = installed tool ids + built-in
/// tool names (collision check, same rule as tool imports).
pub async fn install_pack_staged(
    host: &PackHost<'_>,
    token: &str,
    overwrite: bool,
    taken_tools: &std::collections::HashSet<String>,
) -> Result<PluginPackInfo> {
    let staging = mgr().staging_dir().join(token);
    let src = staging.join("src");
    if !src.is_dir() {
        bail!("Import session not found or already installed: {}", token);
    }

    let db = host.db;
    let skills_mgr = SkillManager::global();
    let skills_root = skills_mgr.root().to_path_buf();

    let mut installed = PackInstalled::default();
    let mut warnings = Vec::new();

    // --- skills ---
    for dir in child_dirs_with(&src.join("skills"), "SKILL.md") {
        let sid = crate::skills::normalize_skill_id(&dir_name(&dir));
        if sid.is_empty() {
            warnings.push(format!("Skipped skill with unusable name: {:?}", dir));
            continue;
        }
        let dest = skills_root.join(&sid);
        if dest.exists() {
            if !overwrite {
                warnings.push(format!("Skill '{}' already exists — skipped", sid));
                continue;
            }
            skills_mgr.delete_skill(&sid).ok();
        }
        if let Err(e) = copy_tree(&dir, &dest) {
            warnings.push(format!("Skill '{}': {}", sid, e));
            continue;
        }
        skills_mgr.mark_custom(db, &sid).ok();
        installed.skills.push(sid);
    }
    if !installed.skills.is_empty() {
        skills_mgr.invalidate();
    }

    // --- tools ---
    for dir in child_dirs_with(&src.join("tools"), "tool.json") {
        match crate::plugins::tools::install_tool_dir(&dir, overwrite, taken_tools) {
            Ok(id) => installed.tools.push(id),
            Err(e) => warnings.push(format!("Tool '{}': {}", dir_name(&dir), e)),
        }
    }

    // --- MCP connectors ---
    match collect_mcp(&src) {
        Ok(connectors) => {
            for c in connectors {
                if c.id.trim().is_empty() {
                    warnings.push("Skipped MCP connector with empty id".to_string());
                    continue;
                }
                if overwrite {
                    host.mcp.remove_connector(&c.id).await;
                }
                host.mcp.add_connector(c.clone()).await;
                installed.mcp.push(c.id);
            }
        }
        Err(e) => warnings.push(format!("MCP section: {}", e)),
    }

    // --- pack manifest ---
    let mut manifest = PackManifest::default();
    let manifest_path = src.join("pack.json");
    if let Some(m) = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str::<PackManifest>(&s).ok())
    {
        manifest = m;
    }
    // Preview-time metadata (name fallback = source basename).
    let preview_meta: serde_json::Value = fs::read_to_string(staging.join("preview.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null);
    let preview_name = preview_meta
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let pack_id = if !manifest.id.trim().is_empty() {
        slugify_pack_id(&manifest.id).unwrap_or_else(|| "pack".to_string())
    } else {
        slugify_pack_id(if !manifest.name.trim().is_empty() {
            &manifest.name
        } else {
            preview_name
        })
        .unwrap_or_else(|| "pack".to_string())
    };

    manifest.id = pack_id.clone();
    if manifest.name.trim().is_empty() {
        manifest.name = if !preview_name.is_empty() {
            preview_name.to_string()
        } else {
            pack_id.clone()
        };
    }
    if manifest.description.trim().is_empty() {
        manifest.description = preview_meta
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
    }
    if manifest.version.trim().is_empty() {
        manifest.version = preview_meta
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
    }
    manifest.installed = installed.clone();

    let dest = mgr().packs_dir().join(&pack_id);
    if dest.exists() {
        move_to_trash(mgr(), &dest)?;
    }
    fs::create_dir_all(&dest)?;
    fs::write(
        dest.join("pack.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;

    let _ = fs::remove_dir_all(&staging);

    for w in warnings {
        println!("[PLUGINS] pack install warning: {}", w);
    }
    // Start MCP sessions for connectors that are enabled both in their
    // own config and by the pack master switch.
    if manifest.enabled {
        for mid in &installed.mcp {
            if let Some(c) = host
                .mcp
                .get_connectors()
                .await
                .into_iter()
                .find(|c| c.id == *mid && c.enabled)
            {
                if let Err(e) = crate::mcp::runtime::start(&c, true).await {
                    println!(
                        "[PLUGINS] pack '{}' MCP connector '{}' failed to start: {}",
                        pack_id, mid, e
                    );
                }
            }
        }
    }
    crate::plugins::tools::sync_registry(host.llama).await;
    crate::mcp::runtime::sync_registry(host.llama).await;

    Ok(PluginPackInfo {
        id: pack_id,
        name: manifest.name,
        description: manifest.description,
        version: manifest.version,
        author: manifest.author,
        enabled: manifest.enabled,
        skills: installed.skills,
        tools: installed.tools,
        mcp: installed.mcp,
        error: None,
    })
}

/// Remove a pack and everything it installed (skills → trash, tools →
/// trash, MCP connectors removed). User data created afterwards is not
/// touched — only the recorded ids are removed.
pub async fn delete_pack(host: &PackHost<'_>, id: &str) -> Result<()> {
    let dir = mgr().packs_dir().join(id);
    let manifest_path = dir.join("pack.json");
    let manifest: PackManifest = serde_json::from_str(
        &fs::read_to_string(&manifest_path)
            .with_context(|| format!("Cannot read {}", manifest_path.display()))?,
    )?;

    let skills_mgr = SkillManager::global();
    for sid in &manifest.installed.skills {
        skills_mgr.delete_skill(sid).ok();
    }
    if !manifest.installed.skills.is_empty() {
        skills_mgr.invalidate();
    }
    for tid in &manifest.installed.tools {
        let tdir = crate::plugins::tools::tool_dir(tid);
        if tdir.is_dir() {
            move_to_trash(mgr(), &tdir)?;
        }
    }
    for mid in &manifest.installed.mcp {
        crate::mcp::runtime::stop(mid).await;
        host.mcp.remove_connector(mid).await;
    }
    crate::plugins::tools::invalidate_cache();
    move_to_trash(mgr(), &dir)?;
    crate::plugins::tools::sync_registry(host.llama).await;
    crate::mcp::runtime::sync_registry(host.llama).await;
    Ok(())
}

// ------------------------------------------------------------------
// Pack enable/disable — master switch propagated to components
// ------------------------------------------------------------------

fn pack_manifest_path(id: &str) -> PathBuf {
    mgr().packs_dir().join(id).join("pack.json")
}

fn read_pack_manifest(id: &str) -> Result<PackManifest> {
    serde_json::from_str(
        &fs::read_to_string(pack_manifest_path(id))
            .with_context(|| format!("Cannot read pack '{}'", id))?,
    )
    .with_context(|| format!("Invalid pack.json for '{}'", id))
}

fn write_pack_manifest(manifest: &PackManifest) -> Result<()> {
    let path = pack_manifest_path(&manifest.id);
    Ok(fs::write(&path, serde_json::to_string_pretty(manifest)?)?)
}

/// Enable/disable a pack and propagate the state to every component it
/// installed: tools (manifest flag + registry sync), skills (prefs) and
/// MCP connectors. Idempotent — re-applying the same state is a no-op
/// so individual component toggles are not clobbered.
///
/// Returns the number of components whose state was (re)applied.
#[allow(dead_code)] // pack-level toggle API — wired to the UI later
pub async fn set_enabled(host: &PackHost<'_>, id: &str, enabled: bool) -> Result<usize> {
    let mut manifest = read_pack_manifest(id)?;
    if manifest.enabled == enabled {
        return Ok(0);
    }
    manifest.enabled = enabled;
    write_pack_manifest(&manifest)?;

    let mut touched = 0usize;
    for tid in &manifest.installed.tools {
        if crate::plugins::tools::tool_dir(tid).join("tool.json").is_file() {
            crate::plugins::tools::set_enabled(tid, enabled)?;
            touched += 1;
        }
    }
    if !manifest.installed.skills.is_empty() {
        let skills_mgr = SkillManager::global();
        for sid in &manifest.installed.skills {
            if skills_mgr.set_enabled(host.db, sid, enabled).is_ok() {
                touched += 1;
            }
        }
        skills_mgr.invalidate();
    }
    for mid in &manifest.installed.mcp {
        host.mcp.set_enabled(mid, enabled).await;
        // Drive the MCP runtime: disable kills the session, enable
        // restarts it (failures logged, never fatal to the pack op).
        if enabled {
            if let Some(c) = host
                .mcp
                .get_connectors()
                .await
                .into_iter()
                .find(|c| c.id == *mid)
            {
                if let Err(e) = crate::mcp::runtime::start(&c, true).await {
                    crate::logging::log_error_backend(&format!(
                        "MCP connector '{}' (pack '{}') failed to start: {}",
                        mid, id, e
                    ));
                }
            }
        } else {
            crate::mcp::runtime::stop(mid).await;
        }
        touched += 1;
    }
    crate::plugins::tools::invalidate_cache();
    crate::plugins::tools::sync_registry(host.llama).await;
    crate::mcp::runtime::sync_registry(host.llama).await;
    Ok(touched)
}

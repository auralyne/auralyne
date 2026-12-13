//! Scripted plugin tools: `tool.json` manifests + shell commands executed
//! inside the workspace. See `plugins/mod.rs` for the storage layout and
//! the argument-passing contract (`AURALYNE_TOOL_ARGS` env var).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::*;
use crate::core::{AppState, Database, LlamaClient, ToolDefinition};

fn default_true() -> bool {
    true
}

fn default_timeout_ms() -> u64 {
    30_000
}

/// `tool.json` manifest inside a tool plugin directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolManifest {
    /// snake_case id — also the model-facing tool name. Defaults to the
    /// directory name when omitted.
    #[serde(default)]
    pub id: String,
    /// Human-readable display name.
    #[serde(default)]
    pub name: String,
    /// What the tool does — sent to the model as the tool description.
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// When true the tool is classified Read and stays available in Ask
    /// mode. Default false → Code mode only (like run_command).
    #[serde(default)]
    pub ask_safe: bool,
    /// Execution timeout in milliseconds (clamped to 1s–300s).
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    /// JSON Schema for the tool arguments (`parameters` in OpenAI format).
    #[serde(default)]
    pub parameters: serde_json::Value,
    /// Shell command template. `{tool_dir}` and `{project_dir}` are
    /// expanded to quoted absolute paths. Arguments are passed via the
    /// `AURALYNE_TOOL_ARGS` environment variable (compact JSON).
    pub command: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginToolInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub enabled: bool,
    pub ask_safe: bool,
    pub timeout_ms: u64,
    pub command: String,
    pub file_count: usize,
    pub size_bytes: u64,
    /// Non-fatal load problem (e.g. unreadable manifest) — tool is skipped.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolCandidate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub command: String,
    pub ask_safe: bool,
    pub file_count: usize,
    pub size_bytes: u64,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolImportPreview {
    pub token: String,
    pub candidates: Vec<ToolCandidate>,
}

// ------------------------------------------------------------------
// Listing / manifests
// ------------------------------------------------------------------

fn mgr() -> &'static PluginManager {
    PluginManager::global()
}

pub(crate) fn tool_dir(id: &str) -> PathBuf {
    mgr().tools_dir().join(id)
}

pub fn load_manifest(dir: &Path) -> Result<ToolManifest> {
    let path = dir.join("tool.json");
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("Cannot read {}", path.display()))?;
    let mut m: ToolManifest =
        serde_json::from_str(&raw).with_context(|| format!("Invalid tool.json in {:?}", dir))?;
    if m.id.trim().is_empty() {
        m.id = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
    }
    m.id = slugify_tool_id(&m.id).unwrap_or_else(|| m.id.to_lowercase());
    Ok(m)
}

/// `^[a-z][a-z0-9_]{1,47}$` — model-facing tool names must be snake_case.
pub fn valid_tool_id(id: &str) -> bool {
    id.len() >= 2
        && id.len() <= 48
        && id.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
        && id.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut size = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(read) = fs::read_dir(&d) {
            for item in read.flatten() {
                let name = item.file_name();
                if name.to_string_lossy().starts_with('.') {
                    continue;
                }
                let p = item.path();
                if let Ok(ft) = item.file_type() {
                    if ft.is_dir() {
                        stack.push(p);
                    } else if ft.is_file() {
                        files += 1;
                        size += item.metadata().map(|m| m.len()).unwrap_or(0);
                    }
                }
            }
        }
    }
    (files, size)
}

/// All tool plugins on disk. Entries with broken manifests are still
/// listed (with `error` set) so the UI can show them.
pub fn list_tools() -> Vec<PluginToolInfo> {
    let mut out = Vec::new();
    let read = match fs::read_dir(mgr().tools_dir()) {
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
        match load_manifest(&dir) {
            Ok(m) => {
                let (file_count, size_bytes) = dir_stats(&dir);
                out.push(PluginToolInfo {
                    id: m.id.clone(),
                    name: if m.name.is_empty() { m.id.clone() } else { m.name },
                    description: m.description,
                    version: m.version,
                    author: m.author,
                    enabled: m.enabled,
                    ask_safe: m.ask_safe,
                    timeout_ms: m.timeout_ms,
                    command: m.command,
                    file_count,
                    size_bytes,
                    error: None,
                });
            }
            Err(e) => {
                out.push(PluginToolInfo {
                    id,
                    name: String::new(),
                    description: String::new(),
                    version: String::new(),
                    author: String::new(),
                    enabled: false,
                    ask_safe: false,
                    timeout_ms: default_timeout_ms(),
                    command: String::new(),
                    file_count: 0,
                    size_bytes: 0,
                    error: Some(e.to_string()),
                });
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Flip `enabled` inside a tool's manifest.
pub fn set_enabled(id: &str, enabled: bool) -> Result<()> {
    let dir = tool_dir(id);
    let manifest_path = dir.join("tool.json");
    let mut raw: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&manifest_path)
            .with_context(|| format!("Cannot read {}", manifest_path.display()))?,
    )?;
    raw["enabled"] = serde_json::Value::Bool(enabled);
    fs::write(&manifest_path, serde_json::to_string_pretty(&raw)?)?;
    invalidate_cache();
    Ok(())
}

/// Move a tool plugin to `.trash/`.
pub fn delete_tool(id: &str) -> Result<()> {
    let dir = tool_dir(id);
    if !dir.is_dir() {
        bail!("Tool not found: {}", id);
    }
    move_to_trash(mgr(), &dir)?;
    invalidate_cache();
    Ok(())
}

// ------------------------------------------------------------------
// Import: preview → staged install
// ------------------------------------------------------------------

/// Directories inside `src` that contain a `tool.json` (case-insensitive
/// on the file name, exact dir). The staged source root itself counts
/// when it holds a tool.json — a zip may contain a bare tool folder.
fn find_tool_dirs(src: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let has_manifest = |d: &Path| {
        fs::read_dir(d).map(|r| {
            r.flatten().any(|i| {
                i.file_name().to_string_lossy().eq_ignore_ascii_case("tool.json")
                    && i.path().is_file()
            })
        }).unwrap_or(false)
    };
    if has_manifest(src) {
        dirs.push(src.to_path_buf());
        return dirs;
    }
    if let Ok(read) = fs::read_dir(src) {
        for item in read.flatten() {
            let p = item.path();
            if p.is_dir() && !item.file_name().to_string_lossy().starts_with('.') && has_manifest(&p) {
                dirs.push(p);
            }
        }
    }
    dirs.sort();
    dirs
}

/// Preview a tool import source (folder or zip). Stages the files under
/// `.staging/<token>/src` — `install_tool_staged` commits them.
pub fn preview_tool_source(path: &str) -> Result<ToolImportPreview> {
    let files = load_source_files(path)?;
    let token = uuid::Uuid::new_v4().to_string();
    let src = stage_files(&token, &files)?;

    let mut candidates = Vec::new();
    for dir in find_tool_dirs(&src) {
        candidates.push(analyze_tool_dir(&dir));
    }
    if candidates.is_empty() {
        let _ = fs::remove_dir_all(mgr().staging_dir().join(&token));
        bail!("No tool.json found — a tool plugin needs a tool.json manifest");
    }
    Ok(ToolImportPreview { token, candidates })
}

fn analyze_tool_dir(dir: &Path) -> ToolCandidate {
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let (file_count, size_bytes) = dir_stats(dir);
    let manifest = match load_manifest(dir) {
        Ok(m) => m,
        Err(e) => {
            return ToolCandidate {
                id: dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                name: String::new(),
                description: String::new(),
                version: String::new(),
                command: String::new(),
                ask_safe: false,
                file_count,
                size_bytes,
                warnings,
                errors: vec![e.to_string()],
            };
        }
    };
    if manifest.command.trim().is_empty() {
        errors.push("tool.json: 'command' is required".to_string());
    }
    let id = if manifest.id.is_empty() {
        dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    } else {
        manifest.id.clone()
    };
    if !valid_tool_id(&id) {
        errors.push(format!(
            "tool id '{}' must be snake_case (a-z, 0-9, _), 2-48 chars",
            id
        ));
    }
    if manifest.parameters.is_null() {
        warnings.push("No 'parameters' JSON schema — the model gets an empty object".to_string());
    }
    if !manifest.description.trim().is_empty() && manifest.description.len() > 1024 {
        warnings.push("Description is very long (>1KB) — it costs context tokens".to_string());
    }
    ToolCandidate {
        id: id.clone(),
        name: if manifest.name.is_empty() { id } else { manifest.name },
        description: manifest.description,
        version: manifest.version,
        command: manifest.command,
        ask_safe: manifest.ask_safe,
        file_count,
        size_bytes,
        warnings,
        errors,
    }
}

/// Install every tool found under a staged preview. `taken` contains
/// ids already used by installed tools AND built-in tool names —
/// collisions are rejected unless `overwrite` is set.
pub fn install_tool_staged(
    token: &str,
    overwrite: bool,
    taken: &HashSet<String>,
) -> Result<Vec<String>> {
    let staging = mgr().staging_dir().join(token);
    let src = staging.join("src");
    if !src.is_dir() {
        bail!("Import session not found or already installed: {}", token);
    }
    let mut installed = Vec::new();
    for dir in find_tool_dirs(&src) {
        let candidate = analyze_tool_dir(&dir);
        if !candidate.errors.is_empty() {
            bail!("Cannot install '{}': {}", candidate.id, candidate.errors.join("; "));
        }
        let id = install_tool_dir(&dir, overwrite, taken)?;
        installed.push(id);
    }
    let _ = fs::remove_dir_all(&staging);
    invalidate_cache();
    Ok(installed)
}

/// Copy a tool directory into `tools/<id>/`. Returns the installed id.
pub fn install_tool_dir(
    src_dir: &Path,
    overwrite: bool,
    taken: &HashSet<String>,
) -> Result<String> {
    let manifest = load_manifest(src_dir)?;
    let id = if manifest.id.is_empty() {
        src_dir
            .file_name()
            .map(|n| slugify_tool_id(&n.to_string_lossy()))
            .flatten()
            .unwrap_or_default()
    } else {
        manifest.id.clone()
    };
    if !valid_tool_id(&id) {
        bail!("Invalid tool id '{}' — must be snake_case (a-z, 0-9, _)", id);
    }
    if taken.contains(&id) && !overwrite {
        bail!("Tool '{}' already exists — confirm overwrite to replace it", id);
    }
    let dest = tool_dir(&id);
    if dest.exists() {
        if !overwrite {
            bail!("Tool '{}' already exists", id);
        }
        move_to_trash(mgr(), &dest)?;
    }
    copy_tree(src_dir, &dest)?;
    invalidate_cache();
    Ok(id)
}

/// Discard a staged tool import.
pub fn discard_tool_staged(token: &str) -> Result<()> {
    let staging = mgr().staging_dir().join(token);
    if staging.is_dir() {
        fs::remove_dir_all(&staging)?;
    }
    Ok(())
}

// ------------------------------------------------------------------
// Model-facing registration
// ------------------------------------------------------------------

/// ToolDefinitions for every enabled, valid tool plugin.
pub fn tool_definitions() -> Vec<ToolDefinition> {
    let mut defs = Vec::new();
    for info in list_tools() {
        if info.error.is_some() || !info.enabled || !valid_tool_id(&info.id) {
            continue;
        }
        let manifest = match load_manifest(&tool_dir(&info.id)) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let parameters = if manifest.parameters.is_object() {
            manifest.parameters.clone()
        } else {
            serde_json::json!({"type": "object", "properties": {}})
        };
        let description = if manifest.description.trim().is_empty() {
            format!("Custom tool: {}", info.name)
        } else {
            manifest.description.clone()
        };
        defs.push(ToolDefinition {
            name: info.id.clone(),
            description,
            parameters,
        });
    }
    defs
}

/// Names of all installed tool plugins (enabled or not) — used by
/// `sync_registry` to drop stale registrations.
pub fn installed_tool_ids() -> HashSet<String> {
    list_tools()
        .into_iter()
        .map(|t| t.id)
        .collect()
}

static REGISTERED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn registered_set() -> &'static Mutex<HashSet<String>> {
    REGISTERED.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Drop every plugin tool currently in `registered`, then register the
/// enabled ones that do not collide with a built-in tool name.
pub async fn sync_registry(llama: &Arc<tokio::sync::Mutex<LlamaClient>>) {
    let stale: Vec<String> = {
        let mut reg = registered_set().lock().unwrap();
        reg.drain().collect()
    };
    let client = llama.lock().await;
    for name in &stale {
        client.remove_tool(name);
    }
    let existing: HashSet<String> = client
        .get_tools()
        .iter()
        .map(|t| t.name.clone())
        .collect();
    let mut reg = registered_set().lock().unwrap();
    for def in tool_definitions() {
        if existing.contains(&def.name) {
            println!(
                "[PLUGINS] Skipping tool '{}': name already registered",
                def.name
            );
            continue;
        }
        client.register_tool(def.clone());
        reg.insert(def.name.clone());
    }
}

/// Convenience wrapper for callers holding an `AppState`.
pub async fn sync_registry_for_state(state: &AppState) {
    sync_registry(&state.llama).await;
}

// ------------------------------------------------------------------
// Ask-mode classification
// ------------------------------------------------------------------

static ASK_SAFE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();

/// Called after any tool install/delete/toggle so cached classifications
/// and listings are refreshed.
pub fn invalidate_cache() {
    if let Some(m) = ASK_SAFE.get() {
        m.lock().unwrap().clear();
    }
}

/// True when `name` is an installed, enabled tool plugin flagged
/// `ask_safe` — the model may then use it in Ask mode (Read category).
pub fn is_ask_safe_plugin(name: &str) -> bool {
    if !valid_tool_id(name) {
        return false;
    }
    let cache = ASK_SAFE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = cache.lock().unwrap();
    if let Some(v) = map.get(name) {
        return *v;
    }
    let v = load_manifest(&tool_dir(name))
        .map(|m| m.enabled && m.ask_safe)
        .unwrap_or(false);
    map.insert(name.to_string(), v);
    v
}

// ------------------------------------------------------------------
// Execution
// ------------------------------------------------------------------

/// Run a plugin tool. Returns `None` when `tool_name` is not an
/// installed tool plugin (caller falls through to the unknown-tool
/// error). Otherwise `Some(result)`.
pub async fn maybe_execute(
    db: &Database,
    conv_id: i64,
    tool_name: &str,
    args: &serde_json::Value,
) -> Option<Result<String>> {
    if !valid_tool_id(tool_name) {
        return None;
    }
    let dir = tool_dir(tool_name);
    let manifest_path = dir.join("tool.json");
    if !manifest_path.is_file() {
        return None;
    }
    let manifest = match load_manifest(&dir) {
        Ok(m) => m,
        Err(e) => return Some(Err(e.context("Cannot load tool manifest"))),
    };
    if !manifest.enabled {
        return Some(Err(anyhow::anyhow!(
            "Tool '{}' is disabled — enable it in the marketplace plugins page",
            tool_name
        )));
    }
    if manifest.command.trim().is_empty() {
        return Some(Err(anyhow::anyhow!(
            "Tool '{}' has no 'command' in tool.json",
            tool_name
        )));
    }

    // Tools run inside the conversation's workspace, like run_command.
    let project_arg = args.get("project").and_then(|v| v.as_str());
    let project = match crate::edit_engine::resolve_project(db, conv_id, project_arg) {
        Ok(p) => p,
        Err(e) => {
            return Some(Err(anyhow::anyhow!(
                "Plugin tool requires a workspace: {}",
                e
            )))
        }
    };

    let quote = |p: &Path| -> Result<String> {
        let s = p.display().to_string();
        if s.contains('"') {
            bail!("Path contains a double quote: {}", s);
        }
        Ok(format!("\"{}\"", s))
    };
    let tool_dir_q = match quote(&dir.canonicalize().unwrap_or_else(|_| dir.clone())) {
        Ok(q) => q,
        Err(e) => return Some(Err(e)),
    };
    let project_root = std::path::PathBuf::from(&project.root_path);
    let project_q = match quote(&project_root) {
        Ok(q) => q,
        Err(e) => return Some(Err(e)),
    };
    let command = manifest
        .command
        .replace("{tool_dir}", &tool_dir_q)
        .replace("{project_dir}", &project_q);

    // Same central permission gate as run_command.
    if let Err(e) = crate::permissions::authorize_command(db, conv_id, &command, "").await {
        return Some(Err(anyhow::anyhow!(e)));
    }

    let env = vec![
        ("AURALYNE_TOOL_ARGS".to_string(), args.to_string()),
        ("AURALYNE_TOOL_DIR".to_string(), dir.display().to_string()),
        ("AURALYNE_PROJECT_DIR".to_string(), project.root_path.clone()),
    ];
    let timeout_secs = (manifest.timeout_ms / 1000).clamp(1, 300);
    let out = crate::core::run_shell_command_env(&command, &project_root, timeout_secs, &env).await;
    Some(out.map_err(|e| anyhow::anyhow!(e)))
}

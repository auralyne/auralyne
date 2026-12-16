//! Per-group enable/disable preferences for builtin tools, exposed by the
//! composer's "Tools" sheet. Persisted as JSON in the app data dir so no
//! schema migration is needed. MCP connectors are NOT handled here — they
//! already have `enabled` on the connector itself.
//!
//! Filtering happens in two places:
//! - `LlamaClient::get_filtered_tools` keeps disabled groups out of the
//!   request payload (the model never sees them).
//! - `ToolExecutor::execute_by_name` rejects direct calls so a hallucinated
//!   or stale tool name cannot bypass the toggle.

use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// (group id, tool names). Every builtin tool must appear in exactly one
/// group; tools absent from all groups (plugin tools, mcp__*) are always
/// allowed — MCP exposure is governed by the connector's own `enabled` flag.
pub const TOOL_GROUPS: &[(&str, &[&str])] = &[
    (
        "files_read",
        &[
            "list_files",
            "read_file",
            "search_in_files",
            "find_files",
            "outline_file",
            "list_file_versions",
            "list_deleted_files",
            "read_workspace_file",
        ],
    ),
    (
        "files_write",
        &[
            "write_file",
            "edit_file",
            "create_directory",
            "delete_path",
            "restore_file_version",
            "restore_deleted_file",
        ],
    ),
    ("terminal", &["run_command", "run_tests"]),
    ("web", &["internet_search", "open_webpage", "http_request"]),
    (
        "memory",
        &[
            "list_project_chats",
            "search_project_chats",
            "get_project_chat_summary",
            "read_project_chat",
            "get_project_memory",
            "update_project_memory",
            "search_project_knowledge",
        ],
    ),
    ("paste", &["read_paste", "get_paste_info", "search_paste"]),
    (
        "skills",
        &[
            "list_skills",
            "search_skills",
            "get_skill_info",
            "read_skill",
            "list_subskills",
            "read_subskill",
        ],
    ),
    ("mcp", &["search_mcp", "describe_mcp", "call_mcp_tool"]),
    ("system", &["get_system_info", "about_auralyne", "ask_user"]),
];

/// Groups that can never be disabled: project memory and basic system
/// info are core assistant capabilities, not optional tools.
pub const ALWAYS_ENABLED: &[&str] = &["memory", "system"];

fn is_locked(group: &str) -> bool {
    ALWAYS_ENABLED.contains(&group)
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolGroupInfo {
    pub id: String,
    pub enabled: bool,
    pub tools: Vec<String>,
}

fn prefs_path() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    crate::bootstrap::resolve_app_data_dir(&cwd).join("tool_prefs.json")
}

fn disabled_set() -> &'static Mutex<HashSet<String>> {
    static SET: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SET.get_or_init(|| {
        let mut set = HashSet::new();
        if let Ok(raw) = std::fs::read_to_string(prefs_path()) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(arr) = v.get("disabled").and_then(|d| d.as_array()) {
                    for item in arr.iter().filter_map(|x| x.as_str()) {
                        if TOOL_GROUPS.iter().any(|(id, _)| *id == item) && !is_locked(item) {
                            set.insert(item.to_string());
                        }
                    }
                }
            }
        }
        Mutex::new(set)
    })
}

fn save(set: &HashSet<String>) -> std::io::Result<()> {
    let path = prefs_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut ids: Vec<&str> = set.iter().map(|s| s.as_str()).collect();
    ids.sort();
    let json = serde_json::json!({ "disabled": ids });
    std::fs::write(path, serde_json::to_string_pretty(&json).unwrap_or_default())
}

/// Group id for a builtin tool name, if it belongs to a known group.
pub fn group_for_tool(tool_name: &str) -> Option<&'static str> {
    TOOL_GROUPS
        .iter()
        .find(|(_, tools)| tools.contains(&tool_name))
        .map(|(id, _)| *id)
}

/// True when the tool may be used at inference time. Tools outside every
/// group (plugin tools, mcp__*) are always allowed.
pub fn is_tool_enabled(tool_name: &str) -> bool {
    match group_for_tool(tool_name) {
        Some(group) => {
            is_locked(group)
                || !disabled_set()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains(group)
        }
        None => true,
    }
}

pub fn set_group_enabled(group: &str, enabled: bool) -> Result<(), String> {
    if !TOOL_GROUPS.iter().any(|(id, _)| *id == group) {
        return Err(format!("Unknown tool group '{}'", group));
    }
    let mut set = disabled_set().lock().unwrap_or_else(|e| e.into_inner());
    if enabled || is_locked(group) {
        // Locked groups ignore disable requests — they stay enabled.
        set.remove(group);
    } else {
        set.insert(group.to_string());
    }
    save(&set).map_err(|e| format!("Failed to save tool preferences: {}", e))
}

pub fn groups_info() -> Vec<ToolGroupInfo> {
    let disabled = disabled_set().lock().unwrap_or_else(|e| e.into_inner());
    TOOL_GROUPS
        .iter()
        .map(|(id, tools)| ToolGroupInfo {
            id: id.to_string(),
            enabled: is_locked(id) || !disabled.contains(*id),
            tools: tools.iter().map(|s| s.to_string()).collect(),
        })
        .collect()
}

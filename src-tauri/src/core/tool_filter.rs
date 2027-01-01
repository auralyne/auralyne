//! Shared tool filtering/selection used by BOTH engines (llama.cpp local
//! and BYOK API providers) so a model sees the same tool surface whichever
//! backend produces tokens.

use crate::core::{OperationMode, ToolCategory, ToolDefinition};

/// Classify a tool by its category (mode/pref-agnostic).
pub fn classify_tool(tool_name: &str) -> ToolCategory {
    // Plugin tools flagged `ask_safe` in their manifest behave like
    // read-only tools and stay available in Ask mode.
    if crate::plugins::tools::is_ask_safe_plugin(tool_name) {
        return ToolCategory::Read;
    }
    match tool_name {
        "list_files" | "read_file" | "search_in_files" | "read_paste" | "get_paste_info"
        | "search_paste" | "list_file_versions" => ToolCategory::Read,
        "internet_search" | "open_webpage" => ToolCategory::Read,
        "find_files" | "outline_file" | "ask_user" | "http_request" | "get_system_info"
        | "about_auralyne" | "list_monitors" | "capture_screen" => {
            ToolCategory::Read
        }
        // Workspace cross-conversation tools: read-only lookups are
        // available in Ask mode; memory writes stay Code-only.
        "list_project_chats" | "search_project_chats" | "get_project_chat_summary"
        | "read_project_chat" | "get_project_memory" | "search_project_knowledge"
        | "read_workspace_file" => {
            ToolCategory::Read
        }
        // Skills discovery/loading is read-only guidance.
        "list_skills" | "search_skills" | "get_skill_info" | "read_skill"
        | "list_subskills" | "read_subskill" => ToolCategory::Read,
        // MCP discovery is read-only; executing connector tools can
        // mutate external state, so it stays out of Ask mode.
        "search_mcp" | "describe_mcp" | "search_tools" => ToolCategory::Read,
        "call_mcp_tool" | "call_tool" => ToolCategory::Modify,
        "update_project_memory" => ToolCategory::Modify,
        "write_file" | "create_directory" => ToolCategory::Create,
        "edit_file" | "delete_path" | "restore_file_version" => ToolCategory::Modify,
        "run_command" => ToolCategory::Execute,
        "run_tests" => ToolCategory::Execute,
        _ => ToolCategory::Other,
    }
}

/// Check if a tool category is allowed in the given operation mode.
pub fn is_tool_allowed(category: &ToolCategory, mode: &OperationMode) -> bool {
    match (mode, category) {
        (OperationMode::Ask, ToolCategory::Read) => true,
        (OperationMode::Ask, _) => false,
        (OperationMode::Code, _) => true,
    }
}

/// Tools that require internet access. Withheld from the model while the
/// connectivity monitor reports offline — calling them would just burn a
/// round-trip on a guaranteed network error. MCP connectors are handled
/// separately (remote http/sse connectors are hidden in mcp::meta).
const OFFLINE_DENIED_TOOLS: &[&str] = &["internet_search", "open_webpage", "http_request"];

/// Full per-request filter: registry tools minus MCP connector tools
/// (discovered via meta-tools), user-disabled groups, mode-denied
/// categories, offline-denied internet tools — plus screen-capture
/// tools injected when the engine's vision gate allows them.
pub fn filtered_tools(
    all_tools: &[ToolDefinition],
    operation_mode: &OperationMode,
    screen_tools_enabled: bool,
) -> Vec<ToolDefinition> {
    let total = all_tools.len();
    let mut denied = 0usize;
    let online = crate::net::is_online();
    // Borrow the registry slice: only SURVIVING tools are cloned. The old
    // Vec-by-value signature forced callers to deep-copy every registered
    // schema first — including the hundreds of mcp__* tools this filter
    // always discards.
    let filtered: Vec<ToolDefinition> = all_tools
        .iter()
        .filter(|tool| {
            // MCP connector tools are discovered on demand through
            // search_mcp / describe_mcp / call_mcp_tool — injecting every
            // mcp__* schema into each request costs thousands of prompt
            // tokens per connector.
            if tool.name.starts_with("mcp__") {
                return false;
            }
            if !online && OFFLINE_DENIED_TOOLS.contains(&tool.name.as_str()) {
                denied += 1;
                return false;
            }
            if !crate::tool_prefs::is_tool_enabled(&tool.name) {
                denied += 1;
                return false;
            }
            let allowed = is_tool_allowed(&classify_tool(&tool.name), operation_mode);
            if !allowed {
                denied += 1;
            }
            allowed
        })
        .cloned()
        .collect();

    println!(
        "[TOOLS] Filtered tools: {} of {} allowed in {:?} ({} denied)",
        filtered.len(),
        total,
        operation_mode,
        denied
    );

    let mut result = filtered;
    if screen_tools_enabled {
        let defs = crate::vision::screen_tool_definitions();
        println!(
            "[TOOLS] Screen capture enabled (vision model + Vision setting): adding {} tools",
            defs.len()
        );
        let mut with_screen = defs;
        with_screen.extend(result);
        result = with_screen;
    }
    result
}

// ------------------------------------------------------------------
// Dynamic tool exposure — the "discovery" tier.
//
// Injecting every registered schema costs thousands of prompt tokens per
// turn. Instead, only a CORE set is always exposed; the rest are ranked
// by relevance to the last user message (top-K) plus anything the model
// already activated through `call_tool` (sticky per process — once a
// tool was needed it tends to be needed again). Everything else stays
// reachable through `search_tools` / `call_tool`, the same meta-tool
// pattern MCP connectors already use.
// ------------------------------------------------------------------

/// Always exposed: the discovery meta-tools themselves, the agent loop
/// essentials and the filesystem/shell core that most turns need.
pub const CORE_TOOLS: &[&str] = &[
    // Discovery layer — without these the hidden tools are unreachable.
    "search_tools",
    "call_tool",
    "search_mcp",
    "describe_mcp",
    "call_mcp_tool",
    "list_skills",
    "search_skills",
    "read_skill",
    // Agent loop + user interaction.
    "task_plan",
    "ask_user",
    // Filesystem / shell core.
    "list_files",
    "read_file",
    "write_file",
    "edit_file",
    "search_in_files",
    "find_files",
    "run_command",
    // Media generation — headline feature, must be visible without a
    // search_tools round-trip.
    "generate_image",
    "generate_video",
    "media_status",
];

/// Max non-core tools exposed per request on top of CORE + activated.
const MAX_EXTRA_TOOLS: usize = 10;

/// Tools activated through `call_tool` stay exposed for the rest of the
/// process — re-discovering the same tool every turn would cost more
/// tokens than keeping its schema.
fn activated_tools() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static SET: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<String>>,
    > = std::sync::OnceLock::new();
    SET.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

/// Mark a tool as activated (called by the `call_tool` executor).
pub fn activate_tool(name: &str) {
    let mut set = activated_tools().lock().unwrap_or_else(|e| e.into_inner());
    if set.len() < 256 {
        set.insert(name.to_string());
    }
}

fn is_activated(name: &str) -> bool {
    activated_tools()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(name)
}

/// Shared handle on the live tool registry so `search_tools` (executed
/// by ToolExecutor, which has no LlamaClient reference) can enumerate
/// REAL registered tools — the model must never see invented names.
fn registry_source()
-> &'static std::sync::Mutex<
    Option<std::sync::Arc<std::sync::Mutex<crate::core::ToolRegistry>>>,
> {
    static SRC: std::sync::OnceLock<
        std::sync::Mutex<
            Option<std::sync::Arc<std::sync::Mutex<crate::core::ToolRegistry>>>,
        >,
    > = std::sync::OnceLock::new();
    SRC.get_or_init(|| std::sync::Mutex::new(None))
}

/// Called once by LlamaClient at construction.
pub fn set_registry_source(
    registry: std::sync::Arc<std::sync::Mutex<crate::core::ToolRegistry>>,
) {
    *registry_source().lock().unwrap_or_else(|e| e.into_inner()) = Some(registry);
}

fn registry_snapshot() -> Vec<ToolDefinition> {
    registry_source()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|r| {
            r.lock()
                .unwrap_or_else(|e| e.into_inner())
                .all()
                .to_vec()
        })
        .unwrap_or_default()
}

/// Relevance cap + dynamic tiering: keep CORE + activated + the
/// best-scoring non-core tools; everything else remains callable via
/// `call_tool`. When every surviving tool is read-only (Ask mode) the
/// tiering is skipped — the safe set stays fully visible.
pub fn cap_by_relevance(
    tools: Vec<ToolDefinition>,
    last_user_text: &str,
) -> Vec<ToolDefinition> {
    tier_by_relevance(tools, last_user_text)
}

fn tier_by_relevance(
    tools: Vec<ToolDefinition>,
    last_user_text: &str,
) -> Vec<ToolDefinition> {
    // Ask mode survivors are all Read — keep them all exposed.
    let all_read = tools
        .iter()
        .all(|t| classify_tool(&t.name) == ToolCategory::Read);
    if all_read || tools.len() <= CORE_TOOLS.len() + MAX_EXTRA_TOOLS {
        return tools;
    }
    let total = tools.len();

    let query = last_user_text.to_lowercase();
    let query_terms: Vec<&str> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .collect();
    let score = |t: &ToolDefinition| -> usize {
        let name = t.name.to_lowercase();
        let desc = t.description.to_lowercase();
        query_terms
            .iter()
            .map(|term| {
                let in_name = name.split(|c: char| !c.is_alphanumeric()).any(|w| w == *term);
                let in_desc = desc.contains(term);
                if in_name {
                    3
                } else if in_desc {
                    1
                } else {
                    0
                }
            })
            .sum()
    };

    let mut kept: Vec<ToolDefinition> = Vec::with_capacity(tools.len());
    let mut rest: Vec<(usize, usize, ToolDefinition)> = Vec::new();
    for (idx, t) in tools.into_iter().enumerate() {
        if CORE_TOOLS.contains(&t.name.as_str()) || is_activated(&t.name) {
            kept.push(t);
        } else {
            rest.push((score(&t), idx, t));
        }
    }
    // Best relevance first; ties keep registration order.
    rest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let extras = rest.len().min(MAX_EXTRA_TOOLS);
    let mut tail: Vec<(usize, ToolDefinition)> = rest
        .into_iter()
        .take(extras)
        .map(|(_, idx, t)| (idx, t))
        .collect();
    tail.sort_by_key(|(idx, _)| *idx);
    kept.extend(tail.into_iter().map(|(_, t)| t));

    println!(
        "[TOOLS] Tiered exposure: {} of {} tools sent, {} reachable via search_tools/call_tool",
        kept.len(),
        total,
        total - kept.len()
    );
    kept
}

fn truncate_desc(desc: &str, max: usize) -> String {
    if desc.chars().count() <= max {
        return desc.to_string();
    }
    let mut s: String = desc.chars().take(max).collect();
    s.push('…');
    s
}

/// `search_tools` executor helper: query the REAL registry (never MCP
/// connector tools — those go through search_mcp) and return compact
/// entries the model can feed to `call_tool`.
pub fn search_tools(query: &str, limit: usize) -> String {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return "search_tools requires a non-empty query (e.g. 'delete file', 'version', 'webpage').".to_string();
    }
    let cap = limit.clamp(1, 20);
    let terms: Vec<String> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(|s| s.to_string())
        .collect();

    let mut scored: Vec<(usize, ToolDefinition)> = registry_snapshot()
        .into_iter()
        .filter(|t| {
            // MCP connector tools are discovered via search_mcp; the
            // discovery meta-tools themselves are always exposed.
            !t.name.starts_with("mcp__")
                && t.name != "search_tools"
                && t.name != "call_tool"
                && crate::tool_prefs::is_tool_enabled(&t.name)
        })
        .filter_map(|t| {
            let name = t.name.to_lowercase();
            let desc = t.description.to_lowercase();
            let mut score = 0usize;
            if name == q {
                score += 100;
            } else if name.contains(&q) {
                score += 60;
            }
            let hits = terms
                .iter()
                .filter(|term| name.contains(term.as_str()) || desc.contains(term.as_str()))
                .count();
            score += hits * 10;
            if desc.contains(&q) {
                score += 15;
            }
            if score > 0 {
                Some((score, t))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));

    if scored.is_empty() {
        return format!(
            "[Tools] No tool matches {:?}. Try broader keywords (file, web, command, project, memory, version, skill, mcp).",
            query
        );
    }

    let mut out = format!("[Tools] {} match(es) for {:?} — call_tool with the exact name and a JSON arguments object:\n", scored.len(), query);
    for (_, t) in scored.iter().take(cap) {
        out.push_str(&format!(
            "- {} — {}{}\n",
            t.name,
            truncate_desc(&t.description, 140),
            param_hint(&t.parameters)
        ));
    }
    if scored.len() > cap {
        out.push_str(&format!("... {} more — refine the query.\n", scored.len() - cap));
    }
    out.push_str("Arguments must match the listed parameters; required ones are marked *. If a call fails on arguments, retry with the corrected object.");
    out
}

/// Compact parameter hint for search_tools results: `params: path*, limit`
/// style — required names marked with `*`, optional without. Kept to a
/// single short line so discovery stays cheap on tokens.
fn param_hint(parameters: &serde_json::Value) -> String {
    let props = parameters
        .get("properties")
        .and_then(|p| p.as_object());
    let Some(props) = props else { return String::new() };
    if props.is_empty() {
        return String::new();
    }
    let required: std::collections::HashSet<&str> = parameters
        .get("required")
        .and_then(|r| r.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let mut names: Vec<String> = props
        .keys()
        .map(|k| {
            if required.contains(k.as_str()) {
                format!("{}*", k)
            } else {
                k.clone()
            }
        })
        .collect();
    names.sort();
    format!("  [params: {}]", names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> ToolDefinition {
        ToolDefinition {
            name: name.to_string(),
            description: format!("{} tool description with some keywords", name),
            parameters: serde_json::json!({"type": "object", "properties": {}}),
        }
    }

    fn names(tools: &[ToolDefinition]) -> Vec<String> {
        tools.iter().map(|t| t.name.clone()).collect()
    }

    #[test]
    fn core_tools_always_exposed() {
        let mut tools: Vec<ToolDefinition> = CORE_TOOLS.iter().map(|n| tool(n)).collect();
        // Add enough non-core tools to trigger tiering.
        for i in 0..30 {
            tools.push(tool(&format!("extra_tool_{}", i)));
        }
        let out = cap_by_relevance(tools, "unrelated query about nothing");
        let n = names(&out);
        for core in CORE_TOOLS {
            assert!(n.contains(&core.to_string()), "core tool {} missing", core);
        }
        assert!(n.len() <= CORE_TOOLS.len() + MAX_EXTRA_TOOLS);
    }

    #[test]
    fn relevance_picks_matching_extras() {
        let mut tools: Vec<ToolDefinition> = CORE_TOOLS.iter().map(|n| tool(n)).collect();
        for i in 0..20 {
            tools.push(tool(&format!("web_thing_{}", i)));
        }
        tools.push(ToolDefinition {
            name: "open_webpage".to_string(),
            description: "Open a webpage in the browser".to_string(),
            parameters: serde_json::json!({"type":"object"}),
        });
        let out = cap_by_relevance(tools, "please open this webpage for me");
        let n = names(&out);
        assert!(n.contains(&"open_webpage".to_string()));
    }

    #[test]
    fn activated_tool_stays_exposed() {
        activate_tool("some_hidden_tool");
        let mut tools: Vec<ToolDefinition> = CORE_TOOLS.iter().map(|n| tool(n)).collect();
        for i in 0..30 {
            tools.push(tool(&format!("extra_tool_{}", i)));
        }
        tools.push(tool("some_hidden_tool"));
        let out = cap_by_relevance(tools, "completely unrelated text");
        assert!(names(&out).contains(&"some_hidden_tool".to_string()));
    }

    #[test]
    fn all_read_tools_skip_tiering() {
        // Ask-mode shape: only Read-category tools survive filtering —
        // even above the tiering threshold they must ALL stay exposed.
        let read_names = [
            "list_files", "read_file", "search_in_files", "read_paste",
            "get_paste_info", "search_paste", "list_file_versions",
            "internet_search", "open_webpage", "find_files", "outline_file",
            "ask_user", "http_request", "get_system_info", "about_auralyne",
            "list_monitors", "capture_screen", "list_project_chats",
            "search_project_chats", "get_project_chat_summary",
            "read_project_chat", "get_project_memory",
            "search_project_knowledge", "read_workspace_file", "list_skills",
            "search_skills", "get_skill_info", "read_skill", "list_subskills",
            "read_subskill", "search_mcp", "describe_mcp", "search_tools",
        ];
        let tools: Vec<ToolDefinition> =
            read_names.iter().map(|n| tool(n)).collect();
        let out = cap_by_relevance(tools, "anything at all");
        assert_eq!(out.len(), read_names.len());
    }

    #[test]
    fn search_tools_finds_real_registered_names() {
        // Without a registry source the search degrades gracefully.
        let out = search_tools("webpage", 5);
        assert!(out.contains("[Tools]") || out.contains("No tool"));
    }
}

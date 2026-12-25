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
        "search_mcp" | "describe_mcp" => ToolCategory::Read,
        "call_mcp_tool" => ToolCategory::Modify,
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

/// Relevance cap: with dozens of MCP connectors the tool list can exceed
/// what fits a request. Rank by overlap with the last user message,
/// keep the best MAX_MODEL_TOOLS in original registration order.
pub fn cap_by_relevance(
    tools: Vec<ToolDefinition>,
    last_user_text: &str,
) -> Vec<ToolDefinition> {
    const MAX_MODEL_TOOLS: usize = 120;
    if tools.len() <= MAX_MODEL_TOOLS {
        return tools;
    }
    let tools_before = tools.len();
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
    let mut scored: Vec<(usize, usize, ToolDefinition)> = tools
        .into_iter()
        .enumerate()
        .map(|(idx, t)| (score(&t), idx, t))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let kept: std::collections::HashSet<usize> = scored
        .iter()
        .take(MAX_MODEL_TOOLS)
        .map(|(_, idx, _)| *idx)
        .collect();
    let mut kept_tools: Vec<(usize, ToolDefinition)> = scored
        .into_iter()
        .filter(|(_, idx, _)| kept.contains(idx))
        .map(|(_, idx, t)| (idx, t))
        .collect();
    kept_tools.sort_by_key(|(idx, _)| *idx);
    let result: Vec<ToolDefinition> = kept_tools.into_iter().map(|(_, t)| t).collect();
    println!(
        "[TOOLS] Relevance filter: {} -> {} tools (query: {:?})",
        tools_before,
        result.len(),
        last_user_text.chars().take(80).collect::<String>()
    );
    result
}

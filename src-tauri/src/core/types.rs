use super::*;

// --- Models ---

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq)]
pub enum OperationMode {
    Ask,
    Code,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum ToolCategory {
    Read,
    Create,
    Modify,
    Delete,
    Execute,
    Other,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Conversation {
    pub id: i64,
    pub title: String,
    pub model: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub tools_enabled: bool,
    /// Projects pinned to this conversation (conversation_projects rows)
    #[serde(default)]
    pub project_count: i64,
    /// Joined files: message attachments + vault paste documents
    #[serde(default)]
    pub file_count: i64,
    /// Workspace this conversation belongs to (NULL = standalone chat)
    #[serde(default)]
    pub workspace_id: Option<i64>,
    /// Number of messages stored in this conversation (0 = empty chat)
    #[serde(default)]
    pub message_count: i64,
    /// Pinned conversations sort first in the sidebar regardless of
    /// recency.
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub root_path: String,
    pub created_at: DateTime<Utc>,
    pub last_accessed_at: DateTime<Utc>,
    pub is_active: bool,
}

/// A workspace groups chats, shared folder projects, custom instructions
/// and persistent memory. Independent from `projects`, which indexes
/// physical folders on disk.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Workspace {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub icon: String,
    pub color: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub archived_at: Option<DateTime<Utc>>,
    /// Model used by chats of this workspace (NULL = per-chat choice).
    #[serde(default)]
    pub default_model: Option<String>,
}

/// A persistent knowledge entry scoped to a workspace. `memory_key`
/// identifies the fact so writes upsert instead of duplicating.
/// `status` separates AI proposals from user-confirmed knowledge.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WorkspaceMemory {
    pub id: i64,
    pub workspace_id: i64,
    pub memory_key: String,
    pub category: String,
    pub content: String,
    pub confidence: String,
    pub source_conversation_id: Option<i64>,
    pub source_message_id: Option<i64>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// An AI-suggested memory awaiting explicit user validation.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WorkspaceMemoryProposal {
    pub id: i64,
    pub workspace_id: i64,
    pub memory_key: Option<String>,
    pub category: String,
    pub content: String,
    pub source_conversation_id: Option<i64>,
    pub source_message_id: Option<i64>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

/// A file attached at workspace level, shared by all its chats.
/// `file_path` points to the original file on disk (not a copy).
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WorkspaceFile {
    pub id: String,
    pub workspace_id: i64,
    pub original_name: String,
    pub file_path: String,
    pub mime_type: Option<String>,
    pub extension: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub created_at: DateTime<Utc>,
}

/// One FTS hit inside a workspace chat search.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WorkspaceSearchHit {
    pub conversation_id: i64,
    pub conversation_title: String,
    pub message_id: i64,
    pub role: String,
    pub snippet: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProjectFile {
    pub id: i64,
    pub project_id: i64,
    pub relative_path: String,
    pub file_name: String,
    pub extension: Option<String>,
    pub size_bytes: Option<i64>,
    pub modified_time: Option<String>,
    pub sha256: Option<String>,
    pub is_excluded: bool,
    pub last_indexed_at: DateTime<Utc>,
}

pub const DEFAULT_CONTEXT_SIZE: i32 = 12000;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UserSettings {
    pub custom_instructions: String,
    pub use_default_instructions: bool,
    pub developer_mode: bool,
    #[serde(default = "default_inference_profile")]
    pub inference_profile: String,
    #[serde(default = "default_context_size")]
    pub default_context_size: i32,
    #[serde(default = "default_paste_threshold")]
    pub paste_threshold: i32,
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub llama_autostart: bool,
    #[serde(default = "default_idle_timeout_minutes")]
    pub llama_idle_timeout_minutes: i32,
    #[serde(default = "default_chat_retention_days")]
    pub chat_retention_days: i32,
    #[serde(default = "default_max_image_dimension")]
    pub max_image_dimension: i32,
    /// When false, llama-server spawns without --mmproj: vision-capable
    /// models run text-only and image attachments are rejected.
    #[serde(default = "default_vision_enabled")]
    pub vision_enabled: bool,
    /// When true and the loaded GGUF ships an MTP/NextN draft
    /// head, llama-server spawns with --spec-type draft-mtp for faster
    /// generation at some extra VRAM cost. Off by default: speculative
    /// decoding trades memory and load time for speed users may not want.
    #[serde(default = "default_mtp_enabled")]
    pub mtp_enabled: bool,
    /// UI/assistant language code ("en", "fr", ...). Empty = auto-detect.
    #[serde(default)]
    pub language: String,
    /// Custom directory hosting all model files (downloads, imports,
    /// detection). Empty = platform default (app-data/models).
    #[serde(default)]
    pub models_dir: String,
}

pub(crate) fn default_chat_retention_days() -> i32 {
    30
}

pub(crate) fn default_idle_timeout_minutes() -> i32 {
    5
}

pub(crate) fn default_inference_profile() -> String {
    "custom".to_string()
}

pub(crate) fn default_context_size() -> i32 {
    DEFAULT_CONTEXT_SIZE
}

pub(crate) fn default_paste_threshold() -> i32 {
    2000
}

pub(crate) fn default_max_image_dimension() -> i32 {
    3200
}

pub(crate) fn default_vision_enabled() -> bool {
    true
}

pub(crate) fn default_mtp_enabled() -> bool {
    // Speculative decoding via the model's embedded MTP/NextN head is
    // lossless (target-verified) and roughly doubles decode speed on
    // supported models — default ON; users can still disable it.
    true
}

pub(crate) fn default_unlimited_max_tokens() -> i32 {
    -1
}

/// Aggregated inference metrics for one model — powers the marketplace
/// "performance" figures (avg tokens per response, speeds, run count).
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ModelMetricsSummary {
    pub model_name: String,
    pub runs: i64,
    pub avg_generated_tokens: f64,
    pub avg_prompt_tokens: f64,
    pub avg_generation_tps: f64,
    pub avg_prompt_tps: f64,
    pub avg_reasoning_tokens: f64,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ModelSettings {
    pub model_name: String,
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: i32,
    pub min_p: f32,
    pub repeat_penalty: f32,
    pub repeat_last_n: i32,
    #[serde(default)]
    pub presence_penalty: f32,
    #[serde(default = "default_unlimited_max_tokens")]
    pub max_tokens: i32,
    pub seed: i32,
    pub context_size: i32,
    pub batch_size: i32,
    pub micro_batch_size: i32,
    pub gpu_layers: i32,
    pub flash_attention: bool,
    pub threads: i32,
    #[serde(default = "default_threads_batch")]
    pub threads_batch: i32,
    #[serde(default = "default_cache_type_k")]
    pub cache_type_k: String,
    #[serde(default = "default_cache_type_v")]
    pub cache_type_v: String,
    pub backend: String,
    pub stop_sequences: Option<String>,
    /// User declined the auto-fit prompt for this model: the Auralyne fit
    /// engine stays off and llama.cpp defaults (--fit, max GPU offload)
    /// apply. Persisted so the choice survives restarts.
    #[serde(default)]
    pub fit_disabled: bool,
    // --- Advanced sampling (sent per-request, no restart needed) ---
    // Defaults mirror llama.cpp's own defaults so an untouched row behaves
    // exactly like before these knobs existed.
    #[serde(default)]
    pub frequency_penalty: f32,
    #[serde(default = "default_one_f32")]
    pub typical_p: f32,
    #[serde(default = "default_one_f32")]
    pub top_n_sigma: f32,
    #[serde(default)]
    pub xtc_probability: f32,
    #[serde(default = "default_xtc_threshold")]
    pub xtc_threshold: f32,
    #[serde(default)]
    pub dynatemp_range: f32,
    #[serde(default = "default_one_f32")]
    pub dynatemp_exponent: f32,
    #[serde(default)]
    pub mirostat: i32,
    #[serde(default = "default_mirostat_tau")]
    pub mirostat_tau: f32,
    #[serde(default = "default_mirostat_eta")]
    pub mirostat_eta: f32,
    #[serde(default = "default_dry_multiplier")]
    pub dry_multiplier: f32,
    #[serde(default = "default_dry_base")]
    pub dry_base: f32,
    #[serde(default = "default_dry_allowed_length")]
    pub dry_allowed_length: i32,
    #[serde(default = "default_dry_penalty_last_n")]
    pub dry_penalty_last_n: i32,
    #[serde(default)]
    pub dry_sequence_breakers: Option<String>,
    #[serde(default)]
    pub ignore_eos: bool,
}

pub(crate) fn default_one_f32() -> f32 {
    1.0
}
pub(crate) fn default_xtc_threshold() -> f32 {
    0.1
}
pub(crate) fn default_mirostat_tau() -> f32 {
    5.0
}
pub(crate) fn default_mirostat_eta() -> f32 {
    0.1
}
pub(crate) fn default_dry_multiplier() -> f32 {
    0.8
}
pub(crate) fn default_dry_base() -> f32 {
    1.75
}
pub(crate) fn default_dry_allowed_length() -> i32 {
    2
}
pub(crate) fn default_dry_penalty_last_n() -> i32 {
    4096
}

pub(crate) fn default_threads_batch() -> i32 {
    -1
}
pub(crate) fn default_cache_type_k() -> String {
    "q8_0".to_string()
}
pub(crate) fn default_cache_type_v() -> String {
    "q8_0".to_string()
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Message {
    pub id: i64,
    pub conversation_id: i64,
    pub role: String,
    pub content: String,
    pub reasoning_content: Option<String>,
    pub tool_call_id: Option<String>,
    #[serde(default)]
    pub rating: Option<i64>,
    pub created_at: DateTime<Utc>,
}

// --- Tool Calling Structures ---

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum ToolCallState {
    Pending,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ToolCall {
    pub id: String,
    pub tool_name: String,
    pub description: String,
    pub arguments: Option<serde_json::Value>,
    pub state: ToolCallState,
    pub result: Option<String>,
    pub error: Option<String>,
    pub conversation_id: i64,
    pub message_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    /// Compact line-diff JSON for file-modifying tools (write_file,
    /// edit_file, restore_file_version): {"added":N,"removed":M,"lines":[...]}.
    #[serde(default)]
    pub diff: Option<String>,
    /// TaskFlow step id this call was assigned to (NULL = outside any plan).
    #[serde(default)]
    pub taskflow_step: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationStats {
    pub generated_tokens: i32,
    #[serde(default)]
    pub prompt_tokens: i32,
    pub tokens_per_second: f64,
    #[serde(default)]
    pub prefill_tokens_per_second: f64,
    pub prompt_eval_time_ms: f64,
    pub eval_time_ms: f64,
    pub total_time_ms: f64,
    #[serde(default)]
    pub draft_n: i32,
    #[serde(default)]
    pub draft_n_accepted: i32,
}

/// One recorded inference session (per generate_stream completion).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceMetric {
    pub model_name: String,
    pub conversation_id: Option<i64>,
    pub prompt_tokens: i32,
    pub generated_tokens: i32,
    pub prompt_eval_ms: f64,
    pub eval_ms: f64,
    pub total_time_ms: f64,
    /// Estimated reasoning ("thinking") tokens — llama-server does not
    /// split them out, so this is derived from the reasoning text length.
    #[serde(default)]
    pub reasoning_tokens: i32,
    /// Speculative decoding draft tokens proposed (MTP / DFlash).
    #[serde(default)]
    pub draft_n: i32,
    /// Speculative decoding draft tokens accepted.
    #[serde(default)]
    pub draft_n_accepted: i32,
    /// "completed" | "cancelled" | "truncated" | "error"
    pub status: String,
}

/// Aggregated per-model usage statistics for the Settings page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelUsageStats {
    pub model_name: String,
    pub samples: i64,
    pub avg_prefill_tokens_per_sec: Option<f64>,
    pub avg_generation_tokens_per_sec: Option<f64>,
    pub last_used_at: String,
    pub is_installed: bool,
}

/// Public description of a global inference profile (for the Settings UI).
/// f64 fields: f32 literals would serialize as 0.8999999761581421.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceProfileDef {
    pub id: String,
    pub label: String,
    pub description: String,
    pub temperature: f64,
    pub top_p: f64,
    pub top_k: i64,
    pub min_p: f64,
    pub repeat_penalty: f64,
    pub presence_penalty: f64,
}

/// All selectable global inference profiles. "custom" applies no override.
pub fn inference_profile_definitions() -> Vec<InferenceProfileDef> {
    vec![
        InferenceProfileDef {
            id: "warm".to_string(),
            label: "Warm".to_string(),
            description: "Natural, pleasant conversations with a conversational tone.".to_string(),
            temperature: 0.9,
            top_p: 0.95,
            top_k: 40,
            min_p: 0.05,
            repeat_penalty: 1.0,
            presence_penalty: 0.0,
        },
        InferenceProfileDef {
            id: "serious".to_string(),
            label: "Serious".to_string(),
            description: "Technical questions and precise explanations, sober phrasing."
                .to_string(),
            temperature: 0.5,
            top_p: 0.9,
            top_k: 20,
            min_p: 0.05,
            repeat_penalty: 1.05,
            presence_penalty: 0.0,
        },
        InferenceProfileDef {
            id: "code".to_string(),
            label: "Code".to_string(),
            description: "Software development: deterministic generation, code coherence."
                .to_string(),
            temperature: 0.2,
            top_p: 0.9,
            top_k: 20,
            min_p: 0.0,
            repeat_penalty: 1.05,
            presence_penalty: 0.0,
        },
        InferenceProfileDef {
            id: "creative".to_string(),
            label: "Creative".to_string(),
            description: "Ideas, writing and brainstorming: more diversity.".to_string(),
            temperature: 1.0,
            top_p: 0.95,
            top_k: 60,
            min_p: 0.05,
            repeat_penalty: 1.0,
            presence_penalty: 0.0,
        },
        InferenceProfileDef {
            id: "custom".to_string(),
            label: "Custom".to_string(),
            description: "No global profile: default or per-model parameters apply.".to_string(),
            temperature: 0.8,
            top_p: 0.95,
            top_k: 40,
            min_p: 0.05,
            repeat_penalty: 1.0,
            presence_penalty: 0.0,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamingToolCall {
    pub id: String,
    pub index: i32,
    pub name: String,
    pub arguments: String,
}

impl StreamingToolCall {
    pub fn new(id: String, index: i32, name: String) -> Self {
        Self {
            id,
            index,
            name,
            arguments: String::new(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value, // JSON Schema
}

/// Max estimated tokens the serialized tool definitions may occupy in a
/// request. With many MCP connectors the full JSON schemas can exceed small
/// contexts (e.g. 16k n_ctx) and cause an infinite compaction-retry loop, so
/// schemas are progressively compacted until they fit this budget.
const TOOL_SCHEMA_TOKEN_BUDGET: usize = 7500;
const TOOL_SCHEMA_MAX_LEVEL: usize = 3;

/// Tool-schema token budget scaled to the model's context size. Large
/// contexts keep the full 7500 budget; small ones get proportionally less
/// so the tool definitions cannot crowd out the entire prompt (a fixed
/// budget caused an infinite compaction-retry loop on an 8k n_ctx).
pub fn tool_schema_budget_for_ctx(ctx: usize) -> usize {
    (ctx / 2).clamp(2500, TOOL_SCHEMA_TOKEN_BUDGET)
}

fn tool_json_est_tokens(v: &serde_json::Value) -> usize {
    (serde_json::to_string(v).map(|s| s.len()).unwrap_or(0) + 3) / 4
}

/// Recursively remove prose fields (descriptions, titles, examples) from a
/// JSON schema, keeping the structural information the model needs.
fn strip_schema_prose(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            map.remove("description");
            map.remove("title");
            map.remove("examples");
            map.remove("$comment");
            for val in map.values_mut() {
                strip_schema_prose(val);
            }
        }
        serde_json::Value::Array(arr) => {
            for val in arr.iter_mut() {
                strip_schema_prose(val);
            }
        }
        _ => {}
    }
}

/// Reduce a JSON schema to bare property names + types (plus `required`).
fn minimal_schema(schema: &serde_json::Value) -> serde_json::Value {
    let empty = serde_json::Map::new();
    let props = schema
        .get("properties")
        .and_then(|p| p.as_object())
        .unwrap_or(&empty);
    if props.is_empty() {
        return serde_json::json!({"type": "object"});
    }
    let mut min_props = serde_json::Map::new();
    for (name, p) in props {
        let ty = p.get("type").cloned().unwrap_or_else(|| serde_json::json!("string"));
        min_props.insert(name.clone(), serde_json::json!({"type": ty}));
    }
    let mut out = serde_json::json!({
        "type": "object",
        "properties": serde_json::Value::Object(min_props)
    });
    if let Some(req) = schema.get("required") {
        out["required"] = req.clone();
    }
    out
}

fn truncate_desc(desc: &str, max: usize) -> String {
    if desc.chars().count() <= max {
        return desc.to_string();
    }
    let mut s: String = desc.chars().take(max).collect();
    s.push('…');
    s
}

/// llama.cpp's gpt-oss chat template crashes (`Function is not a bool
/// value`) on `type: "array"` parameters that lack an `items` schema: its
/// `param_spec['items']` lookup falls back to the map's `items` method,
/// which is a function. Guarantee every array node carries an object
/// `items` (empty object renders as `any[]`), and that `properties` is
/// always an object when present.
fn sanitize_schema_for_template(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            if map.contains_key("properties")
                && !map.get("properties").map(|p| p.is_object()).unwrap_or(false)
            {
                map.remove("properties");
            }
            let needs_items = map.get("type").and_then(|t| t.as_str()) == Some("array")
                && !matches!(map.get("items"), Some(serde_json::Value::Object(_)));
            if needs_items {
                map.insert("items".to_string(), serde_json::json!({}));
            }
            for val in map.values_mut() {
                sanitize_schema_for_template(val);
            }
        }
        serde_json::Value::Array(arr) => {
            for val in arr.iter_mut() {
                sanitize_schema_for_template(val);
            }
        }
        _ => {}
    }
}

/// Serialize one tool for the chat request. `level` controls compaction:
/// 0 = full schema, 1 = prose stripped, 2 = minimal property types,
/// 3 = parameters reduced to a bare object.
fn tool_definition_json(t: &ToolDefinition, level: u8) -> serde_json::Value {
    let mut parameters = t.parameters.clone();
    let description = match level {
        0 => {
            // Every tool accepts an optional "description" argument: a short
            // reason the model gives for calling it. Stored in tool_calls
            // history and stripped before dispatch.
            if let Some(props) = parameters
                .get_mut("properties")
                .and_then(|p| p.as_object_mut())
            {
                if !props.contains_key("description") {
                    props.insert(
                        "description".to_string(),
                        serde_json::json!({
                            "type": "string",
                            "description": "Optional: a short reason for this call."
                        }),
                    );
                }
            }
            t.description.clone()
        }
        1 => {
            strip_schema_prose(&mut parameters);
            truncate_desc(&t.description, 200)
        }
        2 => {
            parameters = minimal_schema(&parameters);
            truncate_desc(&t.description, 120)
        }
        _ => {
            parameters = serde_json::json!({"type": "object"});
            truncate_desc(&t.description, 80)
        }
    };
    sanitize_schema_for_template(&mut parameters);
    serde_json::json!({
        "type": "function",
        "function": {
            "name": t.name,
            "description": description,
            "parameters": parameters
        }
    })
}

/// Serialize tool definitions for a chat request.
///
/// Fast path: if the full (level 0) schemas fit the budget they are all sent
/// uncompacted. Otherwise every tool starts at the cheapest level and tools
/// are greedily upgraded one level at a time — always picking the upgrade
/// that costs the fewest extra tokens — until the budget is exhausted. Small
/// schemas keep their argument definitions; only the largest ones stay
/// compacted. Returns the JSON array and the highest compaction level used.
/// `token_budget` caps the estimated schema cost (see
/// `tool_schema_budget_for_ctx`); callers scale it to the context size.
pub fn serialize_tool_definitions(
    tools: &[ToolDefinition],
    token_budget: usize,
) -> (Vec<serde_json::Value>, u8) {
    // Level 0 for everyone: the common case (few tools) is unchanged.
    let full: Vec<serde_json::Value> = tools
        .iter()
        .map(|t| tool_definition_json(t, 0))
        .collect();
    let total_full: usize = full.iter().map(tool_json_est_tokens).sum();
    if total_full <= token_budget {
        return (full, 0);
    }

    let n = tools.len();
    // Precompute every tool at every level (schemas are small; this runs once
    // per request, negligible vs. the LLM call itself).
    let mut jsons: Vec<Vec<serde_json::Value>> = Vec::with_capacity(n);
    let mut costs: Vec<[usize; 4]> = Vec::with_capacity(n);
    for t in tools {
        let mut row = Vec::with_capacity(4);
        let mut cost_row = [0usize; 4];
        for lvl in 0..=TOOL_SCHEMA_MAX_LEVEL {
            let v = tool_definition_json(t, lvl as u8);
            cost_row[lvl] = tool_json_est_tokens(&v);
            row.push(v);
        }
        jsons.push(row);
        costs.push(cost_row);
    }

    // Everyone starts maximally compact, then cheapest upgrades first.
    let mut level = vec![TOOL_SCHEMA_MAX_LEVEL; n];
    let mut total: usize = costs.iter().map(|c| c[TOOL_SCHEMA_MAX_LEVEL]).sum();
    loop {
        let mut best: Option<(usize, usize, usize)> = None;
        for i in 0..n {
            let cur = level[i];
            if cur == 0 {
                continue;
            }
            let nxt = cur - 1;
            let delta = costs[i][nxt].saturating_sub(costs[i][cur]);
            if total + delta <= token_budget
                && best.map_or(true, |(_, _, d)| delta < d)
            {
                best = Some((i, nxt, delta));
            }
        }
        match best {
            Some((i, nxt, _)) => {
                total += costs[i][nxt].saturating_sub(costs[i][level[i]]);
                level[i] = nxt;
            }
            None => break,
        }
    }

    let mut counts = [0usize; 4];
    let out: Vec<serde_json::Value> = (0..n)
        .map(|i| {
            counts[level[i]] += 1;
            jsons[i][level[i]].clone()
        })
        .collect();
    let max_level = *level.iter().max().unwrap_or(&0) as u8;
    println!(
        "[TOOLS] Tool schemas compacted per-tool (~{} est tokens, {} tools; L0={} L1={} L2={} L3={})",
        total, n, counts[0], counts[1], counts[2], counts[3]
    );
    (out, max_level)
}

// --- Task State for Autonomous Code Generation ---

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum TaskStatus {
    Idle,
    Planning,
    Generating,
    ExecutingTools,
    Verifying,
    Compiling,
    Testing,
    Paused,
    Completed,
    Failed,
    Cancelled,
    NeedsUserInput,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum GenerationEndReason {
    Normal,
    MaxTokens,
    StopSequence,
    ToolCall,
    Error(String),
    Cancelled,
    ContextExceeded,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskStatus::Idle => "idle",
            TaskStatus::Planning => "planning",
            TaskStatus::Generating => "generating",
            TaskStatus::ExecutingTools => "executing_tools",
            TaskStatus::Verifying => "verifying",
            TaskStatus::Compiling => "compiling",
            TaskStatus::Testing => "testing",
            TaskStatus::Paused => "paused",
            TaskStatus::Completed => "completed",
            TaskStatus::Failed => "failed",
            TaskStatus::Cancelled => "cancelled",
            TaskStatus::NeedsUserInput => "needs_user_input",
        }
    }

}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FileModification {
    pub path: String,
    pub hash: String,
    pub status: String, // "created", "modified", "verified"
    pub timestamp: DateTime<Utc>,
}

/// Tools that only make sense inside a workspace chat: they read sibling
/// conversations, shared files and persistent workspace memory. They are
/// hidden from the model when the conversation has no workspace.
pub const WORKSPACE_TOOL_NAMES: &[&str] = &[
    "list_project_chats",
    "search_project_chats",
    "get_project_chat_summary",
    "read_project_chat",
    "get_project_memory",
    "update_project_memory",
    "search_project_knowledge",
    "read_workspace_file",
];

// --- Tool Registry ---

pub struct ToolRegistry {
    pub tools: Vec<ToolDefinition>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self { tools: Vec::new() }
    }

    pub fn register(&mut self, tool: ToolDefinition) {
        self.tools.retain(|t| t.name != tool.name);
        self.tools.push(tool);
    }

    /// Remove a tool by name (plugin tools are unregistered on delete,
    /// disable or app shutdown sync).
    pub fn remove(&mut self, name: &str) {
        self.tools.retain(|t| t.name != name);
    }

    pub fn all(&self) -> &[ToolDefinition] {
        &self.tools
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// --- Tool Executor ---

/// Commands the AI is never allowed to run: version control mutations,
/// destructive filesystem/system operations, account/registry/service changes.

#[derive(Debug, Serialize, Deserialize)]
pub struct LlamaResponse {
    pub content: String,
}

// --- Model Discovery Structures ---

//! TaskFlow: dynamic work-plan tracking for agent generations.
//!
//! The model declares and maintains a structured plan through the
//! `task_plan` tool. The infrastructure - not the model's prose - assigns
//! every real tool call to the plan's active step (tagged on the
//! `tool_calls.taskflow_step` column and reported in the
//! `tool_call_detected` event), so the UI can show what was actually
//! executed per step. Plans are persisted in `taskflow_plans` so they
//! survive reloads; operations are never duplicated - they stay in
//! `tool_calls` and are grouped by their step tag.
//!
//! Statuses are honest: a step only becomes `completed`/`failed`/`skipped`
//! when the model says so through `task_plan`, or `interrupted` when the
//! generation ends abnormally. The engine never infers success.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::core::database::Database;

/// Step lifecycle states. `interrupted` is only ever set by the engine
/// when a generation ends with the step still in progress.
pub const STEP_PENDING: &str = "pending";
pub const STEP_IN_PROGRESS: &str = "in_progress";
pub const STEP_COMPLETED: &str = "completed";
pub const STEP_FAILED: &str = "failed";
pub const STEP_BLOCKED: &str = "blocked";
pub const STEP_SKIPPED: &str = "skipped";
pub const STEP_INTERRUPTED: &str = "interrupted";

const VALID_STATUSES: &[&str] = &[
    STEP_PENDING,
    STEP_IN_PROGRESS,
    STEP_COMPLETED,
    STEP_FAILED,
    STEP_BLOCKED,
    STEP_SKIPPED,
    STEP_INTERRUPTED,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskStep {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
}

/// Reserved `taskflow_step` prefix for calls that ran BEFORE the plan was
/// declared. They cannot belong to a real step, so they render in the
/// plan's "Other operations" section instead of leaking into the classic
/// tool timeline. The plan row id is appended (`__other__:<plan_id>`) so
/// reload can attribute them to the right plan; a bare `__other__` is used
/// when the plan failed to persist.
pub const STEP_OTHER: &str = "__other__";

pub fn other_step_tag(plan_id: i64) -> String {
    if plan_id > 0 {
        format!("{}:{}", STEP_OTHER, plan_id)
    } else {
        STEP_OTHER.to_string()
    }
}

/// In-memory plan for the generation currently running in a conversation.
/// Persisted incrementally to `taskflow_plans` (row id kept in `db_id`).
#[derive(Debug, Clone)]
struct TaskPlan {
    db_id: i64,
    version: i64,
    message_id: Option<i64>,
    /// Assistant message ids seen this generation (one per tool-loop
    /// iteration). Used to retro-tag tool calls made before the plan was
    /// declared so they stay inside the plan on reload.
    message_ids: Vec<i64>,
    steps: Vec<TaskStep>,
    active_step: Option<String>,
}

fn state() -> &'static Mutex<HashMap<i64, TaskPlan>> {
    static STATE: OnceLock<Mutex<HashMap<i64, TaskPlan>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn with_plan<R>(conv_id: i64, f: impl FnOnce(&mut TaskPlan) -> R) -> Option<R> {
    let mut g = state().lock().unwrap_or_else(|e| e.into_inner());
    g.get_mut(&conv_id).map(f)
}

/// A new user message starts a new generation: any previous in-memory plan
/// is dropped (persisted plans stay in the DB for history). The assistant
/// message id is recorded so a plan created during this generation links
/// to the right message on reload.
pub fn begin_generation(conv_id: i64, message_id: Option<i64>) {
    let mut g = state().lock().unwrap_or_else(|e| e.into_inner());
    g.remove(&conv_id);
    // Keep a marker so set_message can attach late-created assistant ids.
    g.insert(
        conv_id,
        TaskPlan {
            db_id: 0,
            version: 0,
            message_id,
            message_ids: Vec::new(),
            steps: Vec::new(),
            active_step: None,
        },
    );
    // An empty plan is never persisted nor shown - it only carries the
    // current message id until the model declares a real plan.
}

/// The assistant message id changes between tool-loop iterations (each
/// iteration saves its own assistant message). While no plan row exists
/// yet, keep tracking the latest one so a plan declared mid-generation
/// anchors to the message that was active at declaration time.
pub fn note_message(conv_id: i64, message_id: i64) {
    with_plan(conv_id, |p| {
        if !p.message_ids.contains(&message_id) {
            p.message_ids.push(message_id);
        }
        if p.db_id == 0 {
            p.message_id = Some(message_id);
        }
    });
}

/// Step id that the next real tool call belongs to, if a plan exists.
/// Once every step reached a final status the plan still owns the rest of
/// the generation: wrap-up calls attach to the last step so they render
/// inside the plan block instead of leaking into the classic timeline.
pub fn active_step_id(conv_id: i64) -> Option<String> {
    with_plan(conv_id, |p| {
        if p.steps.is_empty() {
            None
        } else {
            p.active_step
                .clone()
                .or_else(|| p.steps.last().map(|s| s.id.clone()))
        }
    })
    .flatten()
}

/// Tag a persisted tool call row with its TaskFlow step and return the
/// step id for the `tool_call_detected` event payload. Returns None when
/// no plan with steps exists - the call then renders in the regular
/// timeline only.
pub fn tag_tool_call(db: &Database, conv_id: i64, tool_call_id: &str) -> Option<String> {
    let step = active_step_id(conv_id)?;
    let _ = db.set_tool_call_taskflow_step(tool_call_id, Some(&step));
    Some(step)
}

fn plan_json(plan: &TaskPlan) -> Value {
    json!({
        "steps": plan.steps,
        "active_step": plan.active_step,
        "version": plan.version,
    })
}

fn emit_plan(
    conv_id: i64,
    plan: &TaskPlan,
    window: Option<&tauri::Window>,
    ended: bool,
) {
    let mut payload = plan_json(plan);
    payload["conversation_id"] = json!(conv_id);
    payload["message_id"] = json!(plan.message_id);
    payload["plan_id"] = json!(plan.db_id);
    payload["ended"] = json!(ended);
    if let Some(w) = window {
        let _ = w.emit("taskflow_plan", payload);
    }
}

fn persist(db: &Database, conv_id: i64, plan: &mut TaskPlan) {
    plan.version += 1;
    let json_str = serde_json::to_string(&plan_json(plan)).unwrap_or_else(|_| "{}".into());
    match db.save_taskflow_plan(
        conv_id,
        plan.message_id,
        plan.db_id,
        &json_str,
        plan.version,
    ) {
        Ok(id) => plan.db_id = id,
        Err(e) => eprintln!("[TASKFLOW] Failed to persist plan for conv {}: {}", conv_id, e),
    }
}

fn sanitize_step_id(raw: Option<&str>, fallback: &str) -> String {
    let candidate = raw.unwrap_or("").trim();
    if !candidate.is_empty()
        && candidate.len() <= 48
        && candidate
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        candidate.to_string()
    } else {
        fallback.to_string()
    }
}

fn next_step_id(steps: &[TaskStep]) -> String {
    let max = steps
        .iter()
        .filter_map(|s| s.id.strip_prefix('s').and_then(|n| n.parse::<u32>().ok()))
        .max()
        .unwrap_or(0);
    format!("s{}", max + 1)
}

fn find_step<'a>(steps: &'a mut [TaskStep], id: &str) -> Option<&'a mut TaskStep> {
    steps.iter_mut().find(|s| s.id == id)
}

/// Resolve a model-provided step reference to a canonical step id.
/// Accepts the real id ("s2", case-insensitive) and the ordinals weaker
/// models keep sending instead: "2", "step 2", "#2", "étape 2".
fn resolve_step_ref(plan: &TaskPlan, raw: &str) -> Option<String> {
    let r = raw.trim();
    if r.is_empty() {
        return None;
    }
    if let Some(s) = plan.steps.iter().find(|s| s.id.eq_ignore_ascii_case(r)) {
        return Some(s.id.clone());
    }
    let lower = r.to_lowercase();
    let looks_ordinal = r
        .chars()
        .all(|c| c.is_ascii_digit() || c == '#' || c == ' ')
        || lower.starts_with("step")
        || lower.contains("étape")
        || lower.contains("etape");
    if !looks_ordinal {
        return None;
    }
    let digits: String = r.chars().filter(|c| c.is_ascii_digit()).collect();
    let n: usize = digits.parse().ok()?;
    if (1..=plan.steps.len()).contains(&n) {
        Some(plan.steps[n - 1].id.clone())
    } else {
        None
    }
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty())
}

/// Execute a `task_plan` tool call. Returns the text result fed back to
/// the model. All mutations persist + emit `taskflow_plan` immediately.
pub fn handle_task_plan(
    args: Option<&Value>,
    db: &Database,
    conv_id: i64,
    window: Option<&tauri::Window>,
) -> String {
    let args = match args {
        Some(a) => a.clone(),
        None => return "Error: task_plan requires an 'op' field".to_string(),
    };
    let op = str_field(&args, "op").unwrap_or("").to_string();

    // Ensure a plan container exists (empty = not yet declared).
    {
        let mut g = state().lock().unwrap_or_else(|e| e.into_inner());
        g.entry(conv_id).or_insert_with(|| TaskPlan {
            db_id: 0,
            version: 0,
            message_id: None,
            message_ids: Vec::new(),
            steps: Vec::new(),
            active_step: None,
        });
    }

    match op.as_str() {
        // ---- Declare the work plan (or replace it entirely) ----
        "set" | "replace" => {
            let steps_val = args.get("steps").and_then(|s| s.as_array());
            let steps_val = match steps_val {
                Some(s) if !s.is_empty() => s.clone(),
                _ => return "Error: 'set' requires a non-empty 'steps' array of {title, description?}".to_string(),
            };
            let mut steps = Vec::with_capacity(steps_val.len());
            for (i, s) in steps_val.iter().enumerate() {
                // Accept bare strings ("do X") and common title aliases —
                // weaker models send steps in every shape except the
                // documented {title, description?} object.
                let title = if let Some(t) = s.as_str() {
                    t.trim().to_string()
                } else {
                    ["title", "name", "text", "task", "label"]
                        .iter()
                        .find_map(|k| str_field(s, k))
                        .unwrap_or("")
                        .to_string()
                };
                if title.is_empty() {
                    return format!("Error: step {} is missing a 'title'", i + 1);
                }
                let id = sanitize_step_id(s.get("id").and_then(|v| v.as_str()), &next_step_id(&steps));
                let description = if s.is_string() {
                    String::new()
                } else {
                    ["description", "desc", "detail"]
                        .iter()
                        .find_map(|k| str_field(s, k))
                        .unwrap_or("")
                        .chars()
                        .take(500)
                        .collect()
                };
                steps.push(TaskStep {
                    id,
                    title: title.chars().take(200).collect(),
                    description,
                    status: STEP_PENDING.to_string(),
                    summary: String::new(),
                });
            }
            // First step becomes active so ops attach immediately.
            let active = steps.first().map(|s| s.id.clone());
            let steps_len = steps.len();
            if let Some(first) = steps.first_mut() {
                first.status = STEP_IN_PROGRESS.to_string();
            }
            let result = with_plan(conv_id, |p| {
                // Replacing keeps history: a fresh row is created, the old
                // plan stays in the DB.
                p.db_id = 0;
                p.steps = steps;
                p.active_step = active;
                p.version = 0;
            });
            let _ = result;
            persist_and_emit(db, conv_id, window);
            // Calls made before the plan existed already rendered as classic
            // tool lines; tag their rows so they reload inside the plan's
            // "Other operations" section instead of the timeline.
            tag_prior_generation_calls(db, conv_id);
            format!(
                "Plan set with {} step(s). As you work, keep it current: call task_plan 'update' every time you finish a step or start the next one.",
                steps_len
            )
        }

        // ---- Add a step (plan discovered mid-work) ----
        "add" => {
            let title = match str_field(&args, "title") {
                Some(t) => t.to_string(),
                None => return "Error: 'add' requires a 'title'".to_string(),
            };
            let after = str_field(&args, "after_step_id").map(str::to_string);
            let changed = with_plan(conv_id, |p| {
                if p.steps.is_empty() {
                    return false;
                }
                let id = next_step_id(&p.steps);
                let step = TaskStep {
                    id: id.clone(),
                    title: title.chars().take(200).collect(),
                    description: str_field(&args, "description").unwrap_or("").chars().take(500).collect(),
                    status: STEP_PENDING.to_string(),
                    summary: String::new(),
                };
                match after
                    .as_deref()
                    .and_then(|a| resolve_step_ref(p, a))
                    .and_then(|aid| p.steps.iter().position(|s| s.id == aid))
                {
                    Some(pos) => p.steps.insert(pos + 1, step),
                    None => p.steps.push(step),
                }
                true
            });
            match changed {
                Some(true) => {
                    persist_and_emit(db, conv_id, window);
                    "Step added".to_string()
                }
                _ => "Error: no plan exists yet - call task_plan with op 'set' first".to_string(),
            }
        }

        // ---- Update fields / status / summary of a step ----
        "update" => {
            let step_id_raw = str_field(&args, "step_id").map(str::to_string);
            let new_status = str_field(&args, "status").map(str::to_string);
            if let Some(st) = &new_status {
                if !VALID_STATUSES.contains(&st.as_str()) {
                    return format!(
                        "Error: invalid status '{}'. Valid: {}",
                        st,
                        VALID_STATUSES.join(", ")
                    );
                }
            }
            // step_id is optional: ordinals ("2", "step 2") resolve to the
            // real id, and a missing id targets the active step — models
            // constantly update "the current step" without knowing its id.
            let mut resolved_step: Option<String> = None;
            let changed = with_plan(conv_id, |p| {
                let sid = step_id_raw
                    .as_deref()
                    .and_then(|r| resolve_step_ref(p, r))
                    .or_else(|| {
                        p.active_step.clone().or_else(|| {
                            p.steps.iter().find(|s| s.status == STEP_IN_PROGRESS)
                                .or_else(|| p.steps.first())
                                .map(|s| s.id.clone())
                        })
                    });
                let Some(sid) = sid else { return false };
                resolved_step = Some(sid.clone());
                let Some(step) = find_step(&mut p.steps, &sid) else { return false };
                if let Some(t) = str_field(&args, "title") {
                    step.title = t.chars().take(200).collect();
                }
                if let Some(d) = str_field(&args, "description") {
                    step.description = d.chars().take(500).collect();
                }
                if let Some(s) = str_field(&args, "summary") {
                    step.summary = s.chars().take(500).collect();
                }
                if let Some(st) = &new_status {
                    step.status = st.clone();
                }
                // Activating a step makes it the ops target; completing the
                // active step advances focus to the next unfinished step
                // (a focus hint only - statuses stay model-declared).
                if new_status.as_deref() == Some(STEP_IN_PROGRESS) {
                    p.active_step = Some(sid.clone());
                }
                true
            });
            match changed {
                Some(true) => {
                    // Auto-advance focus after the active step completes.
                    let sid = resolved_step.clone().unwrap_or_default();
                    with_plan(conv_id, |p| {
                        if p.active_step.as_deref() == Some(sid.as_str())
                            && new_status.as_deref() == Some(STEP_COMPLETED)
                        {
                            if let Some(next) = p
                                .steps
                                .iter()
                                .find(|s| s.status == STEP_PENDING)
                                .map(|s| s.id.clone())
                            {
                                p.active_step = Some(next.clone());
                                if let Some(ns) = find_step(&mut p.steps, &next) {
                                    ns.status = STEP_IN_PROGRESS.to_string();
                                }
                            } else {
                                p.active_step = None;
                            }
                        }
                    });
                    persist_and_emit(db, conv_id, window);
                    "Step updated".to_string()
                }
                _ => format!(
                    "Error: no step '{}' in the current plan",
                    step_id_raw.as_deref().unwrap_or("(active)")
                ),
            }
        }

        // ---- Move a step after another (reorder pending work) ----
        "move" => {
            let step_id_raw = match str_field(&args, "step_id") {
                Some(s) => s.to_string(),
                None => return "Error: 'move' requires a 'step_id'".to_string(),
            };
            let after = str_field(&args, "after_step_id").map(str::to_string);
            let changed = with_plan(conv_id, |p| {
                let Some(step_id) = resolve_step_ref(p, &step_id_raw) else { return false };
                let Some(pos) = p.steps.iter().position(|s| s.id == step_id) else { return false };
                if p.steps[pos].status == STEP_IN_PROGRESS {
                    return false; // never reorder the running step
                }
                let step = p.steps.remove(pos);
                let insert_at = after
                    .as_deref()
                    .and_then(|a| resolve_step_ref(p, a))
                    .and_then(|aid| p.steps.iter().position(|s| s.id == aid))
                    .map(|i| i + 1)
                    .unwrap_or(p.steps.len());
                p.steps.insert(insert_at, step);
                true
            });
            match changed {
                Some(true) => {
                    persist_and_emit(db, conv_id, window);
                    "Step moved".to_string()
                }
                Some(false) => "Error: cannot move the in-progress step".to_string(),
                None => "Error: no plan exists yet".to_string(),
            }
        }

        // ---- Remove a step that became unnecessary ----
        "remove" => {
            let step_id_raw = match str_field(&args, "step_id") {
                Some(s) => s.to_string(),
                None => return "Error: 'remove' requires a 'step_id'".to_string(),
            };
            let mut removed_id: Option<String> = None;
            let changed = with_plan(conv_id, |p| {
                let Some(step_id) = resolve_step_ref(p, &step_id_raw) else { return false };
                let Some(pos) = p.steps.iter().position(|s| s.id == step_id) else { return false };
                if p.steps[pos].status == STEP_IN_PROGRESS {
                    return false;
                }
                removed_id = Some(step_id.clone());
                p.steps.remove(pos);
                if p.active_step.as_deref() == Some(step_id.as_str()) {
                    p.active_step = None;
                }
                true
            });
            match changed {
                Some(true) => {
                    persist_and_emit(db, conv_id, window);
                    "Step removed".to_string()
                }
                Some(false) => "Error: cannot remove the in-progress step - complete or skip it first".to_string(),
                None => format!("Error: no step '{}' in the current plan", step_id_raw),
            }
        }

        // ---- Skip / fail shortcuts (status + optional summary) ----
        "skip" | "fail" | "block" => {
            let step_id_raw = match str_field(&args, "step_id") {
                Some(s) => s.to_string(),
                None => return format!("Error: '{}' requires a 'step_id'", op),
            };
            let status = match op.as_str() {
                "skip" => STEP_SKIPPED,
                "fail" => STEP_FAILED,
                _ => STEP_BLOCKED,
            };
            let summary = str_field(&args, "summary").unwrap_or("").to_string();
            let changed = with_plan(conv_id, |p| {
                let Some(step_id) = resolve_step_ref(p, &step_id_raw) else { return false };
                let Some(step) = find_step(&mut p.steps, &step_id) else { return false };
                step.status = status.to_string();
                if !summary.is_empty() {
                    step.summary = summary.chars().take(500).collect();
                }
                if p.active_step.as_deref() == Some(step_id.as_str()) {
                    p.active_step = p
                        .steps
                        .iter()
                        .find(|s| s.status == STEP_PENDING)
                        .map(|s| s.id.clone());
                }
                true
            });
            match changed {
                Some(true) => {
                    persist_and_emit(db, conv_id, window);
                    format!("Step {}", status)
                }
                _ => format!("Error: no step '{}' in the current plan", step_id_raw),
            }
        }

        _ => "Error: unknown task_plan op. Valid ops: set, add, update, move, remove, skip, fail, block".to_string(),
    }
}

/// Retro-tag tool calls persisted earlier in this generation (before the
/// plan was declared) with the reserved `__other__` step so they group
/// into the plan's "Other operations" section on reload. Only rows of the
/// assistant messages seen this generation are touched - older
/// conversations keep their NULL tag and stay in the classic timeline.
fn tag_prior_generation_calls(db: &Database, conv_id: i64) {
    let plan = {
        let g = state().lock().unwrap_or_else(|e| e.into_inner());
        g.get(&conv_id).cloned()
    };
    let Some(plan) = plan else { return };
    if plan.message_ids.is_empty() {
        return;
    }
    let tag = other_step_tag(plan.db_id);
    let _ = db.tag_untagged_tool_calls(conv_id, &plan.message_ids, &tag);
}

fn persist_and_emit(db: &Database, conv_id: i64, window: Option<&tauri::Window>) {
    let snapshot = {
        let g = state().lock().unwrap_or_else(|e| e.into_inner());
        g.get(&conv_id).cloned()
    };
    if let Some(mut plan) = snapshot {
        // Skip persisting the placeholder container (no steps declared yet).
        if plan.steps.is_empty() && plan.db_id == 0 {
            return;
        }
        persist(db, conv_id, &mut plan);
        // Write the new db_id/version back into the live state.
        let mut g = state().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(live) = g.get_mut(&conv_id) {
            live.db_id = plan.db_id;
            live.version = plan.version;
        }
        drop(g);
        emit_plan(conv_id, &plan, window, false);
    }
}

/// Called when a generation ends. On abnormal endings (cancel, error, max
/// iterations) steps still in progress become `interrupted` - an honest
/// state, never a fake success. Normal endings leave statuses untouched:
/// the model owns completion claims.
pub fn end_generation(
    conv_id: i64,
    abnormal: bool,
    db: &Database,
    window: Option<&tauri::Window>,
) {
    let has_plan = with_plan(conv_id, |p| !p.steps.is_empty() && p.db_id > 0)
        .unwrap_or(false);
    if !has_plan {
        // Still drop the placeholder so the next generation starts clean.
        state().lock().unwrap_or_else(|e| e.into_inner()).remove(&conv_id);
        return;
    }
    if abnormal {
        with_plan(conv_id, |p| {
            for s in &mut p.steps {
                if s.status == STEP_IN_PROGRESS {
                    s.status = STEP_INTERRUPTED.to_string();
                }
            }
            p.active_step = None;
        });
        persist_and_emit(db, conv_id, window);
    }
    // Final `ended` marker so the UI freezes live op states.
    let snapshot = {
        let g = state().lock().unwrap_or_else(|e| e.into_inner());
        g.get(&conv_id).cloned()
    };
    if let Some(plan) = snapshot {
        emit_plan(conv_id, &plan, window, true);
    }
    state().lock().unwrap_or_else(|e| e.into_inner()).remove(&conv_id);
}

/// All persisted plans of a conversation for the reload path.
pub fn plans_for_conversation(db: &Database, conv_id: i64) -> Vec<Value> {
    db.get_taskflow_plans(conv_id)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, message_id, plan_json, version)| {
            let mut v: Value = serde_json::from_str(&plan_json).ok()?;
            v["plan_id"] = json!(id);
            v["message_id"] = json!(message_id);
            v["version"] = json!(version);
            Some(v)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan_with(steps: Vec<(&str, &str)>) -> TaskPlan {
        TaskPlan {
            db_id: 1,
            version: 1,
            message_id: Some(1),
            message_ids: Vec::new(),
            steps: steps
                .into_iter()
                .map(|(id, title)| TaskStep {
                    id: id.into(),
                    title: title.into(),
                    description: String::new(),
                    status: STEP_PENDING.into(),
                    summary: String::new(),
                })
                .collect(),
            active_step: None,
        }
    }

    #[test]
    fn step_ids_are_sanitized() {
        assert_eq!(sanitize_step_id(Some("step-1_ok"), "s9"), "step-1_ok");
        assert_eq!(sanitize_step_id(Some("bad id!"), "s9"), "s9");
        assert_eq!(sanitize_step_id(None, "s9"), "s9");
        assert_eq!(sanitize_step_id(Some(&"x".repeat(60)), "s9"), "s9");
    }

    #[test]
    fn next_step_id_increments() {
        let p = plan_with(vec![("s1", "a"), ("s3", "b"), ("custom", "c")]);
        assert_eq!(next_step_id(&p.steps), "s4");
    }

    #[test]
    fn plan_json_is_compact() {
        let mut p = plan_with(vec![("s1", "Explore")]);
        p.steps[0].status = STEP_IN_PROGRESS.into();
        p.active_step = Some("s1".into());
        let v = plan_json(&p);
        assert_eq!(v["steps"][0]["id"], "s1");
        assert_eq!(v["active_step"], "s1");
        // No operation data leaks into the plan payload.
        assert!(v["steps"][0].get("ops").is_none());
    }

    // ---- Integration: real Database, real tool-call tagging ----

    // Serializes the DB-backed tests: each gets conv_id 1 in its own temp DB,
    // which would collide in the global per-conversation plan state.
    static TF_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn test_db(tag: &str) -> (std::path::PathBuf, Database, i64) {
        let base = std::env::temp_dir().join(format!(
            "auralyne_taskflow_{}_{}",
            tag,
            std::process::id()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let db = Database::new(base.join("tf.db")).unwrap();
        let conv_id = db.create_conversation("tf", "m").unwrap();
        (base, db, conv_id)
    }

    #[test]
    fn full_plan_lifecycle_with_real_db() {
        let _g = TF_TEST_LOCK.lock().unwrap();
        let (_dir, db, conv_id) = test_db("lifecycle");
        begin_generation(conv_id, Some(42));

        // No plan yet: tool calls are untagged.
        assert!(active_step_id(conv_id).is_none());
        db.add_tool_call_simple(conv_id, None, "tc0", "list_files", "d", None, "Completed", None, None).unwrap();
        assert!(tag_tool_call(&db, conv_id, "tc0").is_none());

        // Declare a plan.
        let set_args = json!({"op": "set", "steps": [
            {"title": "Explore the project"},
            {"title": "Fix the bug", "description": "patch chat"},
            {"title": "Run tests"}
        ]});
        let res = handle_task_plan(Some(&set_args), &db, conv_id, None);
        assert!(res.starts_with("Plan set with 3 step(s)"));
        assert_eq!(active_step_id(conv_id).as_deref(), Some("s1"));

        // Ops tag to the active step and persist on the tool_calls row.
        db.add_tool_call_simple(conv_id, None, "tc1", "read_file", "d", None, "Completed", None, None).unwrap();
        assert_eq!(tag_tool_call(&db, conv_id, "tc1").as_deref(), Some("s1"));
        let tcs = db.get_tool_calls_for_conversation(conv_id).unwrap();
        let tc1 = tcs.iter().find(|t| t.id == "tc1").unwrap();
        assert_eq!(tc1.taskflow_step.as_deref(), Some("s1"));

        // Complete s1 -> focus auto-advances to s2 (now in_progress).
        let upd = json!({"op": "update", "step_id": "s1", "status": "completed", "summary": "5 files read"});
        assert_eq!(handle_task_plan(Some(&upd), &db, conv_id, None), "Step updated");
        assert_eq!(active_step_id(conv_id).as_deref(), Some("s2"));

        // Plan persisted: reload path returns it with steps+statuses.
        let plans = plans_for_conversation(&db, conv_id);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0]["steps"][0]["status"], "completed");
        assert_eq!(plans[0]["steps"][1]["status"], "in_progress");
        assert_eq!(plans[0]["steps"][0]["summary"], "5 files read");
        assert!(plans[0]["plan_id"].as_i64().unwrap() > 0);

        // Add + skip + remove flows.
        let add = json!({"op": "add", "title": "Write report", "after_step_id": "s2"});
        assert_eq!(handle_task_plan(Some(&add), &db, conv_id, None), "Step added");
        let skip = json!({"op": "skip", "step_id": "s3", "summary": "no test suite"});
        assert_eq!(handle_task_plan(Some(&skip), &db, conv_id, None), "Step skipped");
        let rem = json!({"op": "remove", "step_id": "s4"});
        assert_eq!(handle_task_plan(Some(&rem), &db, conv_id, None), "Step removed");

        // Cannot remove the in-progress step.
        let bad_rem = json!({"op": "remove", "step_id": "s2"});
        assert!(handle_task_plan(Some(&bad_rem), &db, conv_id, None).starts_with("Error"));

        // Abnormal end: in-progress step becomes interrupted.
        end_generation(conv_id, true, &db, None);
        let plans = plans_for_conversation(&db, conv_id);
        let statuses: Vec<&str> = plans[0]["steps"]
            .as_array().unwrap().iter()
            .map(|s| s["status"].as_str().unwrap())
            .collect();
        assert!(statuses.contains(&"interrupted"));
        assert!(statuses.contains(&"completed"));
        assert!(statuses.contains(&"skipped"));
        // State cleared for the next generation.
        assert!(active_step_id(conv_id).is_none());
    }

    #[test]
    fn wrapup_calls_tag_to_last_step_and_prior_calls_get_other_tag() {
        let _g = TF_TEST_LOCK.lock().unwrap();
        let (_dir, db, conv_id) = test_db("wrapup");
        begin_generation(conv_id, None);

        // A call made before the plan exists stays untagged for now.
        let mid = db.add_message(conv_id, "assistant", "", None).unwrap();
        note_message(conv_id, mid);
        db.add_tool_call_simple(conv_id, Some(mid), "tc_pre", "search_mcp", "d", None, "Completed", None, None).unwrap();
        assert!(tag_tool_call(&db, conv_id, "tc_pre").is_none());

        // Declaring the plan retro-tags earlier calls of this generation.
        let set_args = json!({"op": "set", "steps": [{"title": "A"}, {"title": "B"}]});
        handle_task_plan(Some(&set_args), &db, conv_id, None);
        let plans = plans_for_conversation(&db, conv_id);
        let pid = plans[0]["plan_id"].as_i64().unwrap();
        let tcs = db.get_tool_calls_for_conversation(conv_id).unwrap();
        let pre = tcs.iter().find(|t| t.id == "tc_pre").unwrap();
        assert_eq!(pre.taskflow_step.as_deref(), Some(other_step_tag(pid).as_str()));

        // Finish every step: active_step becomes None, but wrap-up calls
        // must still tag (to the last step) so they stay inside the plan.
        handle_task_plan(Some(&json!({"op": "update", "step_id": "s1", "status": "completed"})), &db, conv_id, None);
        handle_task_plan(Some(&json!({"op": "update", "step_id": "s2", "status": "completed"})), &db, conv_id, None);
        assert_eq!(active_step_id(conv_id).as_deref(), Some("s2"));
        db.add_tool_call_simple(conv_id, Some(mid), "tc_post", "run_command", "d", None, "Completed", None, None).unwrap();
        assert_eq!(tag_tool_call(&db, conv_id, "tc_post").as_deref(), Some("s2"));
    }

    #[test]
    fn set_replaces_plan_with_new_row() {
        let _g = TF_TEST_LOCK.lock().unwrap();
        let (_dir, db, conv_id) = test_db("reset");
        begin_generation(conv_id, Some(7));
        let set1 = json!({"op": "set", "steps": [{"title": "A"}, {"title": "B"}]});
        handle_task_plan(Some(&set1), &db, conv_id, None);
        let set2 = json!({"op": "set", "steps": [{"title": "Only"}]});
        handle_task_plan(Some(&set2), &db, conv_id, None);
        // Two persisted plans: the first is preserved as history.
        let plans = plans_for_conversation(&db, conv_id);
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0]["steps"].as_array().unwrap().len(), 2);
        assert_eq!(plans[1]["steps"].as_array().unwrap().len(), 1);
        assert_ne!(plans[0]["plan_id"], plans[1]["plan_id"]);
        assert_eq!(active_step_id(conv_id).as_deref(), Some("s1"));
    }
}

//! Centralized permission system for AI-executed commands.
//!
//! Three modes:
//! - `ask`      — every command requires an explicit user approval.
//! - `standard` — safe/moderate commands auto-run, sensitive ones ask.
//! - `bypass`   — everything auto-runs except denylisted commands.
//!
//! Grants are persisted per *command category* (never per exact command
//! line) with a scope: `chat`, `workspace` or `global`.
//!
//! File modifications are NOT gated here — they already go through
//! `FileSafety` (mandatory backup + trash + history). This module only
//! guards shell command execution; every command path funnels through
//! [`authorize_command`].

pub mod classifier;

use classifier::{Analysis, Risk};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

// ---------------------------------------------------------------------------
// Mode
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionMode {
    Ask,
    Standard,
    Bypass,
}

impl PermissionMode {
    pub fn parse(s: &str) -> Self {
        match s {
            "ask" => Self::Ask,
            "bypass" => Self::Bypass,
            _ => Self::Standard,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Standard => "standard",
            Self::Bypass => "bypass",
        }
    }
}

// ---------------------------------------------------------------------------
// Persistent grant store (own SQLite, outside any workspace)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct Grant {
    pub id: i64,
    pub category: String,
    /// "chat" | "workspace" | "global"
    pub scope: String,
    pub conv_id: Option<i64>,
    pub workspace_id: Option<i64>,
    pub created_at: String,
    pub revoked: bool,
}

pub struct PermissionStore {
    conn: Mutex<Connection>,
}

fn store_base() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    crate::bootstrap::resolve_app_data_dir(&cwd).join("permissions")
}

impl PermissionStore {
    pub fn global() -> &'static PermissionStore {
        static STORE: OnceLock<PermissionStore> = OnceLock::new();
        STORE.get_or_init(|| {
            let base = store_base();
            std::fs::create_dir_all(&base).expect("permissions dir");
            let conn = Connection::open(base.join("permissions.db"))
                .expect("permissions db");
            conn.execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE IF NOT EXISTS grants (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    category TEXT NOT NULL,
                    scope TEXT NOT NULL,
                    conv_id INTEGER,
                    workspace_id INTEGER,
                    created_at TEXT NOT NULL,
                    expires_at TEXT,
                    revoked INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE INDEX IF NOT EXISTS idx_grants_cat ON grants(category, revoked);
                 CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                 );",
            )
            .expect("permissions schema");
            PermissionStore {
                conn: Mutex::new(conn),
            }
        })
    }

    fn now() -> String {
        chrono::Utc::now().to_rfc3339()
    }

    pub fn get_mode(&self) -> PermissionMode {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let v: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key='permission_mode'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        PermissionMode::parse(v.as_deref().unwrap_or("standard"))
    }

    pub fn set_mode(&self, mode: PermissionMode) {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let _ = conn.execute(
            "INSERT INTO settings(key,value) VALUES('permission_mode',?)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![mode.as_str()],
        );
    }

    /// Record a grant. `scope` is chat|workspace|global; ids are filled
    /// according to scope (workspace scope requires workspace_id).
    pub fn add_grant(
        &self,
        category: &str,
        scope: &str,
        conv_id: Option<i64>,
        workspace_id: Option<i64>,
    ) -> Result<i64, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO grants(category,scope,conv_id,workspace_id,created_at)
             VALUES(?,?,?,?,?)",
            params![category, scope, conv_id, workspace_id, Self::now()],
        )
        .map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    /// True when `category` is covered by an active grant visible from the
    /// given conversation/workspace context.
    pub fn is_granted(
        &self,
        category: &str,
        conv_id: i64,
        workspace_id: Option<i64>,
    ) -> bool {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let now = Self::now();
        conn.query_row(
            "SELECT COUNT(*) FROM grants
             WHERE category=?1 AND revoked=0
               AND (expires_at IS NULL OR expires_at > ?2)
               AND (scope='global'
                    OR (scope='chat' AND conv_id=?3)
                    OR (scope='workspace' AND workspace_id IS NOT NULL AND workspace_id=?4))",
            params![category, now, conv_id, workspace_id],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
            > 0
    }

    /// All categories of `analysis` must be granted for a compound command
    /// to auto-pass; single-category commands need their one category.
    pub fn all_categories_granted(
        &self,
        analysis: &Analysis,
        conv_id: i64,
        workspace_id: Option<i64>,
    ) -> bool {
        analysis
            .categories
            .iter()
            .all(|c| self.is_granted(c, conv_id, workspace_id))
    }

    pub fn list_grants(&self, include_revoked: bool) -> Result<Vec<Grant>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id,category,scope,conv_id,workspace_id,created_at,revoked
                 FROM grants
                 WHERE (?1=1 OR revoked=0)
                 ORDER BY id DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![if include_revoked { 1 } else { 0 }], |r| {
                Ok(Grant {
                    id: r.get(0)?,
                    category: r.get(1)?,
                    scope: r.get(2)?,
                    conv_id: r.get(3)?,
                    workspace_id: r.get(4)?,
                    created_at: r.get(5)?,
                    revoked: r.get::<_, i64>(6)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn revoke_grant(&self, id: i64) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute("UPDATE grants SET revoked=1 WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(n > 0)
    }
}

// ---------------------------------------------------------------------------
// Decision logic (pure — unit tested)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    Allow,
    /// Needs user approval; carries a human-readable reason.
    Ask(String),
    /// Hard deny — denylisted command, approval cannot override.
    Deny(String),
}

/// Decide what happens to a command under `mode`, given its analysis and
/// whether persistent grants already cover every category.
pub fn decide(mode: PermissionMode, analysis: &Analysis, granted: bool) -> Decision {
    if let Some(reason) = &analysis.denied {
        return Decision::Deny(reason.clone());
    }
    if granted {
        return Decision::Allow;
    }
    match mode {
        PermissionMode::Bypass => Decision::Allow,
        PermissionMode::Ask => Decision::Ask(format!(
            "Ask mode: approval required ({})",
            analysis.max_risk.label()
        )),
        PermissionMode::Standard => match analysis.max_risk {
            Risk::Denied => unreachable!(),
            Risk::Safe | Risk::Moderate => Decision::Allow,
            Risk::Sensitive => Decision::Ask(format!(
                "Sensitive command ({})",
                analysis.categories.join(", ")
            )),
        },
    }
}

// ---------------------------------------------------------------------------
// Approval flow (mirrors ask_user: emit event, wait on oneshot)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ApprovalRequest {
    pub request_id: String,
    pub command: String,
    /// Short explanation shown to the user.
    pub explanation: String,
    /// "safe" | "moderate" | "sensitive" | "denied"
    pub risk: String,
    pub categories: Vec<String>,
    /// Per-segment breakdown for compound commands.
    pub segments: Vec<SegmentInfo>,
    pub conversation_id: i64,
    pub project_id: Option<i64>,
    /// Whether a workspace is active (enables the workspace grant option).
    pub has_workspace: bool,
    /// Compound commands can only be approved once — never persisted.
    pub compound: bool,
    /// Optional detail block shown to the user before deciding: absolute
    /// path, proposed content or diff for file-mutating tools.
    #[serde(default)]
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SegmentInfo {
    pub command: String,
    pub category: String,
    pub risk: String,
}

/// What the user answered.
#[derive(Debug, Clone)]
pub struct ApprovalAnswer {
    pub approved: bool,
    /// "once" | "chat" | "workspace" | "global"
    pub scope: String,
}

struct Waiter {
    tx: tokio::sync::oneshot::Sender<ApprovalAnswer>,
}

fn waiters() -> &'static Mutex<std::collections::HashMap<String, Waiter>> {
    static W: OnceLock<Mutex<std::collections::HashMap<String, Waiter>>> = OnceLock::new();
    W.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

static MAIN_WINDOW: OnceLock<tauri::Window> = OnceLock::new();

fn main_window() -> Option<tauri::Window> {
    MAIN_WINDOW.get().cloned()
}

/// Called once from main setup so approvals can emit events without
/// threading a Window through every executor call.
pub fn init_app_handle(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(win) = app.get_window("main") {
        let _ = MAIN_WINDOW.set(win);
    }
}

/// Emit an event on the main window from deep code paths that have no
/// AppHandle (e.g. LlamaClient::stop_server). No-op before setup.
pub fn emit_main_event(event: &str, payload: &str) {
    if let Some(win) = main_window() {
        let _ = win.emit(event, payload);
    }
}

/// Tauri command: frontend submits the user's approval decision.
#[tauri::command]
pub fn submit_approval_response(
    request_id: String,
    approved: bool,
    scope: Option<String>,
) -> bool {
    let scope = scope.unwrap_or_else(|| "once".to_string());
    let answer = ApprovalAnswer { approved, scope };
    let waiter = waiters()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&request_id);
    match waiter {
        Some(w) => w.tx.send(answer).is_ok(),
        None => false,
    }
}

/// Ask the user to approve `request`. Waits up to `timeout` or until the
/// generation is cancelled. Returns the answer, or `None` on timeout/cancel.
pub async fn request_approval(
    request: ApprovalRequest,
    timeout: std::time::Duration,
) -> Option<ApprovalAnswer> {
    let request_id = request.request_id.clone();
    let (tx, rx) = tokio::sync::oneshot::channel();
    waiters()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(request_id.clone(), Waiter { tx });

    let emitted = main_window()
        .map(|win| win.emit("approval_request", &request).is_ok())
        .unwrap_or(false);

    if !emitted {
        waiters()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&request_id);
        return None;
    }

    let result = tokio::time::timeout(timeout, rx).await;
    if result.is_err() {
        waiters()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&request_id);
        if let Some(win) = main_window() {
            let _ = win.emit(
                "approval_resolved",
                serde_json::json!({ "request_id": request_id, "answered": false }),
            );
        }
    }
    result.ok().and_then(|r| r.ok())
}

// ---------------------------------------------------------------------------
// Central authorization entry point — THE funnel for every command
// ---------------------------------------------------------------------------

/// Authorize a shell command for `conv_id`. Returns `Ok(())` when the
/// command may run; `Err(reason)` carries a model-facing explanation.
///
/// - Denylisted commands always fail, in every mode.
/// - `ask` mode requires approval for every command.
/// - `standard` auto-allows safe/moderate, asks for sensitive.
/// - `bypass` auto-allows everything except denylisted.
/// - Persistent grants (chat/workspace/global, per category) short-circuit
///   the mode logic in every mode.
pub async fn authorize_command(
    db: &crate::core::Database,
    conv_id: i64,
    command: &str,
    explanation: &str,
) -> Result<(), String> {
    let store = PermissionStore::global();
    let mode = store.get_mode();

    let analysis = classifier::analyze(command);

    // Resolve workspace for grant scoping (best effort).
    let workspace_id = db
        .get_workspace_for_conversation(conv_id)
        .ok()
        .flatten()
        .map(|w| w.id);

    let granted = store.all_categories_granted(&analysis, conv_id, workspace_id);
    match decide(mode, &analysis, granted) {
        Decision::Allow => Ok(()),
        Decision::Deny(reason) => {
            // Interpreter/download denials are the most common dead-ends:
            // the model retries the same class of command unless the error
            // tells it what to do instead.
            let hint = if reason.contains("powershell")
                || reason.contains("pwsh")
                || reason.contains("bash")
                || reason.contains("cmd")
                || reason.contains("wscript")
                || reason.contains("cscript")
                || reason.contains("mshta")
            {
                " Script interpreters are blocked for security. Do not retry them — use the dedicated tools instead (read_file, write_file, edit_file, search_in_files, list_files) or a plain system command."
            } else if reason.contains("git") || reason.contains("curl") || reason.contains("wget") {
                " This command is blocked for security. Do not retry it — use the dedicated tools or another approach."
            } else {
                ""
            };
            Err(format!("Blocked by security policy: {}{}", reason, hint))
        }
        Decision::Ask(reason) => {
            let request = ApprovalRequest {
                request_id: format!(
                    "appr-{}-{}",
                    conv_id,
                    chrono::Utc::now().timestamp_millis()
                ),
                command: command.to_string(),
                explanation: if explanation.is_empty() {
                    reason.clone()
                } else {
                    explanation.to_string()
                },
                risk: analysis.max_risk.label().to_string(),
                categories: analysis.categories.clone(),
                segments: analysis
                    .segments
                    .iter()
                    .map(|s| SegmentInfo {
                        command: s.raw.clone(),
                        category: s.category.clone(),
                        risk: s.risk.label().to_string(),
                    })
                    .collect(),
                conversation_id: conv_id,
                project_id: None,
                has_workspace: workspace_id.is_some(),
                compound: analysis.is_compound(),
                preview: None,
            };

            let answer = request_approval(request, std::time::Duration::from_secs(600)).await;
            match answer {
                Some(a) if a.approved => {
                    // Persist the grant — but only for single-category
                    // commands: a compound command must never widen into a
                    // blanket category permission.
                    if !analysis.is_compound() && a.scope != "once" {
                        let scope = match a.scope.as_str() {
                            "chat" => "chat",
                            "workspace" if workspace_id.is_some() => "workspace",
                            "global" => "global",
                            _ => "chat",
                        };
                        for cat in &analysis.categories {
                            let _ = store.add_grant(
                                cat,
                                scope,
                                if scope == "chat" { Some(conv_id) } else { None },
                                if scope == "workspace" { workspace_id } else { None },
                            );
                        }
                    }
                    Ok(())
                }
                Some(_) => Err("Command refused by user".to_string()),
                None => Err("Approval request timed out or was cancelled".to_string()),
            }
        }
    }
}

/// Authorize a file-mutating AI tool call (write_file, edit_file,
/// create_directory, delete_path). Active only in Code mode:
/// - `ask` permission level → approval for every file mutation.
/// - `standard` → approval too (file mutations are always "sensitive").
/// - `bypass` → allowed (FileSafety backup/trash still applies).
/// Grants are stored under the tool name as category, so "always allow
/// write_file on this chat" works like command categories.
pub async fn authorize_file_tool(
    db: &crate::core::Database,
    conv_id: i64,
    tool_name: &str,
    summary: &str,
    preview: Option<String>,
) -> Result<(), String> {
    let store = PermissionStore::global();
    let mode = store.get_mode();
    if mode == PermissionMode::Bypass {
        return Ok(());
    }

    let workspace_id = db
        .get_workspace_for_conversation(conv_id)
        .ok()
        .flatten()
        .map(|w| w.id);

    if store.is_granted(tool_name, conv_id, workspace_id) {
        return Ok(());
    }

    let request = ApprovalRequest {
        request_id: format!(
            "appr-{}-{}",
            conv_id,
            chrono::Utc::now().timestamp_millis()
        ),
        command: summary.to_string(),
        explanation: format!("The assistant wants to {}", tool_name.replace('_', " ")),
        risk: "sensitive".to_string(),
        categories: vec![tool_name.to_string()],
        segments: vec![SegmentInfo {
            command: summary.to_string(),
            category: tool_name.to_string(),
            risk: "sensitive".to_string(),
        }],
        conversation_id: conv_id,
        project_id: None,
        has_workspace: workspace_id.is_some(),
        compound: false,
        preview,
    };

    let request_id = request.request_id.clone();
    match request_approval(request, std::time::Duration::from_secs(600)).await {
        Some(a) if a.approved => {
            if a.scope != "once" {
                let scope = match a.scope.as_str() {
                    "chat" => "chat",
                    "workspace" if workspace_id.is_some() => "workspace",
                    "global" => "global",
                    _ => "chat",
                };
                let _ = store.add_grant(
                    tool_name,
                    scope,
                    if scope == "chat" { Some(conv_id) } else { None },
                    if scope == "workspace" { workspace_id } else { None },
                );
            }
            let _ = request_id;
            Ok(())
        }
        Some(_) => Err(format!("{} refused by user", tool_name)),
        None => Err("Approval request timed out or was cancelled".to_string()),
    }
}

// ---------------------------------------------------------------------------
// Tauri commands: mode + grant management (settings UI)
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_permission_mode() -> String {
    PermissionStore::global().get_mode().as_str().to_string()
}

#[tauri::command]
pub fn set_permission_mode(mode: String) -> Result<(), String> {
    let m = match mode.as_str() {
        "ask" => PermissionMode::Ask,
        "bypass" => PermissionMode::Bypass,
        "standard" => PermissionMode::Standard,
        other => return Err(format!("Unknown permission mode: {}", other)),
    };
    PermissionStore::global().set_mode(m);
    Ok(())
}

#[tauri::command]
pub fn list_command_permissions() -> Result<Vec<Grant>, String> {
    PermissionStore::global().list_grants(false)
}

#[tauri::command]
pub fn revoke_command_permission(id: i64) -> Result<bool, String> {
    PermissionStore::global().revoke_grant(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use classifier::analyze;

    #[test]
    fn bypass_allows_sensitive_but_never_denied() {
        let a = analyze("npm install lodash");
        assert_eq!(decide(PermissionMode::Bypass, &a, false), Decision::Allow);
        let d = analyze("rm -rf /");
        assert!(matches!(decide(PermissionMode::Bypass, &d, false), Decision::Deny(_)));
    }

    #[test]
    fn ask_mode_asks_for_everything() {
        for cmd in ["ls", "npm test", "npm install lodash"] {
            let a = analyze(cmd);
            assert!(matches!(decide(PermissionMode::Ask, &a, false), Decision::Ask(_)));
        }
    }

    #[test]
    fn standard_mode_matrix() {
        assert_eq!(
            decide(PermissionMode::Standard, &analyze("ls -la"), false),
            Decision::Allow
        );
        assert_eq!(
            decide(PermissionMode::Standard, &analyze("npm test"), false),
            Decision::Allow
        );
        assert!(matches!(
            decide(PermissionMode::Standard, &analyze("npm install lodash"), false),
            Decision::Ask(_)
        ));
        assert!(matches!(
            decide(PermissionMode::Standard, &analyze("npm install x"), false),
            Decision::Ask(_)
        ));
    }

    #[test]
    fn grants_short_circuit_every_mode() {
        let a = analyze("npm install lodash");
        for mode in [PermissionMode::Ask, PermissionMode::Standard, PermissionMode::Bypass] {
            assert_eq!(decide(mode, &a, true), Decision::Allow);
        }
        // …but never override the denylist.
        let d = analyze("shutdown /s");
        assert!(matches!(decide(PermissionMode::Bypass, &d, true), Decision::Deny(_)));
    }
}

//! Session → Auralyne conversation history (Phase 5).
//!
//! When a Free Fall session ends, its structured events become a normal
//! Auralyne conversation: the task as the user message, then a readable
//! assistant recap (objective, actions, interruptions, result). No screen
//! captures are stored — events carry text only.

use std::sync::Arc;

use anyhow::Result;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::core::Database;

use super::state::{FreefallManager, SessionEvent};

/// Build the recap text from recorded events. Kept deliberately
/// readable: objective, notable actions, interruptions, outcome.
fn summarize(events: &[SessionEvent], task_text: &str, outcome: &str) -> String {
    let mut out = String::new();
    out.push_str("**Free Fall session** — desktop agent run.\n\n");

    // Collect the meaningful lines in order.
    let mut actions: Vec<String> = Vec::new();
    let mut says: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut task_state = String::new();
    let mut task_title = String::new();
    let mut user_takeovers = 0usize;
    let mut confirms = 0usize;

    for e in events {
        let d = e.detail.clone().unwrap_or(Value::Null);
        match e.kind.as_str() {
            "task" => {
                task_title = d.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
                task_state = d.get("state").and_then(|v| v.as_str()).unwrap_or("").to_string();
            }
            "action" | "commands" => {
                if let Some(line) = d.get("line").and_then(|v| v.as_str()) {
                    actions.push(shorten(line, 140));
                } else if let Some(lines) = d.get("lines").and_then(|v| v.as_array()) {
                    for l in lines.iter().filter_map(|v| v.as_str()).take(3) {
                        actions.push(shorten(l, 140));
                    }
                }
            }
            "say" => {
                if let Some(t) = d.get("text").and_then(|v| v.as_str()) {
                    says.push(t.to_string());
                }
            }
            "error" => {
                if let (Some(c), Some(m)) = (
                    d.get("code").and_then(|v| v.as_str()),
                    d.get("message").and_then(|v| v.as_str()),
                ) {
                    errors.push(format!("{c}: {}", shorten(m, 160)));
                }
            }
            "user" => {
                if d.get("state").and_then(|v| v.as_str()) == Some("takeover") {
                    user_takeovers += 1;
                }
            }
            "confirm" => confirms += 1,
            _ => {}
        }
    }

    out.push_str(&format!("**Task:** {}\n", if task_title.is_empty() { task_text } else { &task_title }));
    if !task_state.is_empty() {
        out.push_str(&format!("**Final state:** {}\n", task_state));
    }
    out.push_str(&format!("**Outcome:** {}\n", outcome));
    if user_takeovers > 0 {
        out.push_str(&format!("**User interruptions:** {user_takeovers}\n"));
    }
    if confirms > 0 {
        out.push_str(&format!("**Sensitive actions confirmed:** {confirms}\n"));
    }

    if !actions.is_empty() {
        out.push_str("\n**Actions:**\n");
        // Dedupe consecutive identical lines, cap the list.
        let mut last = String::new();
        let mut shown = 0;
        for a in actions {
            if a == last {
                continue;
            }
            last = a.clone();
            out.push_str(&format!("- {}\n", a));
            shown += 1;
            if shown >= 40 {
                out.push_str("- …\n");
                break;
            }
        }
    }
    if !says.is_empty() {
        out.push_str("\n**Agent messages:**\n");
        for s in says.iter().take(10) {
            out.push_str(&format!("- {}\n", shorten(s, 200)));
        }
    }
    if !errors.is_empty() {
        out.push_str("\n**Errors:**\n");
        for e in errors.iter().take(10) {
            out.push_str(&format!("- {}\n", e));
        }
    }
    out.push_str("\n---\nYou can continue this conversation — ask the model to continue the work or start a new Free Fall session.");
    out
}

fn shorten(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

fn conversation_title(task_text: &str) -> String {
    let first = task_text
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(60)
        .collect::<String>();
    if first.is_empty() {
        "Free Fall session".to_string()
    } else {
        format!("Free Fall — {}", first)
    }
}

/// Called by the session thread at teardown. `outcome` is the session
/// result; Ok = done, Err = stopped/failed (still recorded).
pub fn finish_session(
    app: &AppHandle,
    db: &Arc<Database>,
    mgr: &FreefallManager,
    outcome: &Result<()>,
) {
    let events = mgr.take_events();
    if events.is_empty() {
        return;
    }
    let task_text = events
        .iter()
        .find(|e| e.kind == "task_start")
        .and_then(|e| e.detail.as_ref())
        .and_then(|d| d.get("text"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // A "stop" event is only recorded on real user stops (STOP button,
    // double-Esc) — the brain never emits that kind.
    let user_stopped = events.iter().any(|e| e.kind == "stop");
    let outcome_text = match outcome {
        Ok(()) if user_stopped => "stopped by user",
        Ok(()) => "completed",
        Err(e) => {
            let m = e.to_string();
            // Only the app's own stop paths mean "by user". The brain marks
            // a task "stopped" for ANY failure (provider errors included —
            // session.py adds every non-done task to its stopped set), so
            // a bare "stopped" substring must not blame the user.
            if user_stopped || m == "stopped by user" || m.contains("Esc") {
                "stopped by user"
            } else if m.contains("stopped") {
                "stopped"
            } else {
                "failed"
            }
        }
    };

    let model_label = provision_model_label();
    let title = conversation_title(if task_text.is_empty() { "desktop task" } else { &task_text });
    let conv_id = match db.create_conversation(&title, &model_label) {
        Ok(id) => id,
        Err(e) => {
            crate::logging::log_error_backend(&format!("[FreeFall] history: create conversation failed: {}", e));
            return;
        }
    };

    // User message: what was asked.
    let user_text = if task_text.is_empty() {
        "(Free Fall session)".to_string()
    } else {
        task_text
    };
    let _ = db.add_message(conv_id, "user", &user_text, None);

    // Assistant message: the readable recap.
    let recap = summarize(&events, &user_text, outcome_text);
    let _ = db.add_message(conv_id, "assistant", &recap, None);

    crate::logging::log_info_backend(&format!(
        "[FreeFall] session history saved as conversation {}",
        conv_id
    ));
    // Tell the frontend a new conversation exists (it refetches its list).
    if let Some(w) = app.get_window("main") {
        let _ = w.emit("conversation-updated", serde_json::json!({ "id": conv_id }));
    }
}

fn provision_model_label() -> String {
    super::provision::model_label_sync()
}

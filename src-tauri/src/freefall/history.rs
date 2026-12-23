//! Session → Auralyne conversation history (Phase 5).
//!
//! When a Auralyne Flow session ends, its structured events become a normal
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
    out.push_str("**Auralyne Flow session** — desktop agent run.\n\n");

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
                    for l in lines.iter().filter_map(|v| v.as_str()).take(4) {
                        actions.push(shorten(l, 140));
                    }
                }
            }
            "tool" => {
                if let (Some(name), Some(arg)) = (
                    d.get("name").and_then(|v| v.as_str()),
                    d.get("arg").and_then(|v| v.as_str()),
                ) {
                    actions.push(shorten(&format!("tool {name}: {arg}"), 140));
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
            if shown >= 80 {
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
    out
}

/// Every instruction the user sent this session (initial task + overlay
/// follow-ups), in order.
fn user_texts(events: &[SessionEvent]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in events {
        if e.kind == "task_start" {
            if let Some(t) = e
                .detail
                .as_ref()
                .and_then(|d| d.get("text"))
                .and_then(|v| v.as_str())
            {
                let t = t.trim().to_string();
                if !t.is_empty() && out.last() != Some(&t) {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// The assistant reply: a one-line `free fall:` answer (the agent's last
/// spoken line when it said something, else the outcome) plus the full
/// run inside a collapsible block.
fn assistant_message(events: &[SessionEvent], outcome: &str) -> String {
    let last_say = events
        .iter()
        .rev()
        .find(|e| e.kind == "say")
        .and_then(|e| e.detail.as_ref())
        .and_then(|d| d.get("text"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let action_count = events
        .iter()
        .filter(|e| e.kind == "action" || e.kind == "commands" || e.kind == "tool")
        .count();
    let first_task = events
        .iter()
        .find(|e| e.kind == "task_start")
        .and_then(|e| e.detail.as_ref())
        .and_then(|d| d.get("text"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let headline = match last_say {
        Some(s) => shorten(&s, 300),
        None => match outcome {
            "completed" => "done.".to_string(),
            other => format!("{} — see details below.", other),
        },
    };
    let mut msg = format!("free fall: {}\n\n", headline);
    msg.push_str(&format!(
        "<details>\n<summary>Auralyne Flow run — {} action(s)</summary>\n\n",
        action_count
    ));
    msg.push_str(&summarize(events, &first_task, outcome));
    msg.push_str("\n</details>");
    msg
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
        "Auralyne Flow session".to_string()
    } else {
        format!("Auralyne Flow — {}", first)
    }
}

/// Write one finished task into the conversation right away: its user
/// instruction(s) as bubbles, then a `free fall:` reply with that task's
/// own collapsible run. Called mid-session on every TaskUpdated
/// done/failed/stopped so multi-task sessions read as a real conversation.
/// Returns true when something was written.
pub fn flush_task(db: &Arc<Database>, mgr: &FreefallManager, outcome: &str) -> bool {
    let events = mgr.take_events();
    if events.is_empty() {
        return false;
    }
    let conv_id = match mgr.conv_id() {
        Some(id) => id,
        None => {
            let texts = user_texts(&events);
            let first = texts.first().map(|s| s.as_str()).unwrap_or("desktop task");
            match db.create_conversation(&conversation_title(first), &provision_model_label()) {
                Ok(id) => {
                    mgr.set_conv_id(id);
                    id
                }
                Err(e) => {
                    crate::logging::log_error_backend(&format!(
                        "[FreeFall] history: create conversation failed: {}",
                        e
                    ));
                    // Put the events back is not possible (drained); still
                    // report the failure through the log.
                    return false;
                }
            }
        }
    };
    let texts = user_texts(&events);
    if texts.is_empty() {
        // Session-level events only (no instruction in this slice) — drop
        // them rather than writing an empty task recap.
        return false;
    }
    for text in &texts {
        let _ = db.add_message(conv_id, "user", text, None);
    }
    let recap = assistant_message(&events, outcome);
    let _ = db.add_message(conv_id, "assistant", &recap, None);

    // Suspected premature stop: the task "completed" but the agent's last
    // line announced more work and nothing followed. Offer to resume —
    // automatically when the user chose "always continue", otherwise via
    // the banner button in the main window.
    if outcome == "completed" {
        if let Some(say) = premature_stop_say(&events) {
            if mgr.auto_continue_enabled() && mgr.claim_auto_continue() {
                crate::logging::log_info_backend("[FreeFall] premature stop detected — auto-continuing");
                mgr.send_user_text(CONTINUE_TEXT.to_string());
            } else if mgr.continue_prompts_enabled() {
                mgr.emit(
                    "continue_prompt",
                    serde_json::json!({ "say": say, "conversation_id": conv_id }),
                );
            }
        }
    }
    // Let the open chat reload: when Flow was launched from a conversation
    // the user is watching, its recaps must appear while the session runs.
    if let Some(app) = mgr.app_handle() {
        if let Some(w) = app.get_window("main") {
            let _ = w.emit(
                "conversation-updated",
                serde_json::json!({ "id": conv_id }),
            );
        }
    }
    crate::logging::log_info_backend(&format!(
        "[FreeFall] task history flushed to conversation {} ({})",
        conv_id,
        outcome
    ));
    true
}

/// Instruction sent when the user (or auto-continue) asks the agent to
/// resume a task it stopped early. Kept in English — the brain's task
/// language is English regardless of the UI locale.
pub const CONTINUE_TEXT: &str =
    "Continue — you stopped before the task was finished. Check the screen and keep going until it is actually done.";

/// Heuristic for a premature stop: the task ended "done", real work
/// happened, and the agent's LAST spoken line announces further work
/// ("I'll now…", "next I…", "je vais…") with no command, action or tool
/// call after it. Normal completions never match: their last line is a
/// result summary, or actions followed the last say. Returns the say text
/// for the prompt banner.
fn premature_stop_say(events: &[SessionEvent]) -> Option<String> {
    let last_say = events.iter().rposition(|e| e.kind == "say")?;
    let say = events[last_say]
        .detail
        .as_ref()?
        .get("text")?
        .as_str()?
        .trim()
        .to_string();
    if say.is_empty() {
        return None;
    }
    // Any action/tool/command AFTER the last say means the agent kept
    // working past its narration — a normal run.
    let acted_after = events[last_say + 1..].iter().any(|e| {
        matches!(e.kind.as_str(), "action" | "commands" | "tool" | "result")
    });
    if acted_after {
        return None;
    }
    // The task must have actually done something (no work + a stray
    // "I'll…" is not a stopped loop).
    let worked = events
        .iter()
        .any(|e| matches!(e.kind.as_str(), "action" | "commands" | "tool"));
    if !worked {
        return None;
    }
    let lower = say.to_lowercase();
    const INTENT: &[&str] = &[
        "i'll ", "i will ", "i'm going to", "i am going to", "let me ",
        "next i", "now i", "then i", "i need to", "still need",
        "je vais", "j'ai encore", "ensuite", "prochaine étape",
    ];
    if !INTENT.iter().any(|m| lower.contains(m)) {
        return None;
    }
    Some(shorten(&say, 200))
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
    // The session thread creates the conversation up front (tool-call
    // approvals need its id); reuse it, or create one now as fallback.
    let conv_id = match mgr.conv_id() {
        Some(id) => id,
        None => {
            if events.is_empty() {
                return;
            }
            let texts = user_texts(&events);
            let first = texts.first().map(|s| s.as_str()).unwrap_or("desktop task");
            let title = conversation_title(first);
            match db.create_conversation(&title, &provision_model_label()) {
                Ok(id) => id,
                Err(e) => {
                    crate::logging::log_error_backend(&format!(
                        "[FreeFall] history: create conversation failed: {}",
                        e
                    ));
                    return;
                }
            }
        }
    };
    if events.is_empty() {
        // Session produced nothing — drop the empty conversation.
        let _ = db.delete_conversation(conv_id);
        return;
    }
    let texts = user_texts(&events);
    // A "stop" event is only recorded on real user stops (STOP button,
    // double-Esc) — the brain never emits that kind.
    let user_stopped = events.iter().any(|e| e.kind == "stop");
    let idle_ended = events
        .iter()
        .any(|e| e.kind == "end" && e.detail.as_ref().and_then(|d| d.get("reason")).and_then(|v| v.as_str()) == Some("idle_timeout"));
    let outcome_text = match outcome {
        _ if idle_ended => "idle timeout — session closed",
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

    if texts.is_empty() {
        // Every task already wrote its own user+assistant pair via
        // flush_task — only session-level events remain, nothing to add.
        crate::logging::log_info_backend(&format!(
            "[FreeFall] session ended ({}), history already flushed",
            outcome_text
        ));
        if let Some(w) = app.get_window("main") {
            let _ = w.emit(
                "freefall-session-finished",
                serde_json::json!({ "conversation_id": conv_id, "outcome": outcome_text }),
            );
            let _ = w.emit("conversation-updated", serde_json::json!({ "id": conv_id }));
        }
        return;
    }

    // One user message per instruction (right-aligned bubbles), then a
    // single assistant reply: "free fall: …" + the collapsible run detail.
    for text in &texts {
        let _ = db.add_message(conv_id, "user", text, None);
    }
    let recap = assistant_message(&events, outcome_text);
    let _ = db.add_message(conv_id, "assistant", &recap, None);

    crate::logging::log_info_backend(&format!(
        "[FreeFall] session history saved as conversation {}",
        conv_id
    ));
    // Tell the frontend a new conversation exists and which one — the
    // main window opens it once the session is over.
    if let Some(w) = app.get_window("main") {
        let _ = w.emit(
            "freefall-session-finished",
            serde_json::json!({ "conversation_id": conv_id, "outcome": outcome_text }),
        );
        let _ = w.emit("conversation-updated", serde_json::json!({ "id": conv_id }));
    }
}

fn provision_model_label() -> String {
    super::provision::model_label_sync()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(kind: &str, detail: Option<serde_json::Value>) -> SessionEvent {
        SessionEvent { at: 0.0, kind: kind.into(), detail }
    }

    fn say(text: &str) -> SessionEvent {
        ev("say", Some(json!({ "text": text })))
    }

    #[test]
    fn detects_premature_stop() {
        let events = vec![
            ev("task_start", Some(json!({ "text": "open firefox" }))),
            ev("commands", Some(json!({ "lines": ["press win"] }))),
            say("Firefox is open. I'll now navigate to Amazon."),
        ];
        assert_eq!(
            premature_stop_say(&events).as_deref(),
            Some("Firefox is open. I'll now navigate to Amazon.")
        );
    }

    #[test]
    fn normal_completion_is_not_flagged() {
        let events = vec![
            ev("task_start", Some(json!({ "text": "report" }))),
            ev("commands", Some(json!({ "lines": ["type x"] }))),
            say("I'll gather the data now."),
            ev("commands", Some(json!({ "lines": ["press return"] }))),
            say("Here is your report: 3 deals found."),
        ];
        assert!(premature_stop_say(&events).is_none());
    }

    #[test]
    fn action_after_say_clears_flag() {
        let events = vec![
            ev("task_start", Some(json!({ "text": "t" }))),
            say("I'll click the button now."),
            ev("commands", Some(json!({ "lines": ["click 100 200"] }))),
        ];
        assert!(premature_stop_say(&events).is_none());
    }

    #[test]
    fn no_work_done_is_not_flagged() {
        let events = vec![
            ev("task_start", Some(json!({ "text": "t" }))),
            say("I'll start by checking the screen."),
        ];
        assert!(premature_stop_say(&events).is_none());
    }

    #[test]
    fn french_intent_detected() {
        let events = vec![
            ev("task_start", Some(json!({ "text": "t" }))),
            ev("commands", Some(json!({ "lines": ["press win"] }))),
            say("Firefox est ouvert. Je vais maintenant chercher les promos."),
        ];
        assert!(premature_stop_say(&events).is_some());
    }

    #[test]
    fn result_line_without_intent_is_fine() {
        let events = vec![
            ev("task_start", Some(json!({ "text": "t" }))),
            ev("commands", Some(json!({ "lines": ["type x"] }))),
            say("Done — the file is saved on your desktop."),
        ];
        assert!(premature_stop_say(&events).is_none());
    }

    #[test]
    fn empty_or_missing_say_text() {
        assert!(premature_stop_say(&[]).is_none());
        let events = vec![
            ev("task_start", Some(json!({ "text": "t" }))),
            ev("commands", Some(json!({ "lines": ["x"] }))),
            ev("say", Some(json!({ "text": "   " }))),
        ];
        assert!(premature_stop_say(&events).is_none());
    }
}

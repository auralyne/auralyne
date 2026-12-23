//! Shared state for the Auralyne Flow session: phase machine, pending
//! confirmations, event log for history, and the stop flag shared with
//! the session thread.

use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use super::provision;

/// Lifecycle phases surfaced to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Extension not installed or runtime not provisioned yet.
    Idle,
    /// Downloading uv / creating the venv / installing the brain package.
    Provisioning,
    /// Brain process starting (Python boot can take a few seconds).
    Starting,
    /// Session live: observing / thinking / acting.
    Running,
    /// User activity interrupted the agent; counting down to resume.
    Paused,
    /// User pressed STOP (or Esc twice): tearing down, no auto-resume.
    Stopping,
}

impl Phase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Provisioning => "provisioning",
            Phase::Starting => "starting",
            Phase::Running => "running",
            Phase::Paused => "paused",
            Phase::Stopping => "stopping",
        }
    }
}

/// One structured session event — feeds both the overlay and, on
/// completion, the Auralyne conversation history.
#[derive(Debug, Clone, Serialize)]
pub struct SessionEvent {
    pub at: f64,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
}

/// What the overlay/status commands report.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub installed: bool,
    pub provisioned: bool,
    pub phase: Phase,
    pub phase_detail: String,
    pub task_title: String,
    pub task_state: String,
    pub label: String,
    pub label_detail: String,
    pub current_action: String,
    pub last_say: String,
    pub last_error: String,
    /// Seconds left before an interrupted agent may resume (0 = n/a).
    pub resume_in: i64,
    pub model_label: String,
    pub vision_ok: bool,
    /// True when the selected engine sends screen content off-machine
    /// (remote API provider). Loopback providers (llama-server, local
    /// gateways) count as local — the overlay only asks for consent
    /// when data actually leaves the computer.
    pub external_provider: bool,
    pub events_count: usize,
}

struct Inner {
    phase: Phase,
    phase_detail: String,
    task_title: String,
    task_state: String,
    label: String,
    label_detail: String,
    current_action: String,
    last_say: String,
    last_error: String,
    /// Pending confirm_id -> responder for `ConfirmPolicy::Ask`.
    confirm_tx: Option<std::sync::mpsc::Sender<bool>>,
    /// Overlay chat -> session thread: follow-up instructions become
    /// input.text.append (a new task in the same brain session).
    text_tx: Option<std::sync::mpsc::Sender<String>>,
    /// The Auralyne conversation this session writes into (created when
    /// the session goes live; used for tool-call permissions + history).
    conv_id: Option<i64>,
    /// Conversation + chat context the user asked Flow to continue from
    /// (set by freefall_start before the overlay compose; consumed by the
    /// next start_session).
    pending_conv_id: Option<i64>,
    pending_context: Option<String>,
    /// Bounded log of session events (history + debug).
    events: VecDeque<SessionEvent>,
    started_at: Option<Instant>,
    /// User-activity pause bookkeeping.
    last_user_activity: Option<Instant>,
    user_paused: bool,
}

/// Resume countdown computed from an already-held lock guard — `status()`
/// must NOT call `self.resume_in()` here: std Mutex is not reentrant and
/// the nested lock deadlocked the whole UI (sync command on main thread).
fn resume_in_inner(g: &Inner) -> Option<i64> {
    if !g.user_paused {
        return None;
    }
    let last = g.last_user_activity?;
    let elapsed = last.elapsed().as_secs();
    Some((15i64 - elapsed as i64).max(0))
}

pub struct FreefallManager {
    inner: Mutex<Inner>,
    /// Set by STOP / Esc×2 / errors — the session thread polls it.
    pub stop: Arc<AtomicBool>,
    /// Set when the user asked for a pause via overlay (rare; user-input
    /// pause is automatic through the OS hooks).
    pub manual_pause: Arc<AtomicBool>,
    /// Offer the "continue?" prompt when a task ends looking unfinished.
    pub continue_prompts: Arc<AtomicBool>,
    /// Resume automatically on a suspected premature stop (no prompt).
    pub auto_continue: Arc<AtomicBool>,
    /// Auto-continues already fired this session — caps the resume loop.
    pub auto_continue_count: Arc<std::sync::atomic::AtomicU32>,
    app: Mutex<Option<AppHandle>>,
}

impl FreefallManager {
    pub fn global() -> &'static FreefallManager {
        static M: OnceLock<FreefallManager> = OnceLock::new();
        M.get_or_init(|| FreefallManager {
            inner: Mutex::new(Inner {
                phase: Phase::Idle,
                phase_detail: String::new(),
                task_title: String::new(),
                task_state: String::new(),
                label: String::new(),
                label_detail: String::new(),
                current_action: String::new(),
                last_say: String::new(),
                last_error: String::new(),
                confirm_tx: None,
                text_tx: None,
                conv_id: None,
                pending_conv_id: None,
                pending_context: None,
                events: VecDeque::with_capacity(2048),
                started_at: None,
                last_user_activity: None,
                user_paused: false,
            }),
            stop: Arc::new(AtomicBool::new(false)),
            manual_pause: Arc::new(AtomicBool::new(false)),
            continue_prompts: Arc::new(AtomicBool::new(true)),
            auto_continue: Arc::new(AtomicBool::new(false)),
            auto_continue_count: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            app: Mutex::new(None),
        })
    }

    pub fn bind_app(&self, app: &AppHandle) {
        *self.app.lock().unwrap_or_else(|e| e.into_inner()) = Some(app.clone());
    }

    fn app(&self) -> Option<AppHandle> {
        self.app.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The bound AppHandle for cross-module emits (history -> main window).
    pub fn app_handle(&self) -> Option<AppHandle> {
        self.app()
    }

    pub fn set_phase(&self, phase: Phase, detail: impl Into<String>) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.phase = phase;
        g.phase_detail = detail.into();
        drop(g);
        self.emit_state();
    }

    pub fn phase(&self) -> Phase {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).phase
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.phase(),
            Phase::Provisioning | Phase::Starting | Phase::Running | Phase::Paused | Phase::Stopping
        )
    }

    /// Record a structured event (overlay + history).
    pub fn record(&self, kind: &str, detail: Value) {
        let at = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .started_at
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.events.push_back(SessionEvent {
                at,
                kind: kind.to_string(),
                detail: Some(detail.clone()),
            });
            while g.events.len() > 2048 {
                g.events.pop_front();
            }
        }
        self.emit("event", json!({ "kind": kind, "detail": detail, "at": at }));
    }

    /// Drain recorded events for history writing.
    pub fn take_events(&self) -> Vec<SessionEvent> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.events.drain(..).collect()
    }

    /// Session-level continue flags, set once at session start from the
    /// persisted settings (see agent::load_settings).
    pub fn set_continue_flags(&self, prompts: bool, auto: bool) {
        self.continue_prompts
            .store(prompts, std::sync::atomic::Ordering::SeqCst);
        self.auto_continue
            .store(auto, std::sync::atomic::Ordering::SeqCst);
        self.auto_continue_count
            .store(0, std::sync::atomic::Ordering::SeqCst);
    }

    /// True while the "continue?" prompt may be shown.
    pub fn continue_prompts_enabled(&self) -> bool {
        self.continue_prompts.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// True when premature stops should resume without asking.
    pub fn auto_continue_enabled(&self) -> bool {
        self.auto_continue.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Claim one auto-continue slot (max 3 per session so a model that
    /// always stops early cannot loop forever).
    pub fn claim_auto_continue(&self) -> bool {
        use std::sync::atomic::Ordering;
        self.auto_continue_count
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                (n < 3).then_some(n + 1)
            })
            .is_ok()
    }

    /// Push a confirm response to the session thread (freefall_confirm).
    pub fn answer_confirm(&self, approved: bool) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match g.confirm_tx.take() {
            Some(tx) => {
                let _ = tx.send(approved);
                true
            }
            None => false,
        }
    }

    /// Install the responder the session thread waits on.
    pub fn set_confirm_tx(&self, tx: std::sync::mpsc::Sender<bool>) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.confirm_tx = Some(tx);
    }

    pub fn clear_confirm(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.confirm_tx = None;
    }

    /// Install the channel the session thread drains for follow-up text.
    pub fn set_text_tx(&self, tx: std::sync::mpsc::Sender<String>) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.text_tx = Some(tx);
    }

    /// Queue a follow-up instruction for the running session. Returns
    /// false when no session thread is listening.
    pub fn send_user_text(&self, text: String) -> bool {
        let tx = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .text_tx
            .clone();
        match tx {
            Some(tx) => tx.send(text).is_ok(),
            None => false,
        }
    }

    /// The conversation this session's history lands in (0 until the
    /// session thread creates it).
    pub fn conv_id(&self) -> Option<i64> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .conv_id
    }

    pub fn set_conv_id(&self, id: i64) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.conv_id = Some(id);
    }

    /// Bind the NEXT session to an existing conversation (+ optional chat
    /// context). Consumed by start_session; cleared on reset.
    pub fn set_pending(&self, conv_id: Option<i64>, context: Option<String>) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.pending_conv_id = conv_id;
        g.pending_context = context.filter(|c| !c.trim().is_empty());
    }

    pub fn take_pending(&self) -> (Option<i64>, Option<String>) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.pending_conv_id.take(), g.pending_context.take())
    }

    /// Note real user input activity (from the session loop's monitor).
    /// Resets the 15 s resume countdown and flips the phase to Paused.
    pub fn note_user_activity(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(g.phase, Phase::Running) {
            g.user_paused = true;
            g.last_user_activity = Some(Instant::now());
            g.phase = Phase::Paused;
        } else if g.user_paused {
            g.last_user_activity = Some(Instant::now());
        }
        let paused = g.user_paused;
        let phase = g.phase;
        drop(g);
        if paused {
            self.emit("user", json!({ "state": "takeover" }));
            self.emit_state();
        }
        let _ = phase;
    }

    /// Seconds until the agent may resume after the last user activity.
    /// None when not paused.
    pub fn resume_in(&self) -> Option<i64> {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        resume_in_inner(&g)
    }

    /// Call every loop tick: flips Paused -> Running 15 s after the last
    /// user activity. The brain re-observes on fresh frames before acting,
    /// so resuming here never replays a stale action.
    pub fn tick_resume(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.user_paused && g.phase == Phase::Paused {
            if let Some(last) = g.last_user_activity {
                if last.elapsed().as_secs() >= 15 {
                    g.user_paused = false;
                    g.phase = Phase::Running;
                    drop(g);
                    self.emit("user", json!({ "state": "resumed" }));
                    self.emit_state();
                    return;
                }
            }
        }
    }

    pub fn force_running(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.user_paused = false;
        if g.phase == Phase::Paused {
            g.phase = Phase::Running;
        }
    }

    pub fn update_task(&self, title: String, state: String) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.task_title = title.clone();
            g.task_state = state.clone();
        }
        self.record("task", json!({ "title": title, "state": state }));
        self.sync_overlay_size();
    }

    pub fn update_label(&self, label: String, detail: Option<String>) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.label = label.clone();
            g.label_detail = detail.clone().unwrap_or_default();
        }
        self.record("label", json!({ "label": label, "detail": detail }));
    }

    pub fn update_action(&self, action: String) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.current_action = action.clone();
        }
        self.record("action", json!({ "line": action }));
    }

    pub fn say(&self, text: String) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.last_say = text.clone();
        }
        self.record("say", json!({ "text": text }));
    }

    /// Display-only model text (reasoning / prose) — forwarded live to the
    /// overlay feed and kept in the session event log for history.
    pub fn model_content(&self, channel: String, text: String) {
        self.record(
            "model_content",
            json!({ "channel": channel, "text": text }),
        );
    }

    pub fn error(&self, code: String, message: String) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.last_error = format!("{code}: {message}");
        }
        self.record("error", json!({ "code": code, "message": message }));
    }

    pub fn result(&self, cmd_id: String, ok: bool, error: Option<String>) {
        self.record(
            "result",
            json!({ "cmd_id": cmd_id, "ok": ok, "error": error }),
        );
    }

    /// Emit a `freefall-event` payload to every window (main + overlay).
    pub fn emit(&self, kind: &str, payload: Value) {
        if let Some(app) = self.app() {
            let mut p = payload;
            if let Value::Object(ref mut m) = p {
                m.insert("kind".into(), kind.into());
            } else {
                p = json!({ "kind": kind, "data": p });
            }
            let _ = app.emit_all("freefall-event", p);
        }
    }

    pub fn emit_state(&self) {
        let s = self.status();
        self.emit("state", serde_json::to_value(&s).unwrap_or_default());
        self.sync_overlay_size();
    }

    /// Auto-collapse the overlay to a slim bar while a task is actively
    /// running — the bar carries the live state and expands back to the
    /// full panel as soon as the task reaches a terminal state
    /// (done/failed/stopped) or the session leaves Running.
    fn sync_overlay_size(&self) {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let compact = g.phase == Phase::Running
            && !matches!(
                g.task_state.as_str(),
                "done" | "failed" | "stopped" | "error"
            );
        drop(g);
        if let Some(app) = self.app() {
            super::overlay::set_compact(&app, compact);
        }
    }

    pub fn status(&self) -> Status {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let provisioned = provision::is_provisioned_sync();
        let installed = provision::is_installed_sync();
        Status {
            installed,
            provisioned,
            phase: g.phase,
            phase_detail: g.phase_detail.clone(),
            task_title: g.task_title.clone(),
            task_state: g.task_state.clone(),
            label: g.label.clone(),
            label_detail: g.label_detail.clone(),
            current_action: g.current_action.clone(),
            last_say: g.last_say.clone(),
            last_error: g.last_error.clone(),
            resume_in: resume_in_inner(&g).unwrap_or(0),
            model_label: provision::model_label_sync(),
            vision_ok: provision::vision_ok_sync(),
            external_provider: self
                .app()
                .map(|a| Self::provider_external(&a))
                .unwrap_or(false),
            events_count: g.events.len(),
        }
    }

    /// Does the persisted engine selection send screen data off-machine?
    /// API engine + non-loopback base_url = external; everything else
    /// (local GGUF, llama-server, localhost gateways) stays private.
    fn provider_external(app: &AppHandle) -> bool {
        let Some(st) = app.try_state::<crate::core::AppState>() else {
            return false;
        };
        let Ok(sel) = st.db.get_engine_selection() else {
            return false;
        };
        if sel.kind != crate::providers::EngineKind::Api {
            return false;
        }
        let Some(pid) = sel.provider_id.as_deref() else {
            return false;
        };
        let Ok(Some(conn)) = st.db.get_api_provider(pid) else {
            return false;
        };
        conn.enabled && !Self::is_loopback_url(&conn.base_url)
    }

    fn is_loopback_url(url: &str) -> bool {
        let u = url.to_ascii_lowercase();
        u.contains("localhost")
            || u.contains("127.")
            || u.contains("::1")
            || u.contains("0.0.0.0")
    }

    /// Reset to Idle, clearing per-session fields but keeping events for
    /// history (caller drains them first via `take_events`).
    pub fn reset(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.phase = Phase::Idle;
        g.phase_detail.clear();
        g.task_title.clear();
        g.task_state.clear();
        g.label.clear();
        g.label_detail.clear();
        g.current_action.clear();
        g.last_say.clear();
        g.user_paused = false;
        g.last_user_activity = None;
        g.confirm_tx = None;
        g.text_tx = None;
        g.conv_id = None;
        g.pending_conv_id = None;
        g.pending_context = None;
        drop(g);
        self.emit_state();
    }

    pub fn begin_session(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.started_at = Some(Instant::now());
        g.events.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression: status() used to lock `inner` and then call
    /// self.resume_in() which locked it again — std Mutex is not
    /// reentrant, so every status()/emit_state() call deadlocked the
    /// calling thread (the sync freefall_status command froze the UI).
    #[test]
    fn status_does_not_deadlock() {
        let mgr = FreefallManager::global();
        // Reaching this line at all is the regression check — the old
        // code deadlocked inside status() before returning.
        let _ = mgr.status();
        mgr.emit_state(); // exercises status() through the emit path too
        mgr.set_phase(Phase::Idle, "test");
        mgr.note_user_activity();
        mgr.tick_resume();
        mgr.reset();
    }

    #[test]
    fn resume_countdown_math() {
        let mgr = FreefallManager::global();
        {
            let mut g = mgr.inner.lock().unwrap();
            g.user_paused = true;
            g.last_user_activity = Some(Instant::now());
        }
        let r = mgr.resume_in().unwrap();
        assert!((14..=15).contains(&r));
        let mut g = mgr.inner.lock().unwrap();
        g.user_paused = false;
        g.last_user_activity = None;
    }
}

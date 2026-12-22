//! Session orchestration: provision → spawn brain → run the vendored
//! Windows client in-process → stream events to the overlay → teardown.
//!
//! Everything OS-specific runs on ONE dedicated thread (COM apartment +
//! low-level hooks require it); the async side only spawns and stops.

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use tauri::{AppHandle, Manager};

use freefall_client_core::owner;
use freefall_client_core::protocol::Mode;
use freefall_client_core::safety::ConfirmPolicy;
use freefall_client_core::session::{Client, ClientConfig};
use freefall_client_core::transport::WsTransport;
use freefall_protocol::BrainEvent;
use freefall_windows::brain::StartedBrain;

use crate::core::{AppState, Database};
use std::sync::Arc;

use super::overlay;
use super::provision::{self, BrainModel};
use super::state::{FreefallManager, Phase};

const CLIENT_NAME: &str = "auralyne-freefall/0.1";
/// Frames go out about once a second — same cadence as the upstream CLI.
const FRAME_INTERVAL: Duration = Duration::from_millis(900);
/// Pump granularity: stop/user events stay responsive.
const PUMP_SLICE: Duration = Duration::from_millis(50);

/// Everything the session thread needs, resolved on the async side.
pub struct SessionPlan {
    pub brain_url: String,
    pub owner_token: String,
    pub model: BrainModel,
    pub task_text: String,
    /// `drive` moves the real pointer; `background` posts messages without
    /// focus. Drive is the default — the user asked for real desktop
    /// control and the hooks pause on any manual input.
    pub mode: Mode,
}

/// Pick a free loopback port for the brain WS server.
fn free_port() -> Result<u16> {
    let l = TcpListener::bind("127.0.0.1:0")?;
    Ok(l.local_addr()?.port())
}

/// Build the brain command: same flags as upstream `brain::command`
/// (-I isolated, exit-with-app, owner token) plus our provider config.
fn brain_command(python: &PathBuf, port: u16, token: &str, model: &BrainModel) -> Command {
    let mut cmd = Command::new(python);
    // Isolated config: an explicit --config replaces the user config
    // search path, so nothing outside this extension can reroute
    // providers, keys or safety checks.
    let config = provision::ext_dir().join("brain").join("freefall.auralyne.toml");
    cmd.args([
        "-I", "-B", "-m", "freefall.cli", "serve",
        "--host", "127.0.0.1",
        "--port", &port.to_string(),
        "--provider", &model.provider_spec,
        "--decider", &model.decider_spec,
        "--config", config.to_str().unwrap_or("freefall.auralyne.toml"),
        "--only-named-hosted",
        "--runs-dir", provision::runs_dir().to_str().unwrap_or("runs"),
    ])
    .env("FREEFALL_EXIT_WITH_APP", "1")
    .env("FREEFALL_OWNER_TOKEN", token)
    .env("FREEFALL_DATA_DIR", provision::data_dir())
    .env("FREEFALL_RUNS_DIR", provision::runs_dir())
    .env("PYTHONIOENCODING", "utf-8")
    .env("PYTHONUTF8", "1")
    // When `python` is the base interpreter (brain_python), this makes it
    // adopt the venv — same effect as running the venv redirector, but
    // without the redirector's extra child process and console window.
    .env("__PYVENV_LAUNCHER__", provision::python_exe())
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    // python.exe is a console binary — keep its window hidden; the app
    // is GUI-subsystem so a console would pop up on every launch.
    crate::core::shell::no_console(&mut cmd);
    for (k, v) in &model.env {
        cmd.env(k, v);
    }
    cmd
}

/// Start the whole session. Async side: resolves the model, spawns the
/// brain (blocking wait moved off-runtime), then hands off to the client
/// thread. Returns Err with a user-readable message on failure.
pub async fn start_session(
    app: AppHandle,
    state: &AppState,
    task_text: String,
) -> Result<()> {
    let mgr = FreefallManager::global();
    if mgr.is_active() {
        bail!("Auralyne Free Fall is already running.");
    }
    if !provision::is_installed_sync() {
        bail!("Auralyne Free Fall is not installed — install it from the Marketplace (Extensions).");
    }

    // Local engine: resolve_model awaits ensure_server_running — a
    // minutes-long model load for big GGUFs. Show progress on the overlay
    // instead of leaving the compose screen looking dead.
    let engine_is_local = matches!(
        state.db.get_engine_selection().map(|s| s.kind),
        Ok(crate::providers::EngineKind::Local)
    );
    if engine_is_local {
        mgr.set_phase(
            Phase::Starting,
            "Loading the model — large models can take a few minutes…",
        );
    }

    // Model resolution needs the engine selection + provider store.
    let model = provision::resolve_model(state).await?;
    provision::set_model_label(&model.label, model.vision_ok);
    if !model.vision_warning.is_empty() {
        mgr.record("warning", serde_json::json!({ "message": model.vision_warning }));
    }
    // Definitive vision blocker (local engine without mmproj): the
    // brain's first screenshot call would 500 anyway — surface the
    // reason on the overlay and refuse before provisioning/spawning.
    if let Some(reason) = &model.vision_blocker {
        mgr.error("vision".into(), reason.clone());
        mgr.set_phase(Phase::Idle, "");
        bail!("{}", reason);
    }

    // Runtime provisioning (uv + venv + pip install) — progress events
    // keep the overlay informed; first run is the slow one.
    {
        let app2 = app.clone();
        provision::ensure_provisioned(move |msg| {
            FreefallManager::global().set_phase(Phase::Provisioning, msg);
            let _ = app2.emit_all("freefall-event", serde_json::json!({
                "kind": "progress", "message": msg,
            }));
        })
        .await?;
    }

    mgr.set_phase(Phase::Starting, "Starting the Free Fall brain…");

    let python = provision::brain_python();
    if !python.is_file() {
        bail!("Free Fall brain is not provisioned ({} missing) — try installing the extension again.", python.display());
    }

    let port = free_port()?;
    let token = owner::random_hex().map_err(|e| anyhow::anyhow!(e))?;
    let brain_url = format!("ws://127.0.0.1:{}/v1/session", port);

    // The brain takes a few seconds to boot (Python + imports). Run the
    // blocking wait on the blocking pool so the UI stays responsive.
    let model2 = model.clone();
    let token2 = token.clone();
    let brain = tokio::task::spawn_blocking(move || {
        let cmd = brain_command(&python, port, &token2, &model2);
        let addr: std::net::SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        StartedBrain::start(cmd, addr, Duration::from_secs(90))
    })
    .await
    .map_err(|e| anyhow::anyhow!("brain spawn task failed: {}", e))?
    .map_err(|e| anyhow::anyhow!("{}", e))?;

    mgr.bind_app(&app);
    mgr.begin_session();
    mgr.stop.store(false, Ordering::SeqCst);
    mgr.manual_pause.store(false, Ordering::SeqCst);

    let plan = SessionPlan {
        brain_url,
        owner_token: token,
        model,
        task_text,
        mode: Mode::Drive,
    };

    // Show the overlay BEFORE the session thread starts capturing, and
    // get the main window out of the way (restored on teardown).
    overlay::show(&app)?;
    minimize_main(&app);

    let app2 = app.clone();
    let db2 = state.db.clone();
    std::thread::Builder::new()
        .name("auralyne-freefall-session".into())
        .spawn(move || {
            // A panic must never leave the manager stuck "running" with
            // held input: catch it, report it, and let normal teardown
            // paths (Client::drop releases held keys) run during unwind.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_client_thread(app2, db2, plan, brain)
            }));
            match result {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    crate::logging::log_error_backend(&format!("[FreeFall] session error: {}", e));
                    FreefallManager::global().error("session".into(), e.to_string());
                }
                Err(panic) => {
                    let msg = panic
                        .downcast_ref::<&str>()
                        .map(|s| s.to_string())
                        .or_else(|| panic.downcast_ref::<String>().cloned())
                        .unwrap_or_else(|| "unknown panic".into());
                    crate::logging::log_error_backend(&format!("[FreeFall] session panic: {}", msg));
                    FreefallManager::global().error("panic".into(), format!("session crashed: {}", msg));
                }
            }
        })
        .context("cannot spawn the Free Fall session thread")?;

    Ok(())
}

/// The dedicated client thread: init COM, build Windows backends, drive
/// the protocol session, emit events, tear down on stop/error/done.
fn run_client_thread(
    app: AppHandle,
    db: Arc<Database>,
    plan: SessionPlan,
    brain: StartedBrain,
) -> Result<()> {
    let mgr = FreefallManager::global();
    mgr.set_phase(Phase::Running, "Connected — observing the screen");

    #[cfg(windows)]
    let outcome = run_windows_session(&app, &db, &plan, brain, mgr);
    #[cfg(not(windows))]
    let outcome = {
        let _ = (&app, &db, &plan, brain);
        Err(anyhow::anyhow!(
            "Auralyne Free Fall currently supports Windows only."
        ))
    };

    // Teardown always runs: release held input, drain pending confirms,
    // stop the brain (StartedBrain::drop kills it), write history.
    mgr.answer_confirm(false);
    mgr.clear_confirm();
    super::history::finish_session(&app, &db, mgr, &outcome);
    overlay::hide(&app);
    restore_main_window(&app);
    mgr.reset();
    outcome.map(|_| ())
}

/// Minimize the main window while the agent works; restore on teardown.
fn minimize_main(app: &AppHandle) {
    if let Some(w) = app.get_window("main") {
        let _ = w.minimize();
    }
}

fn restore_main_window(app: &AppHandle) {
    if let Some(w) = app.get_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg(windows)]
fn run_windows_session(
    _app: &AppHandle,
    _db: &Arc<Database>,
    plan: &SessionPlan,
    mut brain: StartedBrain,
    mgr: &FreefallManager,
) -> Result<()> {
    use freefall_windows::win;

    win::init().map_err(|e| anyhow::anyhow!("win init: {}", e))?;
    let backends = win::backends(None, plan.mode == Mode::Background)
        .map_err(|e| anyhow::anyhow!("capture/input backends: {}", e))?;
    let monitor = freefall_windows::win::monitor::Monitor::start()
        .map_err(|e| anyhow::anyhow!("input monitor: {}", e))?;

    let t = WsTransport::connect(&plan.brain_url, Duration::from_secs(5))
        .map_err(|e| anyhow::anyhow!("brain connect: {}", e))?;

    let mut cfg = ClientConfig::new(CLIENT_NAME);
    cfg.mode = plan.mode;
    cfg.drive_consent = true; // the overlay consent screen IS the consent
    // Fully autonomous: the overlay consent covers the whole task, so the
    // client auto-approves confirm requests and tells the brain not to ask
    // (deny rules in the safety gate still apply).
    cfg.confirm = ConfirmPolicy::Approve;
    cfg.owner_token = Some(plan.owner_token.clone());
    cfg.platform = Some("windows".to_string());

    let mut client = Client::new(cfg, t, backends);
    client.set_user_monitor(Box::new(move || monitor.drain()));

    // Confirm requests go to the overlay and wait (bounded by the
    // brain's own countdown); timeout or STOP denies.
    client.confirm_handler = Some(Box::new(move |r: &freefall_protocol::ConfirmRequest| {
        let (tx, rx) = mpsc::channel::<bool>();
        FreefallManager::global().set_confirm_tx(tx);
        FreefallManager::global().emit(
            "confirm",
            serde_json::json!({
                "confirm_id": r.confirm_id,
                "cmd_id": r.cmd_id,
                "summary": r.summary,
                "countdown_s": r.countdown_s,
            }),
        );
        let wait = Duration::from_secs_f64(r.countdown_s.max(5.0).min(300.0));
        let approved = rx.recv_timeout(wait).unwrap_or(false);
        FreefallManager::global().clear_confirm();
        FreefallManager::global().emit(
            "confirm_resolved",
            serde_json::json!({ "confirm_id": r.confirm_id, "approved": approved }),
        );
        approved
    }));

    let created = client
        .start(Duration::from_secs(10))
        .map_err(|e| anyhow::anyhow!("session.create: {}", e))?;
    mgr.record(
        "session",
        serde_json::json!({ "session": created.session, "brain": created.brain, "provider": created.provider, "decider": created.decider }),
    );
    mgr.emit(
        "session",
        serde_json::json!({ "session": created.session, "provider": created.provider, "decider": created.decider }),
    );

    client
        .capture_once()
        .map_err(|e| anyhow::anyhow!("first capture: {}", e))?;
    client
        .send_text(&plan.task_text)
        .map_err(|e| anyhow::anyhow!("task submit: {}", e))?;
    mgr.record("task_start", serde_json::json!({ "text": plan.task_text }));

    let mut last_frame = std::time::Instant::now() - FRAME_INTERVAL;
    let mut last_log_drain = std::time::Instant::now();
    let mut brain_log_pos = 0usize;
    let mut outcome: Result<()> = Ok(());

    loop {
        if mgr.stop.load(Ordering::SeqCst) {
            outcome = Err(anyhow::anyhow!("stopped by user"));
            break;
        }
        if let Some(why) = brain.exited() {
            outcome = Err(anyhow::anyhow!(why));
            break;
        }

        // User-input monitor: Interrupt NACKs in-flight work and lets go
        // of held input; KillAll (Esc×2) ends the session. Any real user
        // event also feeds the 15 s resume countdown.
        match client.poll_user() {
            Ok(freefall_client_core::safety::Decision::KillAll) => {
                mgr.record("stop", serde_json::json!({ "reason": "escape" }));
                outcome = Err(anyhow::anyhow!("stopped: Esc pressed twice"));
                break;
            }
            Ok(freefall_client_core::safety::Decision::Interrupt) => {
                mgr.note_user_activity();
            }
            Ok(_) => {}
            Err(e) => {
                outcome = Err(anyhow::anyhow!("user monitor: {}", e));
                break;
            }
        }
        // Esc twice sets the client's stopped flag (same as KillAll).
        if client.stopped() {
            mgr.record("stop", serde_json::json!({ "reason": "escape" }));
            outcome = Ok(());
            break;
        }
        mgr.tick_resume();

        match client.pump(PUMP_SLICE) {
            Ok(Some(event)) => {
                if let Some(done) = handle_brain_event(mgr, &event) {
                    outcome = done;
                    break;
                }
            }
            Ok(None) => {}
            Err(e) => {
                outcome = Err(anyhow::anyhow!("brain session: {}", e));
                break;
            }
        }

        let now = std::time::Instant::now();
        if now.duration_since(last_frame) >= FRAME_INTERVAL {
            if let Err(e) = client.capture_once() {
                crate::logging::log_info_backend(&format!("[FreeFall] capture: {}", e));
            }
            last_frame = now;
        }
        if now.duration_since(last_log_drain) > Duration::from_secs(2) {
            for line in client.log.drain(..) {
                mgr.record("log", serde_json::json!({ "line": line }));
            }
            // Brain stdout/stderr (provider retries, warnings, crashes):
            // forward only the new tail so app.log + the overlay log stay
            // live instead of surfacing brain output only on failure.
            let lines = brain.lines();
            for line in lines.iter().skip(brain_log_pos) {
                crate::logging::log_info_backend(&format!("[FreeFall:brain] {}", line));
                mgr.record("log", serde_json::json!({ "line": format!("brain: {}", line) }));
            }
            brain_log_pos = lines.len();
            last_log_drain = now;
        }
    }

    // Last brain lines printed during teardown (final errors, tracebacks).
    for line in brain.lines().iter().skip(brain_log_pos) {
        crate::logging::log_info_backend(&format!("[FreeFall:brain] {}", line));
        mgr.record("log", serde_json::json!({ "line": format!("brain: {}", line) }));
    }

    // Results the agent produced, then guaranteed release of held input
    // (Client::drop does it too — this reports what was let go).
    for r in &client.results {
        mgr.result(
            r.cmd_id.clone(),
            r.ok,
            r.error.clone(),
        );
    }
    let released = client.release_input();
    if !released.is_empty() {
        mgr.record("released", serde_json::json!({ "keys": released }));
    }
    for hint in client.refusal_hints() {
        mgr.record("hint", serde_json::json!({ "text": hint }));
    }
    for s in &client.said {
        mgr.say(s.clone());
    }
    outcome
}

/// Translate one brain event into overlay/history emissions.
/// Returns Some(Err) when the task ended (done/failed/stopped).
fn handle_brain_event(mgr: &FreefallManager, event: &BrainEvent) -> Option<Result<()>> {
    match event {
        BrainEvent::TaskUpdated(t) => {
            mgr.update_task(t.title.clone(), t.state.clone());
            match t.state.as_str() {
                "done" => {
                    mgr.record("done", serde_json::json!({}));
                    return Some(Ok(()));
                }
                "failed" | "stopped" | "error" => {
                    return Some(Err(anyhow::anyhow!("task {}", t.state)));
                }
                _ => {}
            }
        }
        BrainEvent::Label(l) => {
            // "Listening"/"Paused" are the brain's idle labels — it emits
            // "Listening" on session start and between tasks, so they are
            // NOT terminal here (upstream only pumps during a single CLI
            // task). Real endings arrive as TaskUpdated done/failed or a
            // brain Error/disconnect.
            mgr.update_label(l.label.clone(), l.detail.clone());
        }
        BrainEvent::Commands(c) => {
            // Show the first meaningful line as the current action.
            if let Some(cmd) = c.cmds.first() {
                mgr.update_action(cmd.line.clone());
            }
            mgr.record(
                "commands",
                serde_json::json!({ "lines": c.cmds.iter().map(|w| w.line.clone()).collect::<Vec<_>>() }),
            );
        }
        BrainEvent::Say(s) => mgr.say(s.text.clone()),
        BrainEvent::ModelContent(m) => mgr.model_content(m.channel.clone(), m.text.clone()),
        BrainEvent::Error(e) => {
            mgr.error(e.code.clone(), e.message.clone());
            // A refused request before any task = terminal for this run.
            if matches!(e.code.as_str(), "bad_request" | "refused" | "no_provider") {
                return Some(Err(anyhow::anyhow!("{}: {}", e.code, e.message)));
            }
        }
        BrainEvent::ConfirmRequest(_) | BrainEvent::AxQuery(_) => {
            // Handled inside Client::handle (confirm_handler / ax reply).
        }
        BrainEvent::Other(kind) => match kind.as_str() {
            // Per-command safety-gate checks: surface them so the overlay
            // can show "checking…" instead of looking frozen mid-plan.
            "computer.safety.started" => {
                mgr.record("safety", serde_json::json!({ "state": "started" }));
            }
            "computer.safety.finished" => {
                mgr.record("safety", serde_json::json!({ "state": "finished" }));
            }
            _ => {}
        },
        BrainEvent::SessionCreated(_) => {}
    }
    None
}

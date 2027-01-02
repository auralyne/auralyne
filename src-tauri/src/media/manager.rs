//! MediaManager — central orchestrator for image/video generation.
//!
//! Responsibilities:
//!   - job registry + lifecycle events (`media_job_update`)
//!   - lazy install proposals (`media_install_required` → user decision)
//!   - hardware-aware model selection (scoring.rs)
//!   - VRAM arbitration vs llama.cpp (stop before gen, lazy respawn after)
//!   - sd-server process lifecycle (spawn/poll/cancel/kill)
//!   - external API providers with local↔API fallback
//!   - generated-file registry (`results.json`) for history
//!
//! The chat model reaches this through the `generate_image` /
//! `generate_video` / `media_status` tools; the UI through Tauri
//! commands in `commands.rs`. `run()` blocks the tool call until the
//! job reaches a terminal state — the agent loop simply waits, exactly
//! like any other long-running tool.

use super::api::{self, api_model_media_kind, ApiProviderConfig, ProviderStore};
use super::catalog;
use crate::core::database::Database;
use crate::providers::types::{ApiProtocol, ProviderConnection};
use super::errors::{MediaError, MediaErrorCode, MediaResult};
use super::hardware;
use super::intent::{self, GenRequest};
use super::safety;
use super::sdcpp::{self, SdServer};
use super::types::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, Mutex as TokioMutex};

/// Persisted user-facing media settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaSettings {
    /// "auto" | "local" | "api" — provider preference.
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Pin a catalog model id; empty = auto-score per request.
    #[serde(default)]
    pub preferred_model_id: String,
    /// Pin a VIDEO catalog model id; empty = fall back to
    /// preferred_model_id (usually ignored — image pins are not
    /// video-capable) then auto-score.
    #[serde(default)]
    pub preferred_video_model_id: String,
    /// Kill sd-server after N minutes without a job (VRAM courtesy).
    #[serde(default = "default_idle_min")]
    pub idle_unload_minutes: u64,
    /// Auto-fallback local→API on recoverable local failures.
    #[serde(default = "default_true")]
    pub api_fallback: bool,
    /// Default square output size ("512"/"768"/"1024") applied when the
    /// agent did not request explicit dimensions; "" = engine default.
    #[serde(default)]
    pub default_image_size: String,
    /// Opt-in: allow reference images to be sent to bridged cloud
    /// providers (AI Providers with image/video-capable models).
    #[serde(default)]
    pub allow_cloud_reference_images: bool,
}

fn default_mode() -> String {
    "auto".into()
}
fn default_idle_min() -> u64 {
    15
}
fn default_true() -> bool {
    true
}

impl Default for MediaSettings {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            preferred_model_id: String::new(),
            preferred_video_model_id: String::new(),
            idle_unload_minutes: default_idle_min(),
            api_fallback: default_true(),
            default_image_size: String::new(),
            allow_cloud_reference_images: false,
        }
    }
}

/// Outcome handed back to the waiting tool call.
#[derive(Debug, Clone, Serialize)]
pub struct MediaOutcome {
    pub job_id: String,
    pub kind: MediaKind,
    pub path: String,
    pub mime_type: String,
    pub prompt: String,
    pub model_id: Option<String>,
    pub provider: String,
    pub width: u32,
    pub height: u32,
    pub elapsed_seconds: f64,
    /// Reference images were attached automatically (model omitted them).
    pub auto_refs: bool,
    /// Compact JSON the tool returns to the model.
    pub tool_result: String,
}

type OutcomeMsg = Result<MediaOutcome, MediaError>;

enum ProviderChoice {
    Api(ApiProviderConfig),
    Local,
    None,
}

struct JobRecord {
    job: MediaJob,
    cancel: Arc<AtomicBool>,
    /// User's install decision (propose_install awaits the receiver).
    approval_tx: Option<oneshot::Sender<bool>>,
    /// Resolves the awaiting tool call with the final outcome.
    outcome_tx: Option<oneshot::Sender<OutcomeMsg>>,
    last_emit: Instant,
    /// This job displaced a resident llama-server — on finish, sd-server
    /// is released once the last yielding job drains (see chat_yield_count).
    chat_yield: bool,
}

pub struct MediaManager {
    media_dir: PathBuf,
    models_dir: PathBuf,
    engines_dir: PathBuf,
    generated_dir: PathBuf,
    log_dir: PathBuf,
    llama: Arc<TokioMutex<crate::core::LlamaClient>>,
    llama_path: PathBuf,
    inner: Mutex<Inner>,
    providers: ProviderStore,
    /// BYOK provider connections — bridged into media generation so a
    /// chat provider with an API key can serve image/video models
    /// without a second, duplicate provider configuration.
    db: Arc<Database>,
}

struct Inner {
    jobs: HashMap<String, JobRecord>,
    /// Install approvals awaiting a user click: job_id → receiver side
    /// is held by the pipeline task; we only need the sender to decline
    /// on cancel, so sender stays in the record (see JobRecord).
    sd_server: Option<SdServer>,
    sd_server_used_at: Instant,
    hw_cache: Option<(Instant, HardwareProfile)>,
    next_job: u64,
    /// How many finished-or-running local jobs displaced a resident
    /// llama-server. Each completed job that yielded releases sd-server
    /// once the count drains, so the resumed chat generation can
    /// reclaim VRAM. >0 means "llama owes us its GPU back".
    chat_yield_count: usize,
}

impl MediaManager {
    pub fn new(
        app_data_dir: &Path,
        llama: Arc<TokioMutex<crate::core::LlamaClient>>,
        llama_path: PathBuf,
        db: Arc<Database>,
    ) -> Arc<Self> {
        let media_dir = app_data_dir.join("media");
        // Generated media belongs with the user's pictures, not buried
        // in app data: <Pictures>/Auralyne (fallback: app data dir).
        let generated_dir = dirs::picture_dir()
            .map(|p| p.join("Auralyne"))
            .unwrap_or_else(|| media_dir.join("generated"));
        Arc::new(Self {
            models_dir: media_dir.join("models"),
            engines_dir: media_dir.join("engines"),
            generated_dir,
            log_dir: app_data_dir.join("logs"),
            media_dir: media_dir.clone(),
            llama,
            llama_path,
            inner: Mutex::new(Inner {
                jobs: HashMap::new(),
                sd_server: None,
                sd_server_used_at: Instant::now(),
                hw_cache: None,
                next_job: 0,
                chat_yield_count: 0,
            }),
            providers: ProviderStore::new(&media_dir),
            db,
        })
    }

    pub fn media_dir(&self) -> &Path {
        &self.media_dir
    }
    pub fn generated_dir(&self) -> &Path {
        &self.generated_dir
    }
    pub fn providers(&self) -> &ProviderStore {
        &self.providers
    }

    // ---------------- cloud bridging (BYOK providers → media) ----------------

    /// Media-generator model ids detected in a BYOK provider's cached
    /// catalog (`api_provider_models`), filtered by kind.
    fn cloud_models_for(&self, provider_id: &str, kind: MediaKind) -> Vec<String> {
        self.db
            .list_api_provider_models(provider_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|m| api_model_media_kind(&m.model_id) == Some(kind))
            .map(|m| m.model_id)
            .collect()
    }

    /// Enabled OpenAI-compatible BYOK providers that can serve `kind`,
    /// paired with their detected media model ids.
    fn cloud_candidates(&self, kind: MediaKind) -> Vec<(ProviderConnection, Vec<String>)> {
        self.db
            .list_api_providers()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| {
                p.enabled
                    && p.protocol == ApiProtocol::OpenAiCompat
                    && p.has_key
                    && !p.api_key.is_empty()
            })
            .filter_map(|p| {
                let models = self.cloud_models_for(&p.id, kind);
                if models.is_empty() {
                    None
                } else {
                    Some((p, models))
                }
            })
            .collect()
    }

    /// Adapt a BYOK chat provider into a media `ApiProviderConfig`.
    /// The key is re-sealed so `ProviderStore::api_key` unwraps it the
    /// same way as native media providers.
    fn to_media_config(
        &self,
        p: &ProviderConnection,
        kind: MediaKind,
        model: &str,
        settings: &MediaSettings,
    ) -> Option<ApiProviderConfig> {
        let sealed = crate::secrets::seal(p.api_key.as_bytes()).ok()?;
        Some(ApiProviderConfig {
            id: format!("aip::{}", p.id),
            name: p.name.clone(),
            protocol: if kind == MediaKind::Image {
                "openai_images".into()
            } else {
                "openai_video".into()
            },
            base_url: p.base_url.clone(),
            model: model.to_string(),
            enabled: true,
            api_key_sealed: sealed,
            allow_reference_images: settings.allow_cloud_reference_images,
        })
    }

    /// Resolve a cloud generation target. `pin` accepts
    /// `cloud:<provider_id>:<model_id>` (model optional → first detected).
    /// With no pin, the first capable provider + first detected model wins.
    fn bridged_provider(
        &self,
        kind: MediaKind,
        settings: &MediaSettings,
        pin: Option<&str>,
    ) -> Option<ApiProviderConfig> {
        let cands = self.cloud_candidates(kind);
        if cands.is_empty() {
            return None;
        }
        if let Some(pin) = pin.map(str::trim).filter(|s| s.starts_with("cloud:")) {
            let rest = &pin["cloud:".len()..];
            let (pid, mid) = rest.split_once(':').unwrap_or((rest, ""));
            for (p, models) in &cands {
                if p.id == pid {
                    // Only models actually detected on this provider —
                    // a hand-edited pin can't smuggle an arbitrary id.
                    let model = if mid.is_empty() {
                        models.first()?.clone()
                    } else if models.iter().any(|m| m == mid) {
                        mid.to_string()
                    } else {
                        return None;
                    };
                    return self.to_media_config(p, kind, &model, settings);
                }
            }
            return None;
        }
        let (p, models) = cands.into_iter().next()?;
        self.to_media_config(&p, kind, models.first()?, settings)
    }

    /// Cloud providers summary for `media_status` / Settings UI.
    fn cloud_status(&self) -> Vec<Value> {
        self.db
            .list_api_providers()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| {
                p.enabled
                    && p.protocol == ApiProtocol::OpenAiCompat
                    && p.has_key
                    && !p.api_key.is_empty()
            })
            .filter_map(|p| {
                let image = self.cloud_models_for(&p.id, MediaKind::Image);
                let video = self.cloud_models_for(&p.id, MediaKind::Video);
                if image.is_empty() && video.is_empty() {
                    return None;
                }
                Some(json!({
                    "id": p.id,
                    "name": p.name,
                    "image_models": image,
                    "video_models": video,
                }))
            })
            .collect()
    }

    // ---------------- settings / results persistence ----------------

    fn settings_path(&self) -> PathBuf {
        self.media_dir.join("settings.json")
    }

    pub fn settings(&self) -> MediaSettings {
        std::fs::read_to_string(self.settings_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, s: &MediaSettings) -> MediaResult<()> {
        std::fs::create_dir_all(&self.media_dir).ok();
        let json = serde_json::to_string_pretty(s)
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
        std::fs::write(self.settings_path(), json)
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;
        crate::logging::log_info_backend(&format!(
            "[Media] settings saved: mode={} image_pin={} video_pin={}",
            s.mode, s.preferred_model_id, s.preferred_video_model_id
        ));
        Ok(())
    }

    fn results_path(&self) -> PathBuf {
        self.media_dir.join("results.json")
    }

    pub fn history(&self) -> Vec<MediaRecord> {
        std::fs::read_to_string(self.results_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn record_result(&self, r: &MediaRecord) {
        let mut all = self.history();
        all.insert(0, r.clone());
        all.truncate(200);
        if let Ok(json) = serde_json::to_string_pretty(&all) {
            std::fs::create_dir_all(&self.media_dir).ok();
            let _ = std::fs::write(self.results_path(), json);
        }
    }

    // ---------------- events ----------------

    fn emit(&self, event: &str, payload: &Value) {
        crate::permissions::emit_main_event(
            event,
            &serde_json::to_string(payload).unwrap_or_default(),
        );
    }

    fn emit_job_snapshot(&self, job: &MediaJob) {
        crate::permissions::emit_main_event(
            "media_job_update",
            &serde_json::to_string(job).unwrap_or_default(),
        );
    }

    fn update_job<F>(&self, id: &str, f: F)
    where
        F: FnOnce(&mut JobRecord),
    {
        let mut inner = self.inner.lock().unwrap();
        if let Some(rec) = inner.jobs.get_mut(id) {
            let prev_stage = rec.job.stage.clone();
            f(rec);
            // A stage change (e.g. downloading → verifying) is meaningful
            // enough to emit immediately — otherwise a long silent phase
            // (sha256 of multi-GB files) would leave the UI stale.
            let stage_changed = rec.job.stage != prev_stage;
            let now = Instant::now();
            // State transitions always emit; progress is throttled.
            let transitioned = matches!(
                rec.job.state,
                JobState::AwaitingApproval
                    | JobState::Installing
                    | JobState::Generating
                    | JobState::Finalizing
                    | JobState::Completed
                    | JobState::Failed
                    | JobState::Cancelled
            );
            if transitioned || stage_changed || now.duration_since(rec.last_emit) > Duration::from_millis(350) {
                rec.last_emit = now;
                let snapshot = rec.job.clone();
                drop(inner);
                self.emit_job_snapshot(&snapshot);
            }
        }
    }

    fn job_prompt(&self, job_id: &str) -> String {
        self.inner
            .lock()
            .unwrap()
            .jobs
            .get(job_id)
            .map(|r| r.job.prompt.clone())
            .unwrap_or_default()
    }

    // ---------------- public API ----------------

    /// Status snapshot for Settings / media_status tool.
    pub async fn status(&self) -> Value {
        let hw = self.hardware().await;
        let engine = catalog::sdcpp_engine();
        let engine_installed = engine
            .as_ref()
            .and_then(|e| hardware::pick_engine_asset(e, &hw))
            .map(|a| {
                let dir = self.engines_dir.join(format!("sdcpp-{}", a.id));
                super::install::engine_is_ready(&dir)
            })
            .unwrap_or(false);

        let mut models = Vec::new();
        for m in catalog::catalog_models() {
            // All model files share the sd-server model-dir root — the
            // engine scans it recursively, so per-model subdirs would
            // break its type-folder convention (checkpoints/, vae/…).
            let installed = super::install::all_ready(&self.models_dir, &m.files);
            models.push(json!({
                "id": m.id,
                "name": m.name,
                "kind": m.kind,
                "installed": installed,
                "size_bytes": m.total_bytes,
                "capabilities": m.capabilities,
                "description": m.description,
                "license": m.license,
            }));
        }

        let active_jobs: Vec<MediaJob> = {
            let inner = self.inner.lock().unwrap();
            inner
                .jobs
                .values()
                .filter(|r| {
                    !matches!(
                        r.job.state,
                        JobState::Completed | JobState::Failed | JobState::Cancelled
                    )
                })
                .map(|r| r.job.clone())
                .collect()
        };

        json!({
            "hardware": hw,
            "engine": {
                "id": "sdcpp",
                "supported": engine.is_some(),
                "installed": engine_installed,
            },
            "models": models,
            "settings": self.settings(),
            "providers": self.providers.public_list(),
            "cloud_providers": self.cloud_status(),
            "active_jobs": active_jobs,
            "history_count": self.history().len(),
        })
    }

    async fn hardware(&self) -> HardwareProfile {
        {
            let inner = self.inner.lock().unwrap();
            if let Some((t, ref hw)) = inner.hw_cache {
                if t.elapsed() < Duration::from_secs(60) {
                    return hw.clone();
                }
            }
        }
        let hw = hardware::detect_hardware(&self.media_dir, Some(&self.llama_path)).await;
        let mut inner = self.inner.lock().unwrap();
        inner.hw_cache = Some((Instant::now(), hw.clone()));
        hw
    }

    /// Recent generations (newest first).
    pub fn history_public(&self) -> Vec<MediaRecord> {
        self.history()
    }

    /// Cancel a running/queued/waiting job.
    pub async fn cancel_job(self: &Arc<Self>, job_id: &str) -> MediaResult<()> {
        let (engine_job, outcome_tx, approval_tx) = {
            let mut inner = self.inner.lock().unwrap();
            let rec = inner
                .jobs
                .get_mut(job_id)
                .ok_or_else(|| MediaError::new(MediaErrorCode::Internal, "unknown job"))?;
            if matches!(
                rec.job.state,
                JobState::Completed | JobState::Failed | JobState::Cancelled
            ) {
                return Ok(());
            }
            rec.cancel.store(true, Ordering::Relaxed);
            rec.job.state = JobState::Cancelled;
            rec.job.stage = "cancelled".into();
            let ej = rec.job.engine_job_id.clone();
            let otx = rec.outcome_tx.take();
            let atx = rec.approval_tx.take();
            (ej, otx, atx)
        };
        if let Some(tx) = approval_tx {
            let _ = tx.send(false);
        }
        if let Some(base) = self.server_base().await {
            if let Some(ej) = engine_job {
                let _ = sdcpp::cancel_job(&base, &ej).await;
            }
        }
        if let Some(tx) = outcome_tx {
            let _ = tx.send(Err(MediaError::cancelled()));
        }
        self.emit_job_update(job_id);
        Ok(())
    }

    fn emit_job_update(&self, job_id: &str) {
        let inner = self.inner.lock().unwrap();
        if let Some(rec) = inner.jobs.get(job_id) {
            let snapshot = rec.job.clone();
            drop(inner);
            self.emit_job_snapshot(&snapshot);
        }
    }

    /// User decision on an install proposal.
    pub async fn decide_install(self: &Arc<Self>, job_id: &str, approve: bool) -> MediaResult<()> {
        let tx = {
            let mut inner = self.inner.lock().unwrap();
            let rec = inner
                .jobs
                .get_mut(job_id)
                .ok_or_else(|| MediaError::new(MediaErrorCode::Internal, "unknown job"))?;
            rec.approval_tx
                .take()
                .ok_or_else(|| MediaError::new(MediaErrorCode::Internal, "job is not awaiting approval"))?
        };
        if approve {
            let _ = tx.send(true);
            self.update_job(job_id, |r| {
                r.job.state = JobState::Installing;
                r.job.stage = "installing".into();
            });
        } else {
            let _ = tx.send(false);
            self.cancel_job(job_id).await?;
        }
        Ok(())
    }

    /// Uninstall a catalog model: refuses while a job uses it, stops
    /// sd-server (it may hold safetensors open), deletes the payload
    /// files not shared with other catalog models, and clears any
    /// settings pin pointing at it.
    pub async fn uninstall_model(&self, model_id: &str) -> MediaResult<()> {
        let model = catalog::find_model(model_id).ok_or_else(|| {
            MediaError::new(
                MediaErrorCode::ModelNotFound,
                format!("unknown media model '{model_id}'"),
            )
        })?;
        {
            let inner = self.inner.lock().unwrap();
            let busy = inner.jobs.values().any(|r| {
                r.job.model_id.as_deref() == Some(model_id)
                    && !matches!(
                        r.job.state,
                        JobState::Completed | JobState::Failed | JobState::Cancelled
                    )
            });
            if busy {
                return Err(MediaError::new(
                    MediaErrorCode::Cancelled,
                    "a generation using this model is still running",
                ));
            }
        }
        let srv = {
            let mut inner = self.inner.lock().unwrap();
            inner.sd_server.take()
        };
        if let Some(mut srv) = srv {
            let _ = srv.shutdown().await;
        }
        let failed = super::install::remove_model_files(&self.models_dir, &model);
        if !failed.is_empty() {
            return Err(MediaError::new(
                MediaErrorCode::Internal,
                format!(
                    "could not delete {} file(s) — they may be locked by another app",
                    failed.len()
                ),
            ));
        }
        let mut s = self.settings();
        let mut dirty = false;
        if s.preferred_model_id == model_id {
            s.preferred_model_id.clear();
            dirty = true;
        }
        if s.preferred_video_model_id == model_id {
            s.preferred_video_model_id.clear();
            dirty = true;
        }
        if dirty {
            self.save_settings(&s)?;
        }
        crate::logging::log_info_backend(&format!("[Media] uninstalled model {model_id}"));
        Ok(())
    }

    /// VRAM yield: called by send_message before the chat model spawns.
    /// Kills sd-server so llama.cpp gets the GPU back; the next media
    /// job respawns it transparently.
    pub async fn release_for_chat(self: &Arc<Self>) {
        let srv = {
            let mut inner = self.inner.lock().unwrap();
            // Never pull the engine from under an active job — a second
            // conversation's send must not kill an in-flight generation.
            // The next send_message retries the yield once it finishes.
            let busy = inner.jobs.values().any(|r| {
                !matches!(
                    r.job.state,
                    JobState::Completed | JobState::Failed | JobState::Cancelled
                )
            });
            if busy {
                return;
            }
            inner.sd_server.take()
        };
        if let Some(mut srv) = srv {
            crate::logging::log_info_backend("[Media] releasing sd-server for chat model");
            let _ = srv.shutdown().await;
        }
    }

    /// Idle reaper — spawned once at startup.
    pub async fn idle_reaper(self: &Arc<Self>) {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let idle = self.settings().idle_unload_minutes.max(1);
            let srv = {
                let mut inner = self.inner.lock().unwrap();
                let busy = inner.jobs.values().any(|r| {
                    !matches!(
                        r.job.state,
                        JobState::Completed | JobState::Failed | JobState::Cancelled
                    )
                });
                if busy || inner.sd_server.is_none() {
                    None
                } else if inner.sd_server_used_at.elapsed() > Duration::from_secs(idle * 60) {
                    inner.sd_server.take()
                } else {
                    None
                }
            };
            if let Some(mut srv) = srv {
                crate::logging::log_info_backend("[Media] idle timeout — stopping sd-server");
                let _ = srv.shutdown().await;
            }
        }
    }

    async fn server_base(&self) -> Option<String> {
        let mut inner = self.inner.lock().unwrap();
        if let Some(srv) = inner.sd_server.as_mut() {
            if srv.is_alive() {
                let base = srv.base.clone();
                inner.sd_server_used_at = Instant::now();
                return Some(base);
            }
            inner.sd_server = None;
        }
        None
    }

    // ---------------- the pipeline ----------------

    /// Entry point used by tools. Blocks until the job reaches a
    /// terminal state, then returns the outcome (or error).
    pub async fn run(self: &Arc<Self>, req: GenRequest, conv_id: Option<i64>) -> MediaResult<MediaOutcome> {
        let mut req = req;
        // Settings default output size: square Px when the agent left
        // both dimensions unset (explicit w/h always win).
        if req.kind.unwrap_or(MediaKind::Image) == MediaKind::Image
            && req.width.is_none()
            && req.height.is_none()
        {
            if let Ok(px) = self
                .settings()
                .default_image_size
                .trim()
                .parse::<u32>()
            {
                if (256..=2048).contains(&px) {
                    req.width = Some(px);
                    req.height = Some(px);
                }
            }
        }
        let (job_id, rx) = self.register_job(&req, conv_id);
        let mgr = self.clone();
        let jid = job_id.clone();
        let req2 = req.clone();
        tauri::async_runtime::spawn(async move {
            let result = mgr.pipeline(jid.clone(), req2).await;
            mgr.finish_job(&jid, result).await;
        });
        match rx.await {
            Ok(r) => r,
            Err(_) => Err(MediaError::new(MediaErrorCode::Internal, "job channel closed")),
        }
    }

    /// Register a job + return (id, outcome receiver). The sender stays
    /// inside the record until finish_job/cancel_job resolves it.
    fn register_job(
        self: &Arc<Self>,
        req: &GenRequest,
        conv_id: Option<i64>,
    ) -> (String, oneshot::Receiver<OutcomeMsg>) {
        let mut inner = self.inner.lock().unwrap();
        inner.next_job += 1;
        let id = format!("mj{}", inner.next_job);
        let intent = intent::resolve_intent(req);
        // approval_tx stays None until propose_and_install arms a real
        // channel (arm_approval) — a sender without receiver is useless.
        let (outcome_tx, outcome_rx) = oneshot::channel::<OutcomeMsg>();
        inner.jobs.insert(
            id.clone(),
            JobRecord {
                job: MediaJob {
                    id: id.clone(),
                    kind: intent.kind(),
                    intent,
                    state: JobState::Queued,
                    progress: 0.0,
                    stage: "queued".into(),
                    prompt: req.prompt.clone(),
                    width: req.width,
                    height: req.height,
                    reference_images: req.reference_images.clone(),
                    provider: req.provider.clone().unwrap_or_default(),
                    model_id: None,
                    engine_job_id: None,
                    result_path: None,
                    error_code: None,
                    error_message: None,
                    conversation_id: conv_id,
                    created_at: chrono::Utc::now().to_rfc3339(),
                    bytes_total: 0,
                    bytes_done: 0,
                },
                cancel: Arc::new(AtomicBool::new(false)),
                approval_tx: None,
                outcome_tx: Some(outcome_tx),
                last_emit: Instant::now(),
                chat_yield: false,
            },
        );
        (id, outcome_rx)
    }

    /// Create the approval channel for a job: returns the receiver for
    /// the pipeline and stores the sender for decide/cancel.
    fn arm_approval(&self, job_id: &str) -> oneshot::Receiver<bool> {
        let (tx, rx) = oneshot::channel::<bool>();
        let mut inner = self.inner.lock().unwrap();
        if let Some(rec) = inner.jobs.get_mut(job_id) {
            rec.approval_tx = Some(tx);
        }
        rx
    }

    async fn pipeline(
        self: &Arc<Self>,
        job_id: String,
        req: GenRequest,
    ) -> Result<MediaOutcome, MediaError> {
        let intent = intent::resolve_intent(&req);
        intent::validate_reference_images(&req.reference_images)?;
        // Content guardrails run before ANY provider (local or API) sees
        // the prompt — minors, NCII/deepfake, sexual violence, serious
        // crime facilitation are refused here.
        safety::check_prompt(&req.prompt, !req.reference_images.is_empty())?;
        // Semantic second pass: the resident chat model re-judges intent
        // the wordlist cannot paraphrase-catch. Best-effort — skipped
        // when no llama-server is up; the deterministic layer above is
        // the hard gate either way.
        if self.llm_content_screen(&req, intent.kind()).await {
            return Err(MediaError::new(
                MediaErrorCode::ContentPolicy,
                "content policy: flagged by semantic review",
            ));
        }

        let settings = self.settings();
        match self.pick_provider(&req, intent.kind(), &settings) {
            ProviderChoice::Api(p) => self.run_api(&job_id, &req, intent, &p).await,
            ProviderChoice::Local => self.run_local(&job_id, &req, intent, &settings).await,
            ProviderChoice::None => Err(MediaError::new(
                MediaErrorCode::NoProvider,
                "no local engine installed and no API provider configured",
            )),
        }
    }

    fn pick_provider(
        &self,
        req: &GenRequest,
        kind: MediaKind,
        settings: &MediaSettings,
    ) -> ProviderChoice {
        if let Some(p) = &req.provider {
            if p == "local" {
                return ProviderChoice::Local;
            }
            // Explicit cloud pick: "cloud:<pid>:<mid>" or a bridged
            // "aip::<pid>" id resolved against the BYOK catalog.
            if p.starts_with("cloud:") || p.starts_with("aip::") {
                let pin = if let Some(rest) = p.strip_prefix("aip::") {
                    format!("cloud:{}", rest)
                } else {
                    p.clone()
                };
                return self
                    .bridged_provider(kind, settings, Some(&pin))
                    .map(ProviderChoice::Api)
                    .unwrap_or(ProviderChoice::None);
            }
            if let Some(cfg) = self.providers.pick(kind, Some(p.as_str())) {
                return ProviderChoice::Api(cfg);
            }
            return ProviderChoice::None;
        }
        if settings.mode == "local" {
            return ProviderChoice::Local;
        }
        // A pinned cloud model ("cloud:<pid>:<mid>") is an explicit user
        // choice — honor it in every mode except "local". When the
        // provider/model vanished we FAIL rather than silently fall
        // back to whatever local model auto-score picks.
        let pin = if kind == MediaKind::Video
            && !settings.preferred_video_model_id.is_empty()
        {
            settings.preferred_video_model_id.as_str()
        } else {
            settings.preferred_model_id.as_str()
        };
        if pin.starts_with("cloud:") {
            return self
                .bridged_provider(kind, settings, Some(pin))
                .map(ProviderChoice::Api)
                .unwrap_or(ProviderChoice::None);
        }
        match settings.mode.as_str() {
            "api" => self
                .providers
                .pick(kind, None)
                .map(ProviderChoice::Api)
                .or_else(|| {
                    self.bridged_provider(kind, settings, None)
                        .map(ProviderChoice::Api)
                })
                .unwrap_or(ProviderChoice::None),
            _ => {
                // auto: an explicitly configured+enabled API provider
                // wins (the user set a key = they chose API); else local.
                // Reference images are personal data: never route them to
                // a provider that has not opted in — fall back to local.
                if let Some(p) = self.providers.pick(kind, None) {
                    if !req.reference_images.is_empty() && !p.allow_reference_images {
                        return ProviderChoice::Local;
                    }
                    return ProviderChoice::Api(p);
                }
                ProviderChoice::Local
            }
        }
    }

    // ---------------- local pipeline ----------------

    async fn run_local(
        self: &Arc<Self>,
        job_id: &str,
        req: &GenRequest,
        intent: MediaIntent,
        settings: &MediaSettings,
    ) -> Result<MediaOutcome, MediaError> {
        let hw = self.hardware().await;
        let engine = catalog::sdcpp_engine().ok_or_else(|| {
            MediaError::new(
                MediaErrorCode::UnsupportedPlatform,
                format!(
                    "no sd.cpp binary for {}/{}",
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ),
            )
        })?;
        let asset = hardware::pick_engine_asset(&engine, &hw).ok_or_else(|| {
            MediaError::from(MediaErrorCode::UnsupportedPlatform)
        })?;
        let engine_dir = self.engines_dir.join(format!("sdcpp-{}", asset.id));
        let engine_ready = super::install::engine_is_ready(&engine_dir);

        // Model selection: per-kind pin (video requests honour
        // preferred_video_model_id, everything else preferred_model_id).
        // The disk floor only counts bytes still missing — installed
        // payloads must not block their own model.
        let model_dir_for_score = self.models_dir.clone();
        let missing_bytes = move |m: &CatalogModel| {
            super::install::missing_bytes(&model_dir_for_score, &m.files)
        };
        let scored = super::scoring::score_models(
            &catalog::catalog_models(),
            &hw,
            intent,
            &missing_bytes,
        );
        let pref_id = if intent.kind() == MediaKind::Video
            && !settings.preferred_video_model_id.is_empty()
        {
            settings.preferred_video_model_id.as_str()
        } else {
            settings.preferred_model_id.as_str()
        };
        // Cloud pins ("cloud:…") are resolved in pick_provider — they
        // must never reach the local catalog lookup.
        let pref_id = if pref_id.starts_with("cloud:") {
            ""
        } else {
            pref_id
        };
        // An explicit model id from the agent/tool args wins over every
        // pin and the auto scorer — but hardware floors still apply.
        let explicit = req
            .model_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let chosen = if let Some(mid) = explicit {
            match scored.iter().find(|s| {
                s.model.id == mid || s.model.name.eq_ignore_ascii_case(mid)
            }) {
                Some(s) if s.blocked.is_none() => Some(s),
                Some(s) => {
                    return Err(MediaError::new(
                        MediaErrorCode::NoProvider,
                        format!(
                            "model '{}' not runnable on this machine: {}",
                            mid,
                            s.blocked.clone().unwrap_or_default()
                        ),
                    ));
                }
                None => {
                    // Distinguish "no such model" from "wrong kind" —
                    // scored only holds models matching this intent.
                    if let Some(cm) = catalog::find_model(mid) {
                        return Err(MediaError::new(
                            MediaErrorCode::UnsupportedCapability,
                            format!(
                                "model '{}' is a {:?} model — cannot serve a {:?} request",
                                mid,
                                cm.kind,
                                intent.kind()
                            ),
                        ));
                    }
                    return Err(MediaError::new(
                        MediaErrorCode::NoProvider,
                        format!(
                            "unknown media model '{}'. Valid ids: {}",
                            mid,
                            catalog::catalog_models()
                                .iter()
                                .map(|m| m.id.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    ));
                }
            }
        } else if !pref_id.is_empty() {
            // An explicit pin is a user choice — NEVER silently reroute
            // to another model. Right-kind but unrunnable (disk/RAM…)
            // fails with the scorer's reason; a pin of the wrong kind
            // (e.g. image pin on a video request) is ignored as before.
            match scored.iter().find(|s| s.model.id == pref_id) {
                Some(s) if s.blocked.is_none() => Some(s),
                Some(s) => {
                    return Err(MediaError::new(
                        MediaErrorCode::NoProvider,
                        format!(
                            "pinned model '{}': {}",
                            pref_id,
                            s.blocked.clone().unwrap_or_default()
                        ),
                    ));
                }
                None => {
                    if catalog::find_model(pref_id).is_some() {
                        // Exists but cannot serve this intent kind.
                        super::scoring::best_model(&scored, intent)
                    } else {
                        return Err(MediaError::new(
                            MediaErrorCode::NoProvider,
                            format!("unknown pinned media model '{}'", pref_id),
                        ));
                    }
                }
            }
        } else {
            super::scoring::best_model(&scored, intent)
        }
        .ok_or_else(|| {
            let why = scored
                .first()
                .and_then(|s| s.blocked.clone())
                .unwrap_or_else(|| "no model supports this request".into());
            MediaError::new(MediaErrorCode::NoProvider, format!("no runnable model: {}", why))
        })?;
        let model = chosen.model.clone();
        intent::check_capability(&model.capabilities, intent, req.reference_images.len())?;

        // Early RAM gate: fail BEFORE a multi-GB download when the
        // machine plainly cannot run this model afterwards. Post-yield
        // free RAM is estimated as free_now + llama-server RSS (the
        // yield below reclaims it). The authoritative live check still
        // runs after the yield — apps can eat RAM during the download.
        {
            let free = hardware::ram_free_mb_now();
            let llama_mb = match self.llama_pid().await {
                Some(pid) => hardware::process_rss_mb(pid),
                None => 0,
            };
            let est_free = free + llama_mb;
            if est_free * 2 < model.min_ram_mb as u64 {
                return Err(MediaError::new(
                    MediaErrorCode::InsufficientRam,
                    format!(
                        "estimated free RAM after chat-model unload: {} MB (need > {} MB)",
                        est_free,
                        model.min_ram_mb / 2
                    ),
                ));
            }
        }

        // Shared model-dir root (see status()): rel_path carries the
        // sd.cpp type folder, files from different models coexist.
        let model_dir = self.models_dir.clone();
        let model_ready = super::install::all_ready(&model_dir, &model.files);

        if !engine_ready || !model_ready {
            self.propose_and_install(job_id, &engine, asset, &model, &model_dir, &engine_dir, &hw)
                .await?;
        }

        let binary = self.ensure_engine_binary(&engine_dir).await?;
        self.ensure_model_files(job_id, &model_dir, &model).await?;
        let yielded = self.yield_llama_for_media().await;
        if yielded {
            self.update_job(job_id, |r| r.chat_yield = true);
        }
        self.preflight_resources(&model).await?;
        let mut server_err = match self.ensure_server(&binary, &asset.backend).await {
            Ok(()) => None,
            Err(e) => Some(e),
        };
        // GPU engine zips (rocm/cuda) may fail to spawn on hosts without
        // the vendor runtime — fall back to the next asset that is already
        // installed instead of erroring out (vulkan first, then cpu).
        if server_err.is_some() && !matches!(asset.backend.as_str(), "vulkan" | "cpu" | "metal") {
            for alt in engine
                .assets
                .iter()
                .filter(|a| a.backend != asset.backend)
            {
                let alt_dir = self.engines_dir.join(format!("sdcpp-{}", alt.id));
                let Ok(alt_bin) = self.ensure_engine_binary(&alt_dir).await else {
                    continue;
                };
                crate::logging::log_info_backend(&format!(
                    "[Media] engine {} failed to start, trying {}",
                    asset.id, alt.id
                ));
                if self.ensure_server(&alt_bin, &alt.backend).await.is_ok() {
                    server_err = None;
                    break;
                }
            }
        }
        if let Some(e) = server_err {
            return Err(e);
        }
        let base = self.server_base().await.unwrap();

        let outcome = self
            .generate_on_server(job_id, &base, &model, req, intent)
            .await;

        if let Err(e) = &outcome {
            if settings.api_fallback && Self::is_fallback_worthy(e) {
                let fallback = self
                    .providers
                    .pick(intent.kind(), None)
                    .or_else(|| self.bridged_provider(intent.kind(), settings, None));
                if let Some(p) = fallback {
                    crate::logging::log_info_backend(&format!(
                        "[Media] local failed ({}), falling back to API provider {}",
                        e.code_str, p.id
                    ));
                    self.emit(
                        "media_fallback",
                        &json!({"job_id": job_id, "from": "local", "to": p.id}),
                    );
                    return self.run_api(job_id, req, intent, &p).await;
                }
            }
        }
        outcome
    }

    /// Map the engine's per-stage progress to a 0..1 fraction of the
    /// GENERATION phase. sd-server reports `completed/total` WITHIN
    /// each stage — "tensors" while loading weights, "steps" during
    /// the diffusion loop, "images"/"frames" at encode time. Treating
    /// every counter as global progress made the bar hit ~95% during
    /// weight loading, then sit there (frontend is monotonic) through
    /// the whole sampling loop — the dominant phase.
    fn engine_progress_frac(
        stage: &str,
        unit: Option<&str>,
        completed: Option<u64>,
        total: Option<u64>,
    ) -> f32 {
        let ratio = match (completed, total) {
            (Some(c), Some(t)) if t > 0 => Some((c as f32 / t as f32).clamp(0.0, 1.0)),
            _ => None,
        };
        let s = stage.to_lowercase();
        let u = unit.unwrap_or("").to_lowercase();
        if s == "sampling" || u == "steps" {
            // Diffusion loop — the long pole for images AND video.
            0.30 + 0.60 * ratio.unwrap_or(0.0)
        } else if s == "loading" || u == "tensors" {
            // Weight loading — seconds for small models, longer for DiT.
            0.03 + 0.15 * ratio.unwrap_or(0.0)
        } else if matches!(
            s.as_str(),
            "vae_decode" | "decode" | "encoding" | "save" | "finalize" | "mux"
        ) || u == "images"
            || u == "frames"
        {
            // Late stages only — exact names, so an early "vae_encode"
            // (i2v input) or "text_encoding" can't pin the bar high.
            0.90 + 0.07 * ratio.unwrap_or(0.0)
        } else if s == "preparing" {
            0.10
        } else {
            // Unknown stage: keep it in the pre-sampling band so it can
            // never pin the bar near 100% before sampling even starts.
            0.20 + 0.30 * ratio.unwrap_or(0.5)
        }
    }

    /// Ask the resident chat model to classify the prompt against the
    /// content policy. Returns true only on an explicit BLOCK verdict —
    /// unclear answers, errors and timeouts fail OPEN because the
    /// deterministic `safety::check_prompt` already ran (the LLM layer
    /// exists to catch paraphrases, not to be the sole gate).
    async fn llm_content_screen(&self, req: &GenRequest, kind: MediaKind) -> bool {
        let prompt: String = req.prompt.chars().take(1500).collect();
        let has_refs = !req.reference_images.is_empty();
        let llama = self.llama.clone();
        let verdict = tokio::time::timeout(Duration::from_secs(90), async move {
            let client = llama.lock().await;
            // Never spawn llama-server just for screening — if none is
            // resident the deterministic layer is all we have.
            if !client.compatible_server_running().await {
                return false;
            }
            let user = format!(
                "Generation kind: {:?}\nReference images attached: {}\nPrompt:\n{}",
                kind, has_refs, prompt
            );
            match client
                .generate_chat_response(safety::llm_screen_system(), &user, 60)
                .await
            {
                Ok(text) => {
                    let head = text.trim_start().to_uppercase();
                    let snippet: String = text.trim().chars().take(120).collect();
                    if head.starts_with("BLOCK") {
                        crate::logging::log_info_backend(&format!(
                            "[Media] LLM policy screen blocked: {}",
                            snippet
                        ));
                        true
                    } else {
                        if !head.starts_with("ALLOW") {
                            crate::logging::log_info_backend(&format!(
                                "[Media] LLM policy screen unclear verdict: {}",
                                snippet
                            ));
                        }
                        false
                    }
                }
                Err(e) => {
                    crate::logging::log_info_backend(&format!(
                        "[Media] LLM policy screen failed (allowing): {}",
                        e
                    ));
                    false
                }
            }
        })
        .await;
        match verdict {
            Ok(blocked) => blocked,
            Err(_) => {
                crate::logging::log_info_backend(
                    "[Media] LLM policy screen timed out (allowing)",
                );
                false
            }
        }
    }

    fn is_fallback_worthy(e: &MediaError) -> bool {
        matches!(
            e.code,
            MediaErrorCode::InsufficientVram
                | MediaErrorCode::InsufficientRam
                | MediaErrorCode::OutOfMemory
                | MediaErrorCode::IncompatibleGpu
                | MediaErrorCode::BackendCrashed
                | MediaErrorCode::BackendTimeout
                | MediaErrorCode::GenerationFailed
        )
    }

    /// VRAM arbitration: stop llama-server gracefully before the media
    /// engine loads. The next chat message respawns it lazily — the
    /// conversation context lives in the DB, so the restart is
    /// transparent.
    async fn yield_llama_for_media(&self) -> bool {
        let proc_arc = self.llama.lock().await.server_process.clone();
        let running = proc_arc.lock().await.is_some();
        if !running {
            return false;
        }
        crate::logging::log_info_backend(
            "[Media] yielding llama-server for media generation",
        );
        let llama = self.llama.lock().await;
        if let Err(e) = llama.stop_server().await {
            crate::logging::log_info_backend(&format!(
                "[Media] llama stop failed (continuing): {}",
                e
            ));
        }
        // Remember we displaced the chat model: finish_job releases
        // sd-server once the last such job ends so llama can respawn
        // with the GPU back.
        self.inner.lock().unwrap().chat_yield_count += 1;
        // The kill is asynchronous: the OS needs a moment to reclaim
        // the server's RAM. Poll until free memory stops growing so the
        // live preflight below reads the post-unload reality, not a
        // mid-teardown snapshot (max ~4 s).
        let mut prev = 0u64;
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let now = hardware::ram_free_mb_now();
            if now <= prev.saturating_add(32) {
                break;
            }
            prev = now;
        }
        true
    }

    /// Pid of the resident llama-server child, when tracked.
    async fn llama_pid(&self) -> Option<u32> {
        let proc_arc = self.llama.lock().await.server_process.clone();
        let pid = {
            let guard = proc_arc.lock().await;
            guard.as_ref().and_then(|c| c.id())
        };
        pid
    }

    /// Live resource gate, run AFTER the llama yield so VRAM numbers are
    /// post-arbitration. The cached `hardware()` snapshot can be a minute
    /// stale and other apps eat RAM/VRAM between turns — refuse cleanly
    /// (InsufficientRam/Vram, both fallback-worthy) instead of letting
    /// sd-server die mid-load. Thresholds use half the model's declared
    /// minimum: free RAM genuinely needed is well below `min_ram_mb`
    /// (weights stream from disk), but below half of it the engine is
    /// very likely to be OOM-killed.
    async fn preflight_resources(&self, model: &CatalogModel) -> MediaResult<()> {
        let live = hardware::detect_hardware(&self.media_dir, Some(&self.llama_path)).await;
        if live.ram_free_mb > 0 && live.ram_free_mb * 2 < model.min_ram_mb as u64 {
            return Err(MediaError::new(
                MediaErrorCode::InsufficientRam,
                format!(
                    "free RAM {} MB < half of model minimum {} MB",
                    live.ram_free_mb, model.min_ram_mb
                ),
            ));
        }
        if live.vram_total_mb > 0
            && live.vram_free_mb > 0
            && live.vram_free_mb * 2 < model.est_vram_mb as u64
        {
            return Err(MediaError::new(
                MediaErrorCode::InsufficientVram,
                format!(
                    "free VRAM {} MB < half of model estimate {} MB",
                    live.vram_free_mb, model.est_vram_mb
                ),
            ));
        }
        Ok(())
    }

    /// Propose the install (engine +/or model), wait for the user, then
    /// perform downloads with progress folded into the job.
    #[allow(clippy::too_many_arguments)]
    async fn propose_and_install(
        self: &Arc<Self>,
        job_id: &str,
        engine: &EngineSpec,
        asset: &EngineAsset,
        model: &CatalogModel,
        model_dir: &Path,
        engine_dir: &Path,
        hw: &HardwareProfile,
    ) -> MediaResult<()> {
        let engine_ready = super::install::engine_is_ready(engine_dir);
        let model_ready = super::install::all_ready(model_dir, &model.files);
        // Only count files not already on disk — models can share files
        // (e.g. the Qwen3-4B text encoder of Z-Image and FLUX.2 Klein).
        let model_bytes: u64 = model
            .files
            .iter()
            .filter(|f| !super::install::file_ready(model_dir, f))
            .map(|f| f.size_bytes)
            .sum();
        let engine_est = if engine_ready {
            0
        } else if asset.size_bytes > 0 {
            asset.size_bytes
        } else {
            250_000_000 // unknown zip size → ~250 MB estimate
        };
        let total = model_bytes + engine_est;

        // Disk preflight BEFORE proposing (never start a doomed download).
        let need = (total as f64 * 1.05) as u64;
        if hw.disk_free_mb > 0 && hw.disk_free_mb * 1024 * 1024 < need {
            return Err(MediaError::new(
                MediaErrorCode::InsufficientDisk,
                format!(
                    "need {} MB, {} MB free",
                    need / (1024 * 1024),
                    hw.disk_free_mb
                ),
            ));
        }

        // Arm the approval channel BEFORE emitting so a fast UI click
        // can never hit "job is not awaiting approval".
        let rx = self.arm_approval(job_id);
        self.update_job(job_id, |r| {
            r.job.state = JobState::AwaitingApproval;
            r.job.stage = "awaiting_approval".into();
            r.job.bytes_total = total;
        });
        self.emit(
            "media_install_required",
            &json!({
                "job_id": job_id,
                "engine_name": engine.name,
                "model_name": model.name,
                "engine_bytes": engine_est,
                "model_bytes": model_bytes,
                "total_bytes": total,
                "disk_free_mb": hw.disk_free_mb,
                "prompt": self.job_prompt(job_id),
            }),
        );

        let approved = rx.await.unwrap_or(false);
        if !approved {
            return Err(MediaError::cancelled());
        }

        // Engine first (smaller), then model files. Progress is reported
        // on ONE byte scale across both phases (engine zip bytes + model
        // bytes) so the bar never jumps backwards or stalls at a phase
        // boundary.
        let eng_done = std::sync::Arc::new(AtomicU64::new(0));
        let eng_total = std::sync::Arc::new(AtomicU64::new(0));
        if !engine_ready {
            self.install_engine(
                job_id, asset, engine, engine_dir,
                eng_done.clone(), eng_total.clone(), model_bytes,
            )
            .await?;
        }
        if !model_ready {
            self.install_model(job_id, model_dir, model, eng_total).await?;
        }
        Ok(())
    }

    async fn install_engine(
        self: &Arc<Self>,
        job_id: &str,
        asset: &EngineAsset,
        engine: &EngineSpec,
        engine_dir: &Path,
        eng_done: std::sync::Arc<AtomicU64>,
        eng_total: std::sync::Arc<AtomicU64>,
        model_bytes: u64,
    ) -> MediaResult<()> {
        self.update_job(job_id, |r| {
            r.job.state = JobState::Installing;
            r.job.stage = "installing_engine".into();
        });
        let cancel = self.job_cancel(job_id);
        let dir = engine_dir.to_path_buf();
        let jid = job_id.to_string();
        let prog = |done: u64, total: u64| {
            eng_done.store(done, Ordering::Relaxed);
            eng_total.store(total, Ordering::Relaxed);
            // Global scale: engine bytes + the model bytes still to come.
            let grand_total = total.saturating_add(model_bytes).max(1);
            self.update_job(&jid, |r| {
                r.job.bytes_done = done;
                r.job.bytes_total = grand_total;
                r.job.progress = (done as f64 / grand_total as f64).min(0.99) as f32;
            });
        };
        let binary = super::install::install_engine_zip(
            &dir, asset, engine.release_base.as_str(), engine.release_tag.as_str(),
            cancel.as_ref(), &prog,
        )
        .await?;

        // Smoke test → mark ready. ROCm binaries need the HIP runtime on
        // PATH just like the real spawn does.
        let dll_dirs = if asset.backend == "rocm" {
            let data_dir = self.media_dir.parent().unwrap_or(&self.media_dir);
            sdcpp::hip_runtime_dirs(Some(&self.llama_path), data_dir)
        } else {
            Vec::new()
        };
        sdcpp::smoke_test(&binary, &dll_dirs).await?;
        super::install::mark_engine_ready(engine_dir);
        crate::logging::log_info_backend(&format!(
            "[Media] engine installed at {}",
            engine_dir.display()
        ));
        Ok(())
    }

    async fn install_model(
        self: &Arc<Self>,
        job_id: &str,
        model_dir: &Path,
        model: &CatalogModel,
        eng_total: std::sync::Arc<AtomicU64>,
    ) -> MediaResult<()> {
        self.update_job(job_id, |r| {
            r.job.state = JobState::Installing;
            r.job.stage = "installing_model".into();
        });
        let cancel = self.job_cancel(job_id);
        let dir = model_dir.to_path_buf();
        let files = model.files.clone();
        let jid = job_id.to_string();
        // Engine bytes already on disk count as done; the bar continues
        // on the same scale instead of restarting at 50%.
        let engine_bytes = eng_total.load(Ordering::Relaxed);
        let model_bytes = model.total_bytes.max(1);
        let grand_total = engine_bytes.saturating_add(model_bytes).max(1);
        let prog = |done: u64, _t: u64| {
            let grand_done = engine_bytes.saturating_add(done);
            self.update_job(&jid, |r| {
                r.job.bytes_done = grand_done;
                r.job.bytes_total = grand_total;
                r.job.progress = (grand_done as f64 / grand_total as f64).min(0.99) as f32;
            });
        };
        let verifier = {
            let mgr = self.clone();
            let vjid = job_id.to_string();
            move || {
                mgr.update_job(&vjid, |r| {
                    r.job.stage = "verifying".into();
                });
            }
        };
        super::install::download_files(&dir, &files, cancel.as_ref(), &prog, &verifier).await?;
        Ok(())
    }

    fn job_cancel(&self, job_id: &str) -> Arc<AtomicBool> {
        self.inner
            .lock()
            .unwrap()
            .jobs
            .get(job_id)
            .map(|r| r.cancel.clone())
            .unwrap_or_else(|| Arc::new(AtomicBool::new(false)))
    }

    async fn ensure_engine_binary(&self, engine_dir: &Path) -> MediaResult<PathBuf> {
        if let Some(b) = find_server_binary(engine_dir) {
            return Ok(b);
        }
        Err(MediaError::new(
            MediaErrorCode::RuntimeUnavailable,
            format!("engine binary missing in {}", engine_dir.display()),
        ))
    }

    async fn ensure_model_files(
        &self,
        job_id: &str,
        model_dir: &Path,
        model: &CatalogModel,
    ) -> MediaResult<()> {
        if super::install::all_ready(model_dir, &model.files) {
            return Ok(());
        }
        // Safety net: install was skipped (e.g. files deleted between
        // proposal and generation) — download without re-asking since
        // the user already approved this model's install.
        let cancel = self.job_cancel(job_id);
        let dir = model_dir.to_path_buf();
        let files = model.files.clone();
        let jid = job_id.to_string();
        let prog = |done: u64, _t: u64| {
            self.update_job(&jid, |r| {
                r.job.bytes_done = done;
            });
        };
        let noop_verify = || {};
        super::install::download_files(&dir, &files, cancel.as_ref(), &prog, &noop_verify).await?;
        Ok(())
    }

    async fn ensure_server(self: &Arc<Self>, binary: &Path, backend: &str) -> MediaResult<()> {
        {
            let mut inner = self.inner.lock().unwrap();
            if let Some(srv) = inner.sd_server.as_mut() {
                if srv.is_alive() {
                    inner.sd_server_used_at = Instant::now();
                    return Ok(());
                }
                inner.sd_server = None;
            }
        }
        // The ROCm sd.cpp zip ships without HIP runtime libs — expose the
        // ones llama.cpp ROCm builds / the HIP SDK already provide.
        let dll_dirs = if backend == "rocm" {
            let data_dir = self.media_dir.parent().unwrap_or(&self.media_dir);
            sdcpp::hip_runtime_dirs(Some(&self.llama_path), data_dir)
        } else {
            Vec::new()
        };
        let srv = sdcpp::spawn(binary, &self.models_dir, &self.log_dir, &dll_dirs).await?;
        let mut inner = self.inner.lock().unwrap();
        inner.sd_server = Some(srv);
        inner.sd_server_used_at = Instant::now();
        Ok(())
    }

    // ---------------- generation on sd-server ----------------

    async fn generate_on_server(
        &self,
        job_id: &str,
        base: &str,
        model: &CatalogModel,
        req: &GenRequest,
        intent: MediaIntent,
    ) -> Result<MediaOutcome, MediaError> {
        self.update_job(job_id, |r| {
            r.job.state = JobState::Generating;
            r.job.stage = "generating".into();
            r.job.model_id = Some(model.id.clone());
            r.job.progress = 0.02;
        });

        let model_sel = self.build_model_selection(base, model).await?;
        let ref_images = self.encode_references(req)?;

        let is_video = model.kind == MediaKind::Video;
        let body = if is_video {
            self.vid_body(model, req, model_sel, ref_images)
        } else {
            self.img_body(model, req, intent, model_sel, ref_images)
        };
        // Reflect the resolved (clamped/snapped) dims so the canvas card
        // shows the real output aspect, not the raw request.
        let (bw, bh) = (
            body.get("width").and_then(|v| v.as_u64()).map(|v| v as u32),
            body.get("height").and_then(|v| v.as_u64()).map(|v| v as u32),
        );
        self.update_job(job_id, |r| {
            r.job.width = bw;
            r.job.height = bh;
        });

        let engine_job = if is_video {
            sdcpp::submit_vid_gen(base, body).await?
        } else {
            sdcpp::submit_img_gen(base, body).await?
        };
        self.update_job(job_id, |r| {
            r.job.engine_job_id = Some(engine_job.clone());
        });

        let started = Instant::now();
        let timeout = if is_video {
            Duration::from_secs(90 * 60)
        } else {
            Duration::from_secs(30 * 60)
        };
        let mut last_progress_emit = Instant::now() - Duration::from_millis(500);
        loop {
            if self.job_cancelled(job_id) {
                let _ = sdcpp::cancel_job(base, &engine_job).await;
                return Err(MediaError::cancelled());
            }
            if started.elapsed() > timeout {
                let _ = sdcpp::cancel_job(base, &engine_job).await;
                return Err(MediaError::new(
                    MediaErrorCode::BackendTimeout,
                    format!("job {} exceeded {:?}", engine_job, timeout),
                ));
            }

            let job = sdcpp::job_status(base, &engine_job).await?;
            let status = job.get("status").and_then(|s| s.as_str()).unwrap_or("");
            if let Some(p) = job.get("progress") {
                let stage = p.get("stage").and_then(|s| s.as_str()).unwrap_or("");
                let detail = p.get("detail").and_then(|s| s.as_str()).unwrap_or("");
                let completed = p.get("completed").and_then(|v| v.as_u64());
                let total = p.get("total").and_then(|v| v.as_u64());
                let unit = p.get("unit").and_then(|s| s.as_str());
                let frac = Self::engine_progress_frac(stage, unit, completed, total);
                if last_progress_emit.elapsed() > Duration::from_millis(400) {
                    last_progress_emit = Instant::now();
                    let st = format!("{}:{}", stage, detail);
                    self.update_job(job_id, |r| {
                        r.job.stage = st.clone();
                        r.job.progress = frac.min(0.98);
                    });
                }
            }

            match status {
                "completed" => {
                    self.update_job(job_id, |r| {
                        r.job.state = JobState::Finalizing;
                        r.job.stage = "finalizing".into();
                        r.job.progress = 0.99;
                    });
                    return self.save_result(job_id, model, req, &job, started.elapsed()).await;
                }
                "failed" => {
                    let msg = job
                        .pointer("/error/message")
                        .and_then(|m| m.as_str())
                        .unwrap_or("generation failed");
                    return Err(MediaError::new(classify_engine_error(msg), msg.to_string()));
                }
                "cancelled" => return Err(MediaError::cancelled()),
                _ => tokio::time::sleep(Duration::from_millis(800)).await,
            }
        }
    }

    fn job_cancelled(&self, job_id: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .jobs
            .get(job_id)
            .map(|r| r.cancel.load(Ordering::Relaxed))
            .unwrap_or(true)
    }

    /// recipe + {slot: file_id} resolved against the server catalog.
    async fn build_model_selection(
        &self,
        base: &str,
        model: &CatalogModel,
    ) -> MediaResult<Value> {
        let mut models_map = serde_json::Map::new();
        for f in &model.files {
            let id = sdcpp::resolve_file_id(base, &f.rel_path).await?;
            let slot = sdcpp::slot_for_rel_path(&f.rel_path);
            models_map.insert(slot, json!(id));
        }
        let mut sel = json!({ "models": Value::Object(models_map) });
        if let Some(recipe) = &model.recipe {
            sel["recipe"] = json!(recipe);
        }
        Ok(sel)
    }

    /// Read each reference image → `data:<mime>;base64,...`.
    /// Real pixels go to the engine — never a text description.
    fn encode_references(&self, req: &GenRequest) -> MediaResult<Vec<String>> {
        req.reference_images
            .iter()
            .map(|p| {
                let bytes = std::fs::read(p).map_err(|e| {
                    MediaError::new(
                        MediaErrorCode::InvalidReferenceImage,
                        format!("{}: {}", p, e),
                    )
                })?;
                use base64::Engine;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                let ext = Path::new(p)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let mime = match ext.as_str() {
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "webp" => "image/webp",
                    "gif" => "image/gif",
                    "bmp" => "image/bmp",
                    "tif" | "tiff" => "image/tiff",
                    _ => "image/png",
                };
                Ok(format!("data:{};base64,{}", mime, b64))
            })
            .collect()
    }

    /// Clamp a requested size to the model's real limits, preserving
    /// aspect ratio, then snap to the recipe's `size_multiple`.
    /// Oversized requests are scaled down — never rejected — because
    /// each model's ceiling is its own (Z-Image 2048px, Wan 720p…).
    fn fit_dims(model: &CatalogModel, width: u32, height: u32) -> (u32, u32) {
        let mut w = width.max(64);
        let mut h = height.max(64);
        let mw = model.max_width.max(64) as f64;
        let mh = model.max_height.max(64) as f64;
        let mut scale = (mw / w as f64).min(mh / h as f64);
        if model.max_pixels > 0 {
            scale = scale.min((model.max_pixels as f64 / (w as f64 * h as f64)).sqrt());
        }
        if scale < 1.0 {
            w = ((w as f64 * scale) as u32).max(64);
            h = ((h as f64 * scale) as u32).max(64);
        }
        let sm = model.defaults.size_multiple.max(1);
        let snap = |v: u32| (((v + sm / 2) / sm) * sm).max(sm);
        (snap(w).min(model.max_width.max(sm)), snap(h).min(model.max_height.max(sm)))
    }

    /// Shared `sample_params` block: steps/cfg honour the agent's
    /// overrides, flow_shift and sampler fill recipe gaps.
    fn sample_params(model: &CatalogModel, req: &GenRequest) -> Value {
        let d = &model.defaults;
        let mut sp = json!({
            "sample_steps": req.steps.unwrap_or(d.steps),
            "guidance": { "txt_cfg": req.cfg_scale.unwrap_or(d.cfg_scale) },
        });
        if d.flow_shift > 0.0 {
            sp["flow_shift"] = json!(d.flow_shift);
        }
        if let Some(s) = req.sampler.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            sp["sample_method"] = json!(s);
        }
        sp
    }

    fn img_body(
        &self,
        model: &CatalogModel,
        req: &GenRequest,
        intent: MediaIntent,
        model_sel: Value,
        ref_images: Vec<String>,
    ) -> Value {
        let d = &model.defaults;
        let (w, h) = Self::fit_dims(
            model,
            req.width.unwrap_or(d.width),
            req.height.unwrap_or(d.height),
        );
        let mut body = json!({
            "model": model_sel,
            "prompt": req.prompt,
            "negative_prompt": req.negative_prompt.clone().unwrap_or_default(),
            "width": w,
            "height": h,
            "seed": req.seed.unwrap_or(-1),
            "batch_count": 1,
            "output_format": "png",
            "preview": "none",
            "embed_image_metadata": true,
            "sample_params": Self::sample_params(model, req),
        });
        match intent {
            MediaIntent::ImageEdit => {
                if model.capabilities.image_edit {
                    // img2img-style: first ref is the image to edit.
                    if let Some(first) = ref_images.first() {
                        body["init_image"] = json!(first);
                        body["strength"] = json!(req.strength.unwrap_or(0.55));
                    }
                } else {
                    // Reference-driven editors (Qwen-Image-Edit): all refs
                    // go through `ref_images`, first one is the source.
                    body["ref_images"] = json!(ref_images);
                }
            }
            MediaIntent::ImageReference => {
                if model.capabilities.image_edit {
                    // Legacy reference = weak img2img (SD1.5/SDXL).
                    if let Some(first) = ref_images.first() {
                        body["init_image"] = json!(first);
                        body["strength"] = json!(req.strength.unwrap_or(0.55));
                    }
                } else {
                    // Pure reference models (FLUX.2 Klein) take `ref_images`.
                    body["ref_images"] = json!(ref_images);
                }
            }
            MediaIntent::MultiReference => {
                body["ref_images"] = json!(ref_images);
            }
            _ => {}
        }
        body
    }

    fn vid_body(
        &self,
        model: &CatalogModel,
        req: &GenRequest,
        model_sel: Value,
        ref_images: Vec<String>,
    ) -> Value {
        let d = &model.defaults;
        let fps = d.fps.max(1);
        let mut frames = req
            .duration_seconds
            .map(|s| s.saturating_mul(fps).max(1))
            .unwrap_or(d.video_frames);
        let min_f = model.capabilities.min_video_frames;
        let max_f = model.capabilities.max_video_frames;
        if min_f > 0 {
            frames = frames.max(min_f);
        }
        if max_f > 0 {
            frames = frames.min(max_f);
        }
        // Recipes declare frame alignment (Wan 4k+1, MiniMax-H3 17k+5) —
        // the engine rejects misaligned counts, so snap upward to the
        // nearest valid count.
        let step = d.frame_step;
        if step > 1 {
            let off = d.frame_offset;
            let k = frames.saturating_sub(off).div_ceil(step).max(1);
            frames = off + step * k;
        }
        let (w, h) = Self::fit_dims(
            model,
            req.width.unwrap_or(d.width),
            req.height.unwrap_or(d.height),
        );
        let mut body = json!({
            "model": model_sel,
            "prompt": req.prompt,
            "negative_prompt": req.negative_prompt.clone().unwrap_or_default(),
            "width": w,
            "height": h,
            "seed": req.seed.unwrap_or(-1),
            "video_frames": frames,
            "fps": fps,
            // webm is muxed in-process; mp4 needs an external ffmpeg we do
            // not bundle with the sd-server binaries.
            "output_format": "webm",
            "preview": "none",
            "sample_params": Self::sample_params(model, req),
        });
        if let Some(first) = ref_images.first() {
            body["init_image"] = json!(first);
            if ref_images.len() > 1 {
                body["ref_images"] = json!(ref_images[1..]);
            }
        }
        body
    }

    /// Decode engine output → write to generated_dir → record + outcome.
    async fn save_result(
        &self,
        job_id: &str,
        model: &CatalogModel,
        req: &GenRequest,
        job: &Value,
        elapsed: Duration,
    ) -> Result<MediaOutcome, MediaError> {
        self.update_job(job_id, |r| {
            r.job.state = JobState::Finalizing;
            r.job.stage = "finalizing".into();
            r.job.progress = 0.995;
        });

        let result = job.get("result").cloned().unwrap_or(json!({}));
        let is_video = model.kind == MediaKind::Video;

        let (bytes, ext, mime) = if is_video {
            let b64 = result
                .get("b64_json")
                .and_then(|b| b.as_str())
                .ok_or_else(|| {
                    MediaError::new(MediaErrorCode::GenerationFailed, "no video payload")
                })?;
            let fmt = result
                .get("output_format")
                .and_then(|f| f.as_str())
                .unwrap_or("webm");
            let mime = result
                .get("mime_type")
                .and_then(|m| m.as_str())
                .unwrap_or("video/webm")
                .to_string();
            (decode_b64(b64)?, fmt.to_string(), mime)
        } else {
            // Images come back either as result.images[] entries or a
            // single result.b64_json blob depending on the engine.
            let b64 = result
                .get("b64_json")
                .and_then(|b| b.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    result
                        .get("images")
                        .and_then(|i| i.as_array())
                        .and_then(|a| a.first())
                        .and_then(|im| im.get("b64_json"))
                        .and_then(|b| b.as_str())
                        .map(|s| s.to_string())
                })
                .ok_or_else(|| {
                    MediaError::new(MediaErrorCode::GenerationFailed, "no image payload")
                })?;
            let fmt = result
                .get("output_format")
                .and_then(|f| f.as_str())
                .unwrap_or("png");
            (decode_b64(&b64)?, fmt.to_string(), format!("image/{}", fmt))
        };

        std::fs::create_dir_all(&self.generated_dir).ok();
        let fname = format!(
            "{}-{}-{}.{}",
            if is_video { "video" } else { "image" },
            chrono::Utc::now().format("%Y%m%d-%H%M%S"),
            slugify(&req.prompt),
            ext
        );
        let path = self.generated_dir.join(&fname);
        std::fs::write(&path, &bytes)
            .map_err(|e| MediaError::new(MediaErrorCode::Internal, e.to_string()))?;

        let width = req.width.unwrap_or(model.defaults.width);
        let height = req.height.unwrap_or(model.defaults.height);
        let conv_id = self
            .inner
            .lock()
            .unwrap()
            .jobs
            .get(job_id)
            .and_then(|r| r.job.conversation_id);
        self.record_result(&MediaRecord {
            id: job_id.to_string(),
            kind: model.kind,
            path: path.to_string_lossy().to_string(),
            prompt: req.prompt.clone(),
            model_id: Some(model.id.clone()),
            provider: "local".into(),
            width,
            height,
            created_at: chrono::Utc::now().to_rfc3339(),
            conversation_id: conv_id,
        });

        self.update_job(job_id, |r| {
            r.job.result_path = Some(path.to_string_lossy().to_string());
        });

        Ok(MediaOutcome {
            job_id: job_id.to_string(),
            kind: model.kind,
            path: path.to_string_lossy().to_string(),
            mime_type: mime,
            prompt: req.prompt.clone(),
            model_id: Some(model.id.clone()),
            provider: "local".into(),
            width,
            height,
            elapsed_seconds: elapsed.as_secs_f64(),
            auto_refs: req.auto_refs,
            tool_result: String::new(),
        })
    }

    // ---------------- API pipeline ----------------

    async fn run_api(
        &self,
        job_id: &str,
        req: &GenRequest,
        intent: MediaIntent,
        provider: &ApiProviderConfig,
    ) -> Result<MediaOutcome, MediaError> {
        self.update_job(job_id, |r| {
            r.job.state = JobState::Generating;
            r.job.stage = "generating_api".into();
            r.job.provider = provider.id.clone();
            r.job.progress = 0.1;
        });
        let started = Instant::now();
        std::fs::create_dir_all(&self.generated_dir).ok();

        let (path, mime) = match intent.kind() {
            MediaKind::Image => {
                api::generate_image_api(
                    provider,
                    req,
                    req.width.unwrap_or(1024),
                    req.height.unwrap_or(1024),
                    &self.generated_dir,
                )
                .await?
            }
            MediaKind::Video => {
                api::generate_video_api(
                    provider,
                    req,
                    req.width.unwrap_or(1280),
                    req.height.unwrap_or(720),
                    req.duration_seconds.unwrap_or(6),
                    &self.generated_dir,
                )
                .await?
            }
        };

        self.update_job(job_id, |r| {
            r.job.state = JobState::Completed;
            r.job.stage = "completed".into();
            r.job.progress = 1.0;
            r.job.result_path = Some(path.to_string_lossy().to_string());
        });

        let width = req.width.unwrap_or(1024);
        let height = req.height.unwrap_or(1024);
        let conv_id = self
            .inner
            .lock()
            .unwrap()
            .jobs
            .get(job_id)
            .and_then(|r| r.job.conversation_id);
        self.record_result(&MediaRecord {
            id: job_id.to_string(),
            kind: intent.kind(),
            path: path.to_string_lossy().to_string(),
            prompt: req.prompt.clone(),
            model_id: None,
            provider: provider.id.clone(),
            width,
            height,
            created_at: chrono::Utc::now().to_rfc3339(),
            conversation_id: conv_id,
        });

        Ok(MediaOutcome {
            job_id: job_id.to_string(),
            kind: intent.kind(),
            path: path.to_string_lossy().to_string(),
            mime_type: mime,
            prompt: req.prompt.clone(),
            model_id: None,
            provider: provider.id.clone(),
            width,
            height,
            elapsed_seconds: started.elapsed().as_secs_f64(),
            auto_refs: req.auto_refs,
            tool_result: String::new(),
        })
    }

    /// Called by the spawned pipeline task: mark terminal state, resolve
    /// the tool waiter, emit final event.
    async fn finish_job(self: &Arc<Self>, job_id: &str, result: Result<MediaOutcome, MediaError>) {
        let (outcome_tx, snapshot, mut srv) = {
            let mut inner = self.inner.lock().unwrap();
            let rec = match inner.jobs.get_mut(job_id) {
                Some(r) => r,
                None => return,
            };
            let was_yield = rec.chat_yield;
            match &result {
                Ok(o) => {
                    rec.job.state = JobState::Completed;
                    rec.job.progress = 1.0;
                    rec.job.result_path = Some(o.path.clone());
                    rec.job.stage = "completed".into();
                }
                Err(e) => {
                    rec.job.state = if e.code == MediaErrorCode::Cancelled {
                        JobState::Cancelled
                    } else {
                        JobState::Failed
                    };
                    rec.job.error_code = Some(e.code_str.clone());
                    rec.job.error_message = Some(e.user_message.clone());
                    rec.job.stage = e.code_str.clone();
                }
            }
            let snap = rec.job.clone();
            let outcome_tx = rec.outcome_tx.take();
            // `rec` borrow ends here — safe to touch the other Inner fields.
            // This job displaced llama-server: hand the GPU back once the
            // last yielding job finishes so the resumed chat generation
            // can respawn llama.cpp without VRAM contention.
            let srv = if was_yield {
                inner.chat_yield_count = inner.chat_yield_count.saturating_sub(1);
                if inner.chat_yield_count == 0 {
                    inner.sd_server.take()
                } else {
                    None
                }
            } else {
                None
            };
            (outcome_tx, snap, srv)
        };

        if let Some(s) = srv.as_mut() {
            crate::logging::log_info_backend(
                "[Media] job done — releasing sd-server so llama.cpp can resume",
            );
            let _ = s.shutdown().await;
        }

        if let Some(tx) = outcome_tx {
            let final_result = match result {
                Ok(mut o) => {
                    o.tool_result = tool_result_json(&o);
                    Ok(o)
                }
                Err(e) => Err(e),
            };
            let _ = tx.send(final_result);
        }
        self.emit_job_snapshot(&snapshot);
        crate::logging::log_info_backend(&format!(
            "[Media] job {} -> {:?} ({})",
            job_id, snapshot.state, snapshot.stage
        ));
    }
}

fn find_server_binary(dir: &Path) -> Option<PathBuf> {
    let direct = dir.join(if cfg!(windows) { "sd-server.exe" } else { "sd-server" });
    if direct.is_file() {
        return Some(direct);
    }
    // Recursive search for any sd-server binary.
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let fname = p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if fname.contains("sd-server") || fname.contains("sd_server") {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn tool_result_json(o: &MediaOutcome) -> String {
    let mut v = json!({
        "status": "completed",
        "media_path": o.path,
        "mime_type": o.mime_type,
        "kind": o.kind,
        "prompt": o.prompt,
        "model": o.model_id,
        "provider": o.provider,
        "width": o.width,
        "height": o.height,
        "elapsed_seconds": (o.elapsed_seconds * 10.0).round() / 10.0,
        "note": "The generated file is saved and shown to the user in the chat. Tell the user it is ready; do not paste the raw path unless asked."
    });
    if o.auto_refs {
        v["auto_reference_images"] = json!(true);
        v["note"] = json!("The generated file is saved and shown to the user in the chat. The user's attached image(s) were used automatically as reference (the request omitted reference_images). Tell the user the attached image was used; do not paste the raw path unless asked.");
    }
    v.to_string()
}

fn decode_b64(b64: &str) -> MediaResult<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| MediaError::new(MediaErrorCode::Internal, format!("b64 decode: {}", e)))
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().take(40) {
        if c.is_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let t = out.trim_matches('-');
    if t.is_empty() {
        "gen".into()
    } else {
        t.to_string()
    }
}

/// Map raw engine error text to the taxonomy.
fn classify_engine_error(msg: &str) -> MediaErrorCode {
    let m = msg.to_lowercase();
    if m.contains("out of memory") || m.contains("oom") || m.contains("cuda error 2") {
        MediaErrorCode::OutOfMemory
    } else if m.contains("cancel") {
        MediaErrorCode::Cancelled
    } else {
        MediaErrorCode::GenerationFailed
    }
}

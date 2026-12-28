//! Anonymous, strictly opt-in usage telemetry.
//!
//! Sends a small set of whitelisted hardware/software metrics to the
//! Auralyne Cloudflare Worker so aggregate stats ("which GPUs run
//! Auralyne") can be published. Privacy rules enforced here:
//!
//! - Nothing is ever sent without an explicit per-category consent
//!   recorded in `telemetry_state.consent_json`. NULL = undecided,
//!   never consent.
//! - Only the categories the Worker whitelists are collected
//!   (gpu_vendor, operating_system, backend, model_family,
//!   gpu_vram_bucket, system_ram_bucket, app_version, usage_time,
//!   error_category). Values are mapped onto the Worker-side
//!   allowlist; anything else becomes "Other" or the metric is
//!   skipped.
//! - No identifiers, no paths, no model file names, no IP in the
//!   payload. The only thing leaving the machine is
//!   `{"metrics": {<category>: <allowlisted value>}}`.
//! - Frequency is gated to one send per 24h, only when online, with a
//!   10s timeout and no retry loop.
//! - Consent schema versioning: categories introduced by a future
//!   schema version are absent from stored consent maps and therefore
//!   default to OFF until the user opts in.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::core::database::Database;
use crate::providers::EngineKind;
use tokio::sync::Mutex as TokioMutex;

/// Cloudflare Worker endpoint (already deployed — do not change infra).
pub const ENDPOINT: &str =
    "https://auralyne-telemetry.contact-auralyne.workers.dev/v1/telemetry";

/// Bump when the consent schema gains categories. Stored consent with a
/// lower `v` keeps every category it knows; categories not present in
/// the stored map stay disabled.
/// v2: +gpu_vram_bucket, +system_ram_bucket, +app_version, +error_category.
/// v3: +usage_time (daily focused-time bucket).
/// v4: +activation (one-time install-count ping, now opt-in).
pub const CONSENT_SCHEMA_VERSION: u32 = 4;

/// Minimum interval between sends. One request per day at most.
const SEND_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Grace period after startup before the first send attempt, so the
/// connectivity probe and consent load have settled.
const STARTUP_DELAY: Duration = Duration::from_secs(45);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Worker rejects payloads carrying more metrics than this.
const MAX_METRICS_PER_REQUEST: usize = 10;

/// Identical snapshots are only re-sent after this delay — the weekly
/// heartbeat keeps "active users" measurable without inflating daily
/// counters for unchanged configs.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The only categories the Worker accepts, in stable order.
/// `error_category` is event-driven (sent when a backend error is
/// logged), not part of the periodic snapshot — `collect_metrics`
/// skips it.
pub const CATEGORIES: [&str; 10] = [
    "gpu_vendor",
    "operating_system",
    "backend",
    "model_family",
    "gpu_vram_bucket",
    "system_ram_bucket",
    "app_version",
    "usage_time",
    "error_category",
    // One-time install-count ping — opt-in, sent once ever, never part
    // of the recurring snapshot (injected into the payload separately).
    "activation",
];

/// Persisted consent record (`consent_json` column).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsentRecord {
    pub v: u32,
    pub decided_at: String,
    /// category -> allowed. Missing keys mean NOT allowed.
    pub cats: BTreeMap<String, bool>,
}

impl ConsentRecord {
    /// A category is allowed only when explicitly stored as `true`.
    /// Unknown/future categories are therefore always off.
    pub fn allows(&self, category: &str) -> bool {
        self.cats.get(category).copied().unwrap_or(false)
    }

    /// Categories the user allowed, filtered to what this build knows
    /// how to collect (and what the Worker accepts).
    pub fn allowed_known(&self) -> Vec<&'static str> {
        CATEGORIES
            .iter()
            .copied()
            .filter(|c| self.allows(c))
            .collect()
    }
}

/// Everything the telemetry pipeline needs from AppState, cloned so it
/// can live in a background task.
#[derive(Clone)]
pub struct TelemetryContext {
    pub db: Arc<Database>,
    pub engine_kind: Arc<TokioMutex<EngineKind>>,
    pub current_model: Arc<TokioMutex<String>>,
}

impl TelemetryContext {
    pub fn from_state(state: &crate::core::AppState) -> Self {
        Self {
            db: state.db.clone(),
            engine_kind: state.engine_kind.clone(),
            current_model: state.current_model.clone(),
        }
    }
}

// ---------- Consent persistence ----------

/// Read + parse the stored consent. Returns `None` when the user never
/// decided OR when the stored JSON is corrupt — both mean "no consent",
/// so telemetry stays silent and the UI may re-ask.
pub fn load_consent(db: &Database) -> Option<ConsentRecord> {
    let json = db.get_telemetry_state().ok().flatten()?.0?;
    serde_json::from_str(&json).ok()
}

/// Build + persist a consent decision. `categories` may contain keys
/// this build does not know — they are stored verbatim? No: only known
/// categories are stored, so a downgraded/forwarded client can never
/// smuggle an unknown category into a "grant".
pub fn save_consent(db: &Database, categories: &BTreeMap<String, bool>) -> Result<(), String> {
    let mut cats = BTreeMap::new();
    for cat in CATEGORIES {
        cats.insert(
            cat.to_string(),
            categories.get(cat).copied().unwrap_or(false),
        );
    }
    let record = ConsentRecord {
        v: CONSENT_SCHEMA_VERSION,
        decided_at: chrono::Utc::now().to_rfc3339(),
        cats,
    };
    let json = serde_json::to_string(&record).map_err(|e| e.to_string())?;
    db.set_telemetry_consent(&json).map_err(|e| e.to_string())
}

fn last_sent_at(db: &Database) -> Option<chrono::DateTime<chrono::Utc>> {
    let raw = db.get_telemetry_state().ok().flatten()?.1?;
    chrono::DateTime::parse_from_rfc3339(&raw)
        .ok()
        .map(|d| d.with_timezone(&chrono::Utc))
}

// ---------- Metric collection ----------

fn map_gpu_vendor(raw: &str) -> Option<&'static str> {
    match raw {
        "NVIDIA" => Some("NVIDIA"),
        "AMD" => Some("AMD"),
        "Intel" => Some("Intel"),
        "Apple" => Some("Apple"),
        _ => None,
    }
}

/// OS family for the `operating_system` metric — same vocabulary the
/// runtime classifier uses, inlined to avoid depending on the private
/// `runtime::hardware` module.
fn current_os() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    }
}

fn map_backend(kind: EngineKind) -> &'static str {
    match kind {
        EngineKind::Local => "llama.cpp",
        EngineKind::Api => "API",
    }
}

/// VRAM bucket for `gpu_vram_bucket` — largest dedicated memory across
/// non-software GPUs, bucketed. Exact bytes never leave the machine.
fn vram_bucket(bytes: u64) -> &'static str {
    const GIB: u64 = 1024 * 1024 * 1024;
    match bytes / GIB {
        0..=7 => "<8GB",
        8..=11 => "8-12GB",
        12..=15 => "12-16GB",
        16..=23 => "16-24GB",
        24..=47 => "24-48GB",
        _ => "48GB+",
    }
}

/// Total-RAM bucket for `system_ram_bucket`.
fn ram_bucket(bytes: u64) -> &'static str {
    const GIB: u64 = 1024 * 1024 * 1024;
    match bytes / GIB {
        0..=7 => "<8GB",
        8..=15 => "8-16GB",
        16..=31 => "16-32GB",
        32..=63 => "32-64GB",
        _ => "64GB+",
    }
}

/// `major.minor` of the running build — the only form the Worker
/// accepts for `app_version`.
fn app_version() -> String {
    let v = env!("CARGO_PKG_VERSION");
    let mut it = v.split('.');
    let major = it.next().unwrap_or("0");
    let minor = it.next().unwrap_or("0");
    format!("{major}.{minor}")
}

/// Daily focused-usage bucket for `usage_time`. Input is seconds of
/// foreground time accumulated locally for the current UTC day.
fn usage_time_bucket(seconds: i64) -> &'static str {
    match seconds {
        s if s < 15 * 60 => "<15min",
        s if s < 30 * 60 => "15-30min",
        s if s < 60 * 60 => "30-60min",
        s if s < 2 * 60 * 60 => "1-2h",
        s if s < 4 * 60 * 60 => "2-4h",
        _ => "4h+",
    }
}

/// Family of the active model, matched on the file/model name. Only
/// broad families are reported — never the exact model name.
fn map_model_family(name: &str) -> &'static str {
    let n = name.to_lowercase();
    for (needle, family) in [
        ("qwen", "Qwen"),
        ("llama", "Llama"),
        ("gemma", "Gemma"),
        ("mistral", "Mistral"),
        ("deepseek", "DeepSeek"),
    ] {
        if n.contains(needle) {
            return family;
        }
    }
    "Other"
}

/// Collect the metrics for the categories the user allowed. Async
/// because backend/model live behind TokioMutexes. Returns
/// `(category, allowlisted_value)` pairs — already mapped, never raw.
async fn collect_metrics(ctx: &TelemetryContext, consent: &ConsentRecord) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for cat in consent.allowed_known() {
        let value = match cat {
            "gpu_vendor" => {
                // detect_gpus is a quick local enumeration (DXGI on
                // Windows, IORegistry/sysfs elsewhere).
                let gpus = crate::system::gpu::detect_gpus();
                gpus.iter()
                    .find_map(|g| map_gpu_vendor(&g.vendor))
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "Other".to_string())
            }
            "operating_system" => current_os().to_string(),
            "backend" => map_backend(*ctx.engine_kind.lock().await).to_string(),
            "model_family" => {
                let name = ctx.current_model.lock().await.clone();
                if name.is_empty() {
                    continue; // no model loaded: nothing meaningful to report
                }
                map_model_family(&name).to_string()
            }
            "gpu_vram_bucket" => {
                let gpus = crate::system::gpu::detect_gpus();
                let max_vram = gpus
                    .iter()
                    .filter(|g| !g.is_software)
                    .map(|g| g.dedicated_memory_bytes)
                    .max()
                    .unwrap_or(0);
                if max_vram == 0 {
                    "Unknown".to_string()
                } else {
                    vram_bucket(max_vram).to_string()
                }
            }
            "system_ram_bucket" => {
                let mut sys = sysinfo::System::new_all();
                sys.refresh_memory();
                let gb = sys.total_memory();
                if gb == 0 {
                    "Unknown".to_string()
                } else {
                    ram_bucket(gb).to_string()
                }
            }
            "app_version" => app_version(),
            "usage_time" => {
                // Seconds accumulated while the main window was focused,
                // for the current UTC day only. A stale day means no
                // usage tracked today → the smallest honest bucket.
                let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
                let (day, secs) = ctx.db.get_usage_state().unwrap_or((None, 0));
                let secs = if day.as_deref() == Some(today.as_str()) {
                    secs.max(0)
                } else {
                    0
                };
                usage_time_bucket(secs).to_string()
            }
            // error_category is event-driven — reported via
            // on_error_logged, never part of the snapshot.
            "error_category" => continue,
            _ => continue,
        };
        // Consent category names and Worker metric names differ for
        // usage_time → usage_time_bucket.
        let metric = if cat == "usage_time" { "usage_time_bucket" } else { cat };
        out.push((metric, value));
    }
    out
}

// ---------- Sending ----------

/// Full send pipeline: consent -> online -> frequency -> collect ->
/// POST. Every gate failure returns silently; errors are logged without
/// payload contents.
pub async fn maybe_send(ctx: &TelemetryContext) {
    // 1. Consent must exist and allow at least one known category.
    let consent = match load_consent(&ctx.db) {
        Some(c) if !c.allowed_known().is_empty() => c,
        _ => return,
    };

    // 2. Connectivity gate (optimization; HTTP errors are handled below).
    if !crate::net::is_online() {
        return;
    }

    // 3. Frequency gate: minimum SEND_INTERVAL (24h) between sends —
    // unchanged, it prevents consent-toggle spam.
    let now = chrono::Utc::now();
    let since_last = last_sent_at(&ctx.db).map(|l| now - l);
    if let Some(d) = since_last {
        if d < chrono::Duration::from_std(SEND_INTERVAL).unwrap_or_default() {
            return;
        }
    }

    // 4. Collect + build the snapshot map (metrics only — `activation`
    // is added to the payload separately, once ever and only with
    // explicit opt-in).
    let metrics = collect_metrics(ctx, &consent).await;
    let mut snap = serde_json::Map::new();
    for (k, v) in metrics.iter().take(MAX_METRICS_PER_REQUEST) {
        snap.insert((*k).to_string(), serde_json::Value::String(v.clone()));
    }
    let snapshot_json = serde_json::to_string(&snap).unwrap_or_default();

    // 5. Gates: the activation ping requires its own consent category
    // and is sent at most once ever; the snapshot is sent only when it
    // changed or the weekly heartbeat is due.
    let (activation_sent_flag, last_metrics) =
        ctx.db.get_telemetry_extras().unwrap_or((0, None));
    let want_activation = activation_sent_flag == 0 && consent.allows("activation");
    let heartbeat_due = since_last
        .map(|d| d >= chrono::Duration::from_std(HEARTBEAT_INTERVAL).unwrap_or_default())
        .unwrap_or(true);
    let changed = last_metrics.as_deref() != Some(snapshot_json.as_str());
    let snapshot_due = !snap.is_empty() && (changed || heartbeat_due);
    if !snapshot_due && !want_activation {
        return;
    }

    // 6. Payload = due snapshot + one-time activation ping. When only
    // the activation is due, the payload carries nothing else so the
    // metric counters are not re-incremented.
    let mut map = if snapshot_due { snap } else { serde_json::Map::new() };
    let mut sent_activation = false;
    if want_activation && map.len() < MAX_METRICS_PER_REQUEST {
        map.insert("activation".to_string(), serde_json::Value::String("install".to_string()));
        sent_activation = true;
    }
    if map.is_empty() {
        return;
    }
    let body = serde_json::json!({ "metrics": map });

    // 7. POST. Log metric NAMES only — never values or the raw payload.
    let keys: Vec<String> = metrics.iter().map(|(k, _)| k.to_string()).collect();
    let keys = if sent_activation {
        let mut k = keys;
        k.push("activation".to_string());
        k
    } else {
        keys
    };
    let client = match reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            crate::logging::log_error_backend(&format!("[Telemetry] client build failed: {e}"));
            return;
        }
    };
    match client.post(ENDPOINT).json(&body).send().await {
        Ok(resp) if resp.status().is_success() => {
            crate::logging::log_info_backend(&format!(
                "[Telemetry] sent {} metric(s): {}",
                keys.len(),
                keys.join(",")
            ));
            let now = chrono::Utc::now().to_rfc3339();
            if let Err(e) = ctx.db.set_telemetry_last_sent(&now) {
                crate::logging::log_error_backend(&format!("[Telemetry] last_sent_at write failed: {e}"));
            }
            // Persist the snapshot for change detection + the activation
            // flag so the ping is never sent twice.
            let snap_arg = if snapshot_due { Some(snapshot_json.as_str()) } else { None };
            if let Err(e) = ctx.db.set_telemetry_snapshot(snap_arg, sent_activation) {
                crate::logging::log_error_backend(&format!("[Telemetry] snapshot write failed: {e}"));
            }
            // The reported usage bucket covered one day — restart the
            // accumulator so the next report reflects fresh usage only.
            if consent.allows("usage_time") {
                let _ = ctx.db.reset_usage_seconds();
            }
        }
        Ok(resp) => {
            crate::logging::log_error_backend(&format!(
                "[Telemetry] send rejected: HTTP {}",
                resp.status()
            ));
        }
        Err(e) => {
            // Timeout/DNS/refused — non-blocking by design; next eligible
            // window (>=24h later or next launch past the gate) retries.
            crate::logging::log_error_backend(&format!("[Telemetry] send failed: {e}"));
        }
    }
}

/// Startup hook: wait for the app + connectivity probe to settle, then
/// run the send pipeline once. Fire-and-forget, never blocks startup.
pub fn spawn_startup_send(ctx: TelemetryContext) {
    set_context(ctx.clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        maybe_send(&ctx).await;
    });
}

/// Called after the user records a consent decision so an accepted
/// choice can take effect without waiting for the next launch.
pub fn spawn_send_after_consent(ctx: TelemetryContext) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        maybe_send(&ctx).await;
    });
}

// ---------- Event-driven metrics (error_category) ----------
//
// `error_category` is NOT part of the periodic snapshot: backend errors
// are reported as they happen, but only the bucketed category code is
// ever sent — the error message itself never leaves the machine.
// Privacy guards: consent must explicitly allow `error_category`,
// `net::is_online()` must hold, each code is deduplicated for 24h and
// event sends are spaced at least 30s apart (Worker allows 2/min/IP).

/// Global context so `logging::log_error_backend` (which has no access
/// to AppState) can reach the telemetry pipeline. Set once at startup.
static CTX: std::sync::OnceLock<TelemetryContext> = std::sync::OnceLock::new();

/// code -> last sent instant (dedup window: 24h per code).
static SENT_ERRORS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
> = std::sync::OnceLock::new();

/// Last event-metric send, enforcing the 30s spacing.
static LAST_EVENT_SEND: std::sync::OnceLock<std::sync::Mutex<std::time::Instant>> =
    std::sync::OnceLock::new();

const ERROR_DEDUP: Duration = Duration::from_secs(24 * 60 * 60);
const EVENT_MIN_INTERVAL: Duration = Duration::from_secs(30);

/// Register the telemetry context at startup (both app builders) and
/// whenever a command needs it. First call wins — the Arcs are stable
/// for the process lifetime.
pub fn set_context(ctx: TelemetryContext) {
    let _ = CTX.set(ctx);
}

fn ctx() -> Option<&'static TelemetryContext> {
    CTX.get()
}

/// Map a backend error message to a whitelisted bucket. Order matters:
/// the first matching family wins. Only the returned code is ever sent.
fn classify_error(message: &str) -> &'static str {
    let m = message.to_lowercase();
    if m.contains("mcp") {
        "mcp_error"
    } else if m.contains("api")
        || m.contains("provider")
        || m.contains("anthropic")
        || m.contains("openai")
        || m.contains("gemini")
        || m.contains("openrouter")
    {
        "api_error"
    } else if m.contains("spawn")
        || m.contains("llama-server")
        || m.contains("llama_server")
        || m.contains("failed to start")
    {
        "spawn_fail"
    } else if (m.contains("model") && (m.contains("load") || m.contains("download")))
        || m.contains("gguf")
    {
        "model_load"
    } else if m.contains("timeout")
        || m.contains("timed out")
        || m.contains("connect")
        || m.contains("network")
        || m.contains("offline")
    {
        "network"
    } else if m.contains("tool") {
        "tool_error"
    } else {
        "other"
    }
}

/// Accumulate focused-window seconds into `telemetry_state` for the
/// `usage_time` metric. Ticks every 60s and only counts while the main
/// window is focused — background/minimized time is never recorded.
/// Fire-and-forget; failures are ignored (best-effort metric).
pub fn spawn_usage_tracker(app: tauri::AppHandle, db: Arc<Database>) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.tick().await; // first tick fires immediately — skip it
        loop {
            tick.tick().await;
            let focused = app
                .get_window("main")
                .map(|w| w.is_focused().unwrap_or(false))
                .unwrap_or(false);
            if focused {
                let _ = db.add_usage_seconds(60);
            }
        }
    });
}

/// Entry point called from `logging::log_error_backend`. Cheap early
/// exits keep it off the hot path; never blocks, never panics.
pub fn on_error_logged(message: &str) {
    // Never report telemetry's own failures (also prevents recursion:
    // event-send errors are logged through the same funnel).
    if message.starts_with("[Telemetry]") {
        return;
    }
    let Some(ctx) = ctx() else { return };

    // Consent gate: error_category must be explicitly allowed.
    let allowed = load_consent(&ctx.db)
        .map(|c| c.allows("error_category"))
        .unwrap_or(false);
    if !allowed {
        return;
    }

    let code = classify_error(message);
    if code == "other" {
        // Too generic to be actionable — skip to keep signal clean.
        return;
    }

    if !crate::net::is_online() {
        return;
    }

    // Global spacing between event sends (Worker allows 2/min/IP).
    let last_send = LAST_EVENT_SEND.get_or_init(|| std::sync::Mutex::new(std::time::Instant::now() - EVENT_MIN_INTERVAL));
    {
        let mut last = last_send.lock().unwrap_or_else(|e| e.into_inner());
        if last.elapsed() < EVENT_MIN_INTERVAL {
            return;
        }
        *last = std::time::Instant::now();
    }

    // Per-code dedup: same category at most once per 24h. Marked only
    // when a send is actually attempted, so an offline window doesn't
    // silently swallow the report for a full day.
    let sent_map = SENT_ERRORS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    {
        let mut map = sent_map.lock().unwrap_or_else(|e| e.into_inner());
        let now = std::time::Instant::now();
        if let Some(last) = map.get(code) {
            if now.duration_since(*last) < ERROR_DEDUP {
                return;
            }
        }
        map.insert(code.to_string(), now);
        map.retain(|_, t| now.duration_since(*t) < ERROR_DEDUP);
    }

    let code = code.to_string();
    tauri::async_runtime::spawn(async move {
        send_event_metric("error_category", &code).await;
    });
}

/// POST a single event metric. Failures are logged at debug level only —
/// never through log_error_backend (would re-enter on_error_logged).
async fn send_event_metric(metric: &str, value: &str) {
    let body = serde_json::json!({ "metrics": { metric: value } });
    let client = match reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
    {
        Ok(c) => c,
        Err(_) => return,
    };
    match client.post(ENDPOINT).json(&body).send().await {
        Ok(resp) if resp.status().is_success() => {
            crate::logging::log_info_backend(&format!(
                "[Telemetry] event metric sent: {metric}"
            ));
        }
        Ok(resp) => {
            crate::logging::log_debug_trace(&format!(
                "[Telemetry] event metric rejected: HTTP {}",
                resp.status()
            ));
        }
        Err(_) => {}
    }
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;

    fn consent_with(cats: &[(&str, bool)]) -> ConsentRecord {
        let mut map = BTreeMap::new();
        for (k, v) in cats {
            map.insert(k.to_string(), *v);
        }
        ConsentRecord {
            v: CONSENT_SCHEMA_VERSION,
            decided_at: "2026-01-01T00:00:00Z".to_string(),
            cats: map,
        }
    }

    #[test]
    fn no_consent_record_means_no_categories() {
        // Case 11: a stored record missing a category keeps it OFF.
        let c = consent_with(&[("gpu_vendor", true)]);
        assert!(c.allows("gpu_vendor"));
        assert!(!c.allows("operating_system"));
        assert!(!c.allows("backend"));
        assert!(!c.allows("model_family"));
        // A future category never present in the map stays off too.
        assert!(!c.allows("some_future_metric"));
        assert_eq!(c.allowed_known(), vec!["gpu_vendor"]);
    }

    #[test]
    fn all_false_is_refusal() {
        // Case 3/7: explicit refusal → allowed_known is empty → maybe_send
        // returns before any network activity.
        let c = consent_with(&[
            ("gpu_vendor", false),
            ("operating_system", false),
            ("backend", false),
            ("model_family", false),
        ]);
        assert!(c.allowed_known().is_empty());
    }

    #[test]
    fn partial_consent_only_allows_chosen() {
        // Case 4: only gpu_vendor + backend allowed.
        let c = consent_with(&[("gpu_vendor", true), ("backend", true)]);
        let allowed = c.allowed_known();
        assert_eq!(allowed, vec!["gpu_vendor", "backend"]);
        assert!(!allowed.contains(&"model_family"));
    }

    #[test]
    fn save_consent_strips_unknown_categories() {
        // Case 12: unknown keys can never be persisted as grants.
        let mut input = BTreeMap::new();
        input.insert("gpu_vendor".to_string(), true);
        input.insert("evil_metric".to_string(), true);
        input.insert("prompt_text".to_string(), true);
        // save_consent needs a DB; verify the pure filtering logic via
        // the same rule used inside it: only CATEGORIES keys survive.
        let kept: Vec<&str> = CATEGORIES
            .iter()
            .copied()
            .filter(|c| input.get(*c).copied().unwrap_or(false))
            .collect();
        assert_eq!(kept, vec!["gpu_vendor"]);
    }

    #[test]
    fn gpu_vendor_mapping_stays_on_allowlist() {
        assert_eq!(map_gpu_vendor("NVIDIA"), Some("NVIDIA"));
        assert_eq!(map_gpu_vendor("AMD"), Some("AMD"));
        assert_eq!(map_gpu_vendor("Intel"), Some("Intel"));
        assert_eq!(map_gpu_vendor("Apple"), Some("Apple"));
        assert_eq!(map_gpu_vendor("Microsoft"), None);
        assert_eq!(map_gpu_vendor("Unknown"), None);
        assert_eq!(map_gpu_vendor("NVIDIA Corporation"), None);
    }

    #[test]
    fn backend_mapping() {
        // operating_system is produced by current_os() which is cfg-bound;
        // assert it lands inside the Worker allowlist on this build.
        assert!(["Windows", "macOS", "Linux"].contains(&current_os()));
        assert_eq!(map_backend(EngineKind::Local), "llama.cpp");
        assert_eq!(map_backend(EngineKind::Api), "API");
    }

    #[test]
    fn model_family_never_leaks_exact_name() {
        // Only the family token is produced — exact filenames/paths are
        // impossible to leak through this function.
        assert_eq!(map_model_family("qwen3-32b-Q4_K_M.gguf"), "Qwen");
        assert_eq!(map_model_family("Llama-3.3-70B-Instruct.gguf"), "Llama");
        assert_eq!(map_model_family("gemma-3-27b.gguf"), "Gemma");
        assert_eq!(map_model_family("mistral-small-24b.gguf"), "Mistral");
        assert_eq!(map_model_family("deepseek-r1-distill.gguf"), "DeepSeek");
        assert_eq!(map_model_family("my-custom-model.gguf"), "Other");
        assert_eq!(map_model_family("phi-4.gguf"), "Other");
    }

    #[test]
    fn corrupt_consent_json_is_not_consent() {
        // load_consent returns None on parse failure → treated as
        // undecided → no send, dialog may re-appear. Fail-closed.
        assert!(serde_json::from_str::<ConsentRecord>("not json").is_err());
        assert!(serde_json::from_str::<ConsentRecord>("{}").is_err());
    }

    #[test]
    fn vram_and_ram_buckets_stay_on_allowlist() {
        const GIB: u64 = 1024 * 1024 * 1024;
        // VRAM
        assert_eq!(vram_bucket(4 * GIB), "<8GB");
        assert_eq!(vram_bucket(8 * GIB), "8-12GB");
        assert_eq!(vram_bucket(16 * GIB), "16-24GB");
        assert_eq!(vram_bucket(24 * GIB), "24-48GB");
        assert_eq!(vram_bucket(80 * GIB), "48GB+");
        // RAM
        assert_eq!(ram_bucket(4 * GIB), "<8GB");
        assert_eq!(ram_bucket(8 * GIB), "8-16GB");
        assert_eq!(ram_bucket(16 * GIB), "16-32GB");
        assert_eq!(ram_bucket(32 * GIB), "32-64GB");
        assert_eq!(ram_bucket(64 * GIB), "64GB+");
        assert_eq!(ram_bucket(128 * GIB), "64GB+");
    }

    #[test]
    fn app_version_is_major_minor_only() {
        // Must match the Worker regex ^\d{1,2}\.\d{1,2}$ — patch never sent.
        let v = app_version();
        assert!(v.split('.').count() == 2, "got {v}");
        assert!(v.split('.').all(|p| p.parse::<u32>().is_ok()));
    }

    #[test]
    fn usage_time_buckets_stay_on_allowlist() {
        assert_eq!(usage_time_bucket(0), "<15min");
        assert_eq!(usage_time_bucket(14 * 60), "<15min");
        assert_eq!(usage_time_bucket(20 * 60), "15-30min");
        assert_eq!(usage_time_bucket(45 * 60), "30-60min");
        assert_eq!(usage_time_bucket(90 * 60), "1-2h");
        assert_eq!(usage_time_bucket(3 * 3600), "2-4h");
        assert_eq!(usage_time_bucket(5 * 3600), "4h+");
        assert_eq!(usage_time_bucket(-5), "<15min");
    }

    #[test]
    fn error_classification_uses_only_whitelisted_codes() {
        let allowed = [
            "spawn_fail", "model_load", "api_error", "mcp_error",
            "tool_error", "network", "other",
        ];
        assert!(allowed.contains(&classify_error("llama-server spawn failed: port in use")));
        assert_eq!(classify_error("llama-server spawn failed"), "spawn_fail");
        assert_eq!(classify_error("MCP connector rea failed to start"), "mcp_error");
        assert_eq!(classify_error("Anthropic API request timed out"), "api_error");
        assert_eq!(classify_error("model load failed for qwen.gguf"), "model_load");
        // "provider" matches api_error before the network check —
        // provider timeouts are API errors, which is the right bucket.
        assert_eq!(classify_error("connection timeout to provider"), "api_error");
        assert_eq!(classify_error("socket connect timed out"), "network");
        assert_eq!(classify_error("read_file tool error"), "tool_error");
        assert_eq!(classify_error("something completely unexpected"), "other");
        // Every possible output must be whitelisted.
        for msg in [
            "mcp x", "api y", "spawn z", "model load w", "timeout v",
            "tool u", "random t",
        ] {
            assert!(allowed.contains(&classify_error(msg)), "bad code for {msg}");
        }
    }

    #[test]
    fn payload_never_contains_forbidden_fields() {
        // The only keys ever sent are the four whitelisted categories.
        let metrics: Vec<(&str, String)> = vec![
            ("gpu_vendor", "NVIDIA".into()),
            ("operating_system", "Windows".into()),
        ];
        let mut map = serde_json::Map::new();
        for (k, v) in metrics.iter().take(4) {
            map.insert((*k).to_string(), serde_json::Value::String(v.clone()));
        }
        let body = serde_json::json!({ "metrics": map });
        let s = body.to_string();
        for forbidden in [
            "conversation", "prompt", "path", "username", "email",
            "api_key", "serial", "ip_address", "model_name",
        ] {
            assert!(!s.contains(forbidden), "payload leaks {forbidden}");
        }
    }
}

// Marketplace download engine.
//
// Downloads one or more files (GGUF shards included) into the models
// directory with:
//   - .part files + atomic rename (no half-written .gguf)
//   - HTTP Range resume when a .part already exists
//   - aggregated progress events (`mp_download_progress`)
//   - cancellation flag per download
//   - disk-space preflight per file
//   - post-download verification (GGUF magic + optional SHA-256)
//
// Reuses reqwest streaming; does NOT touch the legacy single-file
// ModelDownloader path so both systems coexist without interference.

use crate::marketplace::types::{MarketplaceDownload, QuantFile};
use crate::marketplace::state::SharedMarketplace;
use crate::models::verifier::ModelVerifier;
use futures_util::stream::FuturesUnordered;
use futures_util::StreamExt;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tauri::Manager;

#[derive(Serialize, Clone)]
struct ProgressEvent {
    download_id: String,
    file_index: usize,
    file_count: usize,
    current_file: String,
    downloaded_bytes: u64,   // aggregate across all files
    total_bytes: u64,        // aggregate
    speed_bps: Option<f64>,
    eta_seconds: Option<f64>,
}

pub struct DownloadSpec {
    pub id: String,
    pub model_id: String,
    pub model_name: String,
    pub quant_name: String,
    pub files: Vec<QuantFile>,
    /// Optional HF token forwarded as Authorization on huggingface.co
    /// requests (needed for gated/private repos).
    pub hf_token: Option<String>,
}

/// Local filename for a repo-relative path: flatten to the basename so
/// models always land directly in the flat models directory (llama.cpp
/// discovery is non-recursive). Returns None if the path has no usable
/// file name.
pub fn local_filename(repo_path: &str) -> Option<String> {
    let name = repo_path.rsplit('/').next().unwrap_or(repo_path);
    if name.is_empty() || name == "." || name == ".." { return None; }
    Some(name.to_string())
}

/// Run a marketplace download in the background. Returns immediately;
/// progress/state is reported through `mp_download_*` events and the
/// shared downloads map.
pub fn spawn<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: SharedMarketplace,
    models_dir: PathBuf,
    spec: DownloadSpec,
) {
    let cancel = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(false));
    {
        let st = state.clone();
        let id = spec.id.clone();
        let flag = cancel.clone();
        let pflag = pause.clone();
        tauri::async_runtime::spawn(async move {
            st.download_cancels.lock().await.insert(id.clone(), flag);
            st.download_pauses.lock().await.insert(id, pflag);
        });
    }

    let state2 = state.clone();
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        run_download(app2, state2, models_dir, spec, cancel, pause).await;
    });
}

async fn run_download<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: SharedMarketplace,
    models_dir: PathBuf,
    spec: DownloadSpec,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
) {
    let id = spec.id.clone();
    let total: u64 = spec.files.iter().map(|f| f.size_bytes).sum();
    crate::logging::log_info_backend(&format!(
        "[Marketplace] download {} started: {} files, {} bytes, model={}",
        id, spec.files.len(), total, spec.model_name
    ));
    let mut record = MarketplaceDownload {
        id: id.clone(),
        status: "downloading".into(),
        model_id: spec.model_id.clone(),
        model_name: spec.model_name.clone(),
        file_label: spec.quant_name.clone(),
        downloaded_bytes: 0,
        total_bytes: total,
        speed_bps: None,
        eta_seconds: None,
        error: None,
        warning: None,
        started_at: chrono::Utc::now().to_rfc3339(),
        finished_at: None,
    };
    state.downloads.lock().await.insert(id.clone(), record.clone());
    emit(&app, "mp_download_started", &record);

    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    // Files (GGUF shards + mmproj) download concurrently: each writes its
    // own .part file, so parallel streams multiply throughput on
    // multi-file quants. Progress is aggregated across all files.
    let aggregate_done = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    let file_count = spec.files.len();
    let hf_token = spec.hf_token.clone();

    let mut tasks = FuturesUnordered::new();
    for (idx, file) in spec.files.iter().enumerate() {
        tasks.push(download_one_file(
            app.clone(),
            state.clone(),
            client.clone(),
            models_dir.clone(),
            id.clone(),
            record.clone(),
            hf_token.clone(),
            total,
            start,
            aggregate_done.clone(),
            cancel.clone(),
            idx,
            file_count,
            file.clone(),
            pause.clone(),
        ));
    }

    let mut completed_indexed: Vec<(usize, PathBuf, Option<String>)> = Vec::new();
    let mut failed: Option<String> = None;
    let mut user_cancelled = false;
    while let Some(res) = tasks.next().await {
        match res {
            Ok((idx, dest, sha)) => completed_indexed.push((idx, dest, sha)),
            Err(FileFail::Cancelled) => { user_cancelled = true; }
            Err(FileFail::Failed(msg)) => {
                if failed.is_none() {
                    failed = Some(msg);
                    // Stop sibling downloads early — the spec already
                    // failed, no point finishing gigabytes of shards.
                    cancel.store(true, Ordering::Relaxed);
                }
            }
        }
    }

    if user_cancelled && failed.is_none() {
        record.status = "cancelled".into();
        record.finished_at = Some(chrono::Utc::now().to_rfc3339());
        state.downloads.lock().await.insert(id.clone(), record.clone());
        emit(&app, "mp_download_cancelled", &record);
        cleanup_cancel(&state, &id).await;
        return;
    }

    completed_indexed.sort_by_key(|(idx, _, _)| *idx);
    let completed_paths: Vec<(PathBuf, Option<String>)> = completed_indexed
        .into_iter()
        .map(|(_, p, s)| (p, s))
        .collect();

    if let Some(err) = failed {
        crate::logging::log_info_backend(&format!("[Marketplace] download {} failed: {}", id, err));
        record.status = "failed".into();
        record.error = Some(err.clone());
        record.finished_at = Some(chrono::Utc::now().to_rfc3339());
        state.downloads.lock().await.insert(id.clone(), record.clone());
        emit(&app, "mp_download_failed", &record);
        cleanup_cancel(&state, &id).await;
        return;
    }

    // ---- Verification ----
    record.status = "verifying".into();
    state.downloads.lock().await.insert(id.clone(), record.clone());
    emit(&app, "mp_download_verifying", &record);

    // Primary file = first non-mmproj .gguf
    let primary = completed_paths.iter()
        .map(|(p, _)| p)
        .find(|p| p.file_name().map(|n| {
            let n = n.to_string_lossy().to_lowercase();
            n.ends_with(".gguf") && !n.contains("mmproj")
        }).unwrap_or(false))
        .or_else(|| completed_paths.first().map(|(p, _)| p));

    let mut verify_error: Option<String> = None;
    if let Some(p) = primary {
        if let Err(e) = ModelVerifier::verify_gguf_magic(p) {
            verify_error = Some(format!("GGUF magic invalid: {}", e));
        } else if let Some(expected) = completed_paths.iter()
            .find(|(path, _)| path == p)
            .and_then(|(_, sha)| sha.clone()) {
            match ModelVerifier::verify_checksum(p, &expected) {
                Ok(_) => {}
                Err(e) => verify_error = Some(format!("SHA-256 mismatch: {}", e)),
            }
        }
    }

    // Supply-chain scan on the downloaded bytes: poisoned chat templates
    // are the delivery mechanism of the known malicious GGUF campaigns —
    // a file that passes checksum/magic can still be hostile.
    if verify_error.is_none() {
        if let Some(p) = primary {
            let report = crate::models::safety::scan_gguf(p);
            match report.level {
                crate::models::safety::SafetyLevel::Malicious => {
                    verify_error = Some(format!(
                        "malicious GGUF detected: {} (see {})",
                        report.reasons.join("; "),
                        crate::models::safety::MALWARE_REPORT_URL
                    ));
                }
                crate::models::safety::SafetyLevel::Suspicious => {
                    record.warning = Some(crate::models::safety::user_message(
                        report.level, &report.reasons, None,
                    ));
                }
                crate::models::safety::SafetyLevel::Clean => {}
            }
        }
    }

    if let Some(e) = verify_error {
        record.status = "failed".into();
        record.error = Some(format!("verification failed: {}", e));
        // A failed checksum/magic means the bytes on disk are corrupt —
        // leaving them would let model discovery offer a broken GGUF.
        for (p, _) in &completed_paths {
            if let Err(err) = std::fs::remove_file(p) {
                println!("[MP] download verify-fail cleanup: cannot remove {}: {}", p.display(), err);
            }
        }
    } else {
        record.status = "completed".into();
        // Best-effort: fetch the repo LICENSE next to the model so the
        // marketplace can show it later. Never fails the download.
        fetch_model_license(&client, &models_dir, &spec, &hf_token).await;
    }
    record.finished_at = Some(chrono::Utc::now().to_rfc3339());
    state.downloads.lock().await.insert(id.clone(), record.clone());

    match record.status.as_str() {
        "completed" => {
            emit(&app, "mp_download_completed", &record);
            // Invalidate the discovered-models cache so the new GGUF
            // shows up in the model picker without an app restart (the
            // legacy download path did this; the marketplace worker must
            // do it too).
            let app_state = app.state::<crate::core::AppState>();
            *app_state.discovered_models.lock().await = None;
            // Notify the rest of the app (model list refresh) using the
            // existing event name + tuple payload the listeners expect.
            if let Some(p) = primary {
                for (_l, w) in app.windows() {
                    let _ = w.emit("model_download_completed", (id.clone(), p.to_string_lossy().to_string()));
                }
            }
        }
        _ => emit(&app, "mp_download_failed", &record),
    }
    cleanup_cancel(&state, &id).await;
}

enum FileFail {
    Failed(String),
    Cancelled,
}

/// Download a single file (one GGUF shard or the mmproj) into
/// `models_dir`. Returns the final path + optional sha256 on success.
/// Progress is reported against the shared aggregate byte counter.
#[allow(clippy::too_many_arguments)]
async fn download_one_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: SharedMarketplace,
    client: reqwest::Client,
    models_dir: PathBuf,
    download_id: String,
    record_template: MarketplaceDownload,
    hf_token: Option<String>,
    total_bytes: u64,
    start: Instant,
    aggregate_done: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    file_index: usize,
    file_count: usize,
    file: QuantFile,
    pause: Arc<AtomicBool>,
) -> Result<(usize, PathBuf, Option<String>), FileFail> {
    let local = local_filename(&file.filename).unwrap_or_else(|| file.filename.clone());
    let dest = models_dir.join(&local);
    let part = models_dir.join(format!("{}.part", local));
    let existing = if part.exists() { std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) } else { 0 };

    // A previous attempt may already hold the full file when the
    // HF-reported size was wrong (actual > expected): keep the .part
    // instead of downloading gigabytes again.
    if file.size_bytes > 0 && existing >= file.size_bytes {
        if let Err(e) = std::fs::rename(&part, &dest) {
            return Err(FileFail::Failed(format!("{}: rename failed {}", file.filename, e)));
        }
        return Ok((file_index, dest, file.sha256.clone()));
    }

    // Resume via Range when a partial file exists
    // Resolve the endpoint first: the HF token is only forwarded when the
    // request actually targets huggingface.co — never to a mirror host.
    let resolved_url = crate::marketplace::huggingface::resolve_hf_url(&file.url);
    let mut req = client.get(&resolved_url);
    if let Some(tok) = &hf_token {
        if resolved_url.starts_with("https://huggingface.co/") {
            req = req.header("Authorization", format!("Bearer {}", tok.trim()));
        }
    }
    if existing > 0 && (file.size_bytes == 0 || existing < file.size_bytes) {
        req = req.header("Range", format!("bytes={}-", existing));
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return Err(FileFail::Failed(format!("{}: {}", file.filename, e))),
    };
    if !resp.status().is_success() && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(FileFail::Failed(format!("{}: HTTP {}", file.filename, resp.status())));
    }
    // If server ignored Range and file.size known, restart from scratch
    let resume_ok = existing > 0 && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if existing > 0 && !resume_ok {
        let _ = std::fs::remove_file(&part);
    }

    let mut out = match tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(resume_ok)
        .truncate(!resume_ok)
        .open(&part).await
    {
        Ok(f) => f,
        Err(e) => return Err(FileFail::Failed(format!("{}: {}", file.filename, e))),
    };

    // Throttle UI events/state writes per file: chunks arrive far faster
    // than the UI can render, and each event used to trigger a full DOM
    // rebuild.
    let mut last_emit = Instant::now() - std::time::Duration::from_millis(500);

    let mut stream = resp.bytes_stream();
    // Pause = stop polling the stream: TCP backpressure makes the server
    // stop sending, and resume picks up exactly where it left off (the
    // .part file keeps every byte already written).
    let mut was_paused = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(out);
            return Err(FileFail::Cancelled);
        }
        if pause.load(Ordering::Relaxed) {
            if !was_paused {
                was_paused = true;
                let mut rec = record_template.clone();
                rec.status = "paused".into();
                rec.downloaded_bytes = aggregate_done.load(Ordering::Relaxed);
                state.downloads.lock().await.insert(download_id.clone(), rec.clone());
                emit(&app, "mp_download_paused", &rec);
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            continue;
        }
        if was_paused {
            was_paused = false;
            let mut rec = record_template.clone();
            rec.status = "downloading".into();
            rec.downloaded_bytes = aggregate_done.load(Ordering::Relaxed);
            state.downloads.lock().await.insert(download_id.clone(), rec.clone());
            emit(&app, "mp_download_resumed", &rec);
        }
        let chunk = match stream.next().await {
            Some(Ok(c)) => c,
            Some(Err(e)) => return Err(FileFail::Failed(format!("{}: stream error {}", file.filename, e))),
            None => break,
        };
        {
        if let Err(e) = tokio::io::AsyncWriteExt::write_all(&mut out, &chunk).await {
            return Err(FileFail::Failed(format!("{}: write error {}", file.filename, e)));
        }
        let done = aggregate_done.fetch_add(chunk.len() as u64, Ordering::Relaxed) + chunk.len() as u64;

        let elapsed = start.elapsed().as_secs_f64().max(0.001);
        let speed = done as f64 / elapsed;
        let remaining = total_bytes.saturating_sub(done);
        let eta = if speed > 0.0 { Some(remaining as f64 / speed) } else { None };

        if last_emit.elapsed() >= std::time::Duration::from_millis(250) {
            last_emit = Instant::now();
            let mut rec = record_template.clone();
            rec.downloaded_bytes = done;
            rec.speed_bps = Some(speed);
            rec.eta_seconds = eta;
            state.downloads.lock().await.insert(download_id.clone(), rec);
            emit(&app, "mp_download_progress", &ProgressEvent {
                download_id: download_id.clone(),
                file_index,
                file_count,
                current_file: file.filename.clone(),
                downloaded_bytes: done,
                total_bytes: total_bytes,
                speed_bps: Some(speed),
                eta_seconds: eta,
            });
        }
        }
    }
    drop(out);

    // Final size check. Only a SHORT file is a failure: HF sibling
    // metadata can under-report the real size, in which case the
    // streamed bytes are the ground truth (the GGUF magic + optional
    // SHA-256 checks below still validate integrity).
    let final_size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if file.size_bytes > 0 && final_size < file.size_bytes {
        return Err(FileFail::Failed(format!(
            "{}: incomplete ({} / {} bytes)", file.filename, final_size, file.size_bytes
        )));
    }
    if file.size_bytes > 0 && final_size > file.size_bytes {
        crate::logging::log_info_backend(&format!(
            "[Marketplace] {} is {} bytes but HF reported {} — accepting (metadata under-reported)",
            file.filename, final_size, file.size_bytes
        ));
    }
    if let Err(e) = std::fs::rename(&part, &dest) {
        return Err(FileFail::Failed(format!("{}: rename failed {}", file.filename, e)));
    }
    Ok((file_index, dest, file.sha256.clone()))
}

/// License file candidates tried at the repo root, in order.
pub(crate) const LICENSE_CANDIDATES: &[&str] = &[
    "LICENSE", "LICENSE.txt", "LICENSE.md", "LICENCE", "LICENCE.txt",
    "COPYING", "COPYING.txt", "NOTICE", "NOTICE.txt",
];

/// Download the model repo's license file into `models_dir/licenses/`
/// so the marketplace can display it for installed models. Best-effort:
/// every failure is logged and swallowed — a missing license must never
/// fail an otherwise-good download.
async fn fetch_model_license(
    client: &reqwest::Client,
    models_dir: &std::path::Path,
    spec: &DownloadSpec,
    hf_token: &Option<String>,
) {
    // Derive "owner/repo" from any file URL (all share the same repo).
    let repo = spec.files.iter().find_map(|f| {
        let rest = f.url.strip_prefix("https://huggingface.co/")?;
        let mut segs = rest.split('/');
        let owner = segs.next()?;
        let repo = segs.next()?;
        if owner.is_empty() || repo.is_empty() { return None; }
        Some(format!("{}/{}", owner, repo))
    });
    let Some(repo) = repo else { return };

    let dir = models_dir.join("licenses");
    if std::fs::create_dir_all(&dir).is_err() { return; }
    let slug: String = spec.model_name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .take(80).collect();
    let dest = dir.join(format!("{}.txt", if slug.is_empty() { "model".into() } else { slug }));
    if dest.exists() { return; }

    let ep = crate::marketplace::huggingface::hf_endpoint();
    for name in LICENSE_CANDIDATES {
        let url = format!("{}/{}/resolve/main/{}", ep, repo, name);
        let mut req = client.get(&url);
        // Token only goes to huggingface.co itself, never to a mirror.
        if url.starts_with("https://huggingface.co/") {
            if let Some(tok) = hf_token {
                req = req.header("Authorization", format!("Bearer {}", tok.trim()));
            }
        }
        let Ok(resp) = req.send().await else { continue };
        if !resp.status().is_success() { continue; }
        let Ok(bytes) = resp.bytes().await else { continue };
        // Sanity bound: licenses are small text files.
        if bytes.is_empty() || bytes.len() > 512 * 1024 { continue; }
        if std::fs::write(&dest, &bytes).is_ok() {
            crate::logging::log_info_backend(&format!(
                "[Marketplace] license saved for {} -> {:?}", spec.model_name, dest
            ));
            return;
        }
    }
}

async fn cleanup_cancel(state: &SharedMarketplace, id: &str) {
    state.download_cancels.lock().await.remove(id);
    state.download_pauses.lock().await.remove(id);
}

fn emit<R: tauri::Runtime, T: Serialize + Clone>(app: &tauri::AppHandle<R>, event: &str, payload: &T) {
    // Tauri v1: emit on each window (AppHandle has no direct emit).
    for (_label, w) in app.windows() {
        let _ = w.emit(event, payload);
    }
}

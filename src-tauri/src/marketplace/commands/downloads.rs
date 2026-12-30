use super::*;
use crate::marketplace::download::{self, DownloadSpec};
use crate::marketplace::hardware;
use crate::core::AppState;
use tauri::State;

#[derive(serde::Deserialize)]
pub struct MpDownloadRequest {
    /// "catalog" | "hf"
    pub source: String,
    /// catalog slug (without prefix) or HF "owner/repo"
    pub model_id: String,
    pub quant_name: String,
    /// include mmproj files when present (HF repos)
    #[serde(default)]
    pub include_mmproj: bool,
}

#[tauri::command]
pub async fn mp_download_model(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
    req: MpDownloadRequest,
) -> Result<DownloadStartResult, String> {
    let mp = mp_state(&state);
    let hw = hardware::snapshot();
    let _ = hw; // kept for symmetry; compat already shown in UI

    // Supply-chain blocklist: never start a download for a repo known
    // to ship poisoned GGUFs (Malspark/gguf-radar indicators).
    if req.source == "hf" {
        if let Some(reason) = crate::models::safety::repo_block_reason(&req.model_id) {
            return Err(crate::models::safety::user_message(
                crate::models::safety::SafetyLevel::Malicious,
                &[reason.clone()],
                Some(&reason),
            ));
        }
    }

    // Resolve files
    let (model_name, files, mmproj_files, draft_files, _repo_label) = resolve_download_files(&state, &req).await?;
    if files.is_empty() {
        return Err("No downloadable files for this quantization".into());
    }
    let mut all_files = files.clone();
    // Catalog vision models always pull their projector; HF repos follow
    // the user's explicit choice. Only ONE mmproj variant is downloaded —
    // repos ship F32/F16/BF16 copies of the same projector and pulling all
    // of them wastes several GB for zero benefit.
    if req.include_mmproj || req.source == "catalog" {
        if let Some(best) = pick_best_mmproj(&mmproj_files) {
            all_files.push(best);
        }
    }
    // Speculative-decoding draft head (dflash…): always installed next
    // to the weights — it is only a few GB and powers the MTP toggle.
    if let Some(best) = pick_best_draft(&draft_files) {
        all_files.push(best);
    }

    // Filename safety: repo-relative paths must stay relative (no "..",
    // no absolute, no backslash/drive). Local name = basename.
    let mut local_names: Vec<String> = Vec::with_capacity(all_files.len());
    for f in &all_files {
        let p = std::path::Path::new(&f.filename);
        let unsafe_path = p.is_absolute()
            || f.filename.contains("..")
            || f.filename.contains('\\')
            || f.filename.contains(':')
            || p.file_name().is_none();
        if unsafe_path {
            return Err(format!("Unsafe filename in catalog data: {}", f.filename));
        }
        let local = download::local_filename(&f.filename)
            .ok_or_else(|| format!("Unsafe filename: {}", f.filename))?;
        if local_names.contains(&local) {
            return Err(format!("Duplicate local filename: {}", local));
        }
        local_names.push(local);
    }

    let dir = models_dir_of(&state).await;
    // Per-model subdirectory: models/{slug}/ keeps shards + mmproj
    // together instead of mixing flat with every other download.
    let dest_dir = dir.join(model_dir_name(&model_name, &req.model_id));
    if let Err(e) = std::fs::create_dir_all(&dest_dir) {
        return Err(format!("Cannot create model directory: {}", e));
    }

    // Duplicate prevention: an identical download already in flight
    let spec_model_id = format!("{}:{}", req.source, req.model_id);
    {
        let downloads = state.marketplace.downloads.lock().await;
        if let Some(existing) = downloads.values().find(|d| {
            d.model_id == spec_model_id
                && d.file_label == req.quant_name
                && matches!(d.status.as_str(), "downloading" | "verifying")
        }) {
            let files: Vec<String> = local_names.clone();
            return Ok(DownloadStartResult { download_id: existing.id.clone(), files });
        }
    }

    // Duplicate prevention: every file already present with exact size —
    // in the per-model subdir OR legacy flat location.
    let file_present = |local: &str, size: u64| {
        [dest_dir.join(local), dir.join(local)].iter().any(|p| {
            p.exists() && std::fs::metadata(p).map(|m| m.len() == size).unwrap_or(false)
        })
    };
    let all_exist = all_files.iter().zip(local_names.iter())
        .all(|(f, local)| file_present(local, f.size_bytes));
    if all_exist {
        return Err("Model already installed".into());
    }

    let id = uuid::Uuid::new_v4().to_string();
    let spec = DownloadSpec {
        id: id.clone(),
        model_id: spec_model_id,
        model_name: model_name.clone(),
        quant_name: req.quant_name.clone(),
        files: all_files.iter().cloned().collect(),
        hf_token: mp.hf_token(),
    };
    download::spawn(app, mp.clone(), dest_dir, spec);
    Ok(DownloadStartResult { download_id: id, files: local_names })
}

/// Pick the single best mmproj variant: prefer F16 (good precision/size
/// for a vision projector), then BF16, then whatever is smallest.
pub(crate) fn pick_best_mmproj(files: &[QuantFile]) -> Option<QuantFile> {
    if files.is_empty() {
        return None;
    }
    let rank = |f: &QuantFile| {
        let n = f.filename.to_lowercase();
        if n.contains("f16") { 0 }
        else if n.contains("bf16") { 1 }
        else if n.contains("f32") { 3 }
        else { 2 }
    };
    files.iter()
        .min_by_key(|f| (rank(f), f.size_bytes))
        .cloned()
}

/// Pick the single best draft-head variant (dflash/dspark/eagle…).
/// Q8_0 drafts maximize token acceptance; FP drafts are huge for a
/// speculation head and only kept as last resort. See
/// `quantization::draft_file_rank`.
pub(crate) fn pick_best_draft(files: &[QuantFile]) -> Option<QuantFile> {
    files.iter()
        .min_by_key(|f| (crate::marketplace::quantization::draft_file_rank(&f.filename), f.size_bytes))
        .cloned()
}

pub(crate) async fn resolve_download_files(
    state: &State<'_, AppState>,
    req: &MpDownloadRequest,
) -> Result<(String, Vec<QuantFile>, Vec<QuantFile>, Vec<QuantFile>, String), String> {
    match req.source.as_str() {
        "catalog" => {
            let mp = mp_state(state);
            let (models, _s) = mp.catalog.load().await;
            let m = models.iter().find(|m| {
                m.id == format!("catalog:{}", req.model_id) || m.id == req.model_id
            }).ok_or_else(|| "Catalog model not found".to_string())?;
            // A catalog entry pointing at a blocklisted repo must never
            // resolve to a download.
            if let Some(repo) = &m.repo_id {
                if let Some(reason) = crate::models::safety::repo_block_reason(repo) {
                    return Err(crate::models::safety::user_message(
                        crate::models::safety::SafetyLevel::Malicious,
                        &[reason.clone()],
                        Some(&reason),
                    ));
                }
            }
            let q = m.quantizations.iter().find(|q| q.name == req.quant_name)
                .ok_or_else(|| format!("Quantization {} not found", req.quant_name))?;
            // Catalog vision models need their mmproj projector; every
            // model with a speculative draft head gets it too — resolve
            // companions live from the HF repo (same as the HF source).
            let mut mmproj = Vec::new();
            let mut drafts = Vec::new();
            if let Some(repo) = &m.repo_id {
                let token = mp.hf_token();
                if let Ok(detail) = mp.hf.repo_detail(repo, token.as_deref()).await {
                    if m.vision {
                        mmproj = detail.mmproj_files;
                    }
                    drafts = detail.draft_files;
                }
            }
            Ok((m.name.clone(), q.files.clone(), mmproj, drafts, m.id.clone()))
        }
        "hf" => {
            let mp = mp_state(state);
            if let Some(reason) = crate::models::safety::repo_block_reason(&req.model_id) {
                return Err(crate::models::safety::user_message(
                    crate::models::safety::SafetyLevel::Malicious,
                    &[reason.clone()],
                    Some(&reason),
                ));
            }
            let token = mp.hf_token();
            let detail = mp.hf.repo_detail(&req.model_id, token.as_deref()).await
                .map_err(|e| e.to_string())?;
            let q = detail.quantizations.iter().find(|q| q.name == req.quant_name)
                .ok_or_else(|| format!("Quantization {} not found in repo", req.quant_name))?;
            Ok((detail.summary.name.clone(), q.files.clone(), detail.mmproj_files.clone(), detail.draft_files.clone(), detail.summary.id.clone()))
        }
        _ => Err("Unknown source".into()),
    }
}

#[tauri::command]
pub async fn mp_downloads_list(state: State<'_, AppState>) -> Result<Vec<MarketplaceDownload>, String> {
    let mut v: Vec<MarketplaceDownload> = state.marketplace.downloads.lock().await.values().cloned().collect();
    v.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    Ok(v)
}

#[tauri::command]
pub async fn mp_download_cancel(state: State<'_, AppState>, download_id: String) -> Result<(), String> {
    let flag = state.marketplace.download_cancels.lock().await.get(&download_id).cloned();
    match flag {
        Some(f) => { f.store(true, std::sync::atomic::Ordering::Relaxed); Ok(()) }
        None => Err("Download not found or already finished".into()),
    }
}

/// Pause/resume an in-flight download. Pausing stops reading the HTTP
/// stream (TCP backpressure) — every byte already written stays in the
/// .part file and resume continues from there.
#[tauri::command]
pub async fn mp_download_set_paused(
    state: State<'_, AppState>,
    download_id: String,
    paused: bool,
) -> Result<(), String> {
    let flag = state.marketplace.download_pauses.lock().await.get(&download_id).cloned();
    match flag {
        Some(f) => { f.store(paused, std::sync::atomic::Ordering::Relaxed); Ok(()) }
        None => Err("Download not found or already finished".into()),
    }
}

// ---------- HF token ----------

#[tauri::command]
pub async fn mp_hf_token_set(state: State<'_, AppState>, token: Option<String>) -> Result<(), String> {
    // Validate shape lightly (hf_ tokens are alphanumeric+underscore)
    if let Some(t) = &token {
        let t = t.trim();
        if t.len() > 200 || !t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err("Token format invalid".into());
        }
    }
    mp_state(&state).set_hf_token(token);
    Ok(())
}

#[tauri::command]
pub async fn mp_hf_token_status(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({ "configured": mp_state(&state).has_hf_token() }))
}


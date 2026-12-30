use super::*;
use crate::marketplace::compatibility;
use crate::marketplace::hardware;
use crate::core::AppState;
use tauri::State;
pub(crate) async fn hf_model_as_marketplace(state: &State<'_, AppState>, repo_id: &str) -> Result<MarketplaceModel, String> {
    if let Some(reason) = crate::models::safety::repo_block_reason(repo_id) {
        return Err(crate::models::safety::user_message(
            crate::models::safety::SafetyLevel::Malicious,
            &[reason.clone()],
            Some(&reason),
        ));
    }
    let mp = mp_state(state);
    let token = mp.hf_token();
    let detail = mp.hf.repo_detail(repo_id, token.as_deref()).await.map_err(|e| e.to_string())?;
    let hw = hardware::snapshot();
    let mut model = hf_detail_to_model(&detail);
    compatibility::evaluate_model(&hw, &mut model, None);
    model.recommended_quant = compatibility::recommend_quant(&hw, &model);
    let dir = models_dir_of(state).await;
    mark_installed(std::slice::from_mut(&mut model), &dir);
    Ok(model)
}

pub(crate) fn hf_detail_to_model(d: &HfRepoDetail) -> MarketplaceModel {
    let s = &d.summary;
    let tags_l = s.tags.iter().map(|t| t.to_lowercase()).collect::<Vec<_>>();
    let vision = tags_l.iter().any(|t| t.contains("vision") || t == "image-text-to-text" || t == "multimodal")
        || s.pipeline_tag.as_deref().map(|p| p.contains("image")).unwrap_or(false);
    let mut quants = d.quantizations.clone();
    // Companion files always installed next to the weights: the best
    // mmproj projector (vision) + the best speculative draft head
    // (dflash…). Counted in weight_bytes() so compat estimates match
    // what llama-server will actually load.
    let companion = pick_best_mmproj(&d.mmproj_files).map(|f| f.size_bytes).unwrap_or(0)
        + pick_best_draft(&d.draft_files).map(|f| f.size_bytes).unwrap_or(0);
    for q in &mut quants {
        q.companion_bytes = companion;
    }
    MarketplaceModel {
        id: format!("hf:{}", s.id),
        source: ModelSource::HuggingFace,
        name: s.name.clone(),
        publisher: s.author.clone(),
        description: s.description.clone(),
        repo_id: Some(s.id.clone()),
        categories: vec!["experimental".into()],
        architecture: tags_l.iter().find(|t| t.starts_with("gguf") || t.contains("architecture")).cloned(),
        total_params_b: None,
        active_params_b: None,
        is_moe: false,
        context_length: None,
        quantizations: quants.split_off(0),
        recommended_quant: None,
        vision,
        tool_calling: Some(tags_l.iter().any(|t| t.contains("tool") || t.contains("function"))),
        license: s.license.clone(),
        downloads: Some(s.downloads),
        likes: Some(s.likes),
        last_modified: s.last_modified.clone(),
        tags: s.tags.clone(),
        recommended: false,
        is_new: false,
        website: Some(format!("https://huggingface.co/{}", s.id)),
        documentation: None,
        logo: None,
        cover: None,
        benchmarks: vec![],
        extra: serde_json::json!({
            "revision": d.revision,
            "gated": d.gated,
            "private": d.private,
            "has_gguf": d.has_gguf,
            "warnings": d.warnings,
            "mmproj_files": d.mmproj_files.iter().map(|f| serde_json::json!({
                "filename": f.filename, "url": f.url, "size_bytes": f.size_bytes
            })).collect::<Vec<_>>(),
            "draft_files": d.draft_files.iter().map(|f| serde_json::json!({
                "filename": f.filename, "url": f.url, "size_bytes": f.size_bytes
            })).collect::<Vec<_>>(),
            "other_files": d.other_files.iter().take(50).map(|f| serde_json::json!({
                "filename": f.filename, "size_bytes": f.size_bytes, "file_type": f.file_type
            })).collect::<Vec<_>>(),
        }),
        installed_file: None,
        duplicate_of: None,
    }
}

// ---------- Hugging Face explorer ----------

#[tauri::command]
pub async fn mp_hf_search(
    state: State<'_, AppState>,
    query: String,
    filters: Option<Vec<String>>,
    sort: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<HfRepoSummary>, String> {
    let mp = mp_state(&state);
    mp.hf.search(
        &query,
        filters.as_deref().unwrap_or(&[]),
        sort.as_deref().unwrap_or("downloads"),
        // Over-fetch so blocklisted repos can be filtered out without
        // shrinking the result page.
        limit.unwrap_or(24).saturating_mul(2).min(100),
        mp.hf_token().as_deref(),
    ).await.map_err(|e| e.to_string())
    .map(|mut repos| {
        repos.retain(|r| {
            crate::models::safety::repo_block_reason(&r.id).is_none()
        });
        repos.truncate(limit.unwrap_or(24) as usize);
        repos
    })
}

#[tauri::command]
pub async fn mp_hf_repo(state: State<'_, AppState>, repo_id: String) -> Result<HfRepoDetail, String> {
    if let Some(reason) = crate::models::safety::repo_block_reason(&repo_id) {
        return Err(crate::models::safety::user_message(
            crate::models::safety::SafetyLevel::Malicious,
            &[reason.clone()],
            Some(&reason),
        ));
    }
    let mp = mp_state(&state);
    let hw = hardware::snapshot();
    let token = mp.hf_token();
    let mut detail = mp.hf.repo_detail(&repo_id, token.as_deref()).await.map_err(|e| e.to_string())?;
    // Companion bytes (mmproj + draft head) count toward the memory
    // footprint — same rule as hf_detail_to_model.
    let companion = pick_best_mmproj(&detail.mmproj_files).map(|f| f.size_bytes).unwrap_or(0)
        + pick_best_draft(&detail.draft_files).map(|f| f.size_bytes).unwrap_or(0);
    // Evaluate compatibility for each quant (params unknown → None)
    for q in &mut detail.quantizations {
        q.companion_bytes = companion;
        q.compatibility = Some(compatibility::evaluate_with_params(&hw, q, None, None));
    }
    // Flag the best quantization: highest quality rank among those at
    // least "Compatible" (same policy as the catalog recommender).
    use crate::marketplace::quantization::quant_rank;
    let level_ok = |q: &QuantInfo| q.compatibility.as_ref()
        .map(|c| matches!(c.level, CompatLevel::Excellent | CompatLevel::Compatible | CompatLevel::Limited))
        .unwrap_or(false);
    let best_name = {
        let pool: Vec<&QuantInfo> = {
            let good: Vec<&QuantInfo> = detail.quantizations.iter().filter(|q| level_ok(q)).collect();
            if good.is_empty() { detail.quantizations.iter().collect() } else { good }
        };
        pool.iter().copied()
            .filter(|q| matches!(q.compatibility.as_ref().map(|c| &c.level),
                Some(CompatLevel::Excellent) | Some(CompatLevel::Compatible)))
            .max_by(|a, b| quant_rank(&a.name).cmp(&quant_rank(&b.name)).then(b.total_bytes.cmp(&a.total_bytes)))
            .or_else(|| pool.first().copied())
            .map(|q| q.name.clone())
    };
    if let Some(name) = best_name {
        if let Some(q) = detail.quantizations.iter_mut().find(|q| q.name == name) {
            q.recommended = true;
        }
    }
    Ok(detail)
}


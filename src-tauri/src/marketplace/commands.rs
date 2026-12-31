// Marketplace Tauri commands.
// Thin layer: validate input → call provider/engine → return typed data.
// All business logic lives in the marketplace module, not here.

use crate::marketplace::compatibility;
use crate::marketplace::hardware;
use crate::marketplace::recommendation::{self, ScoredModel};
use crate::marketplace::state::SharedMarketplace;
use crate::marketplace::types::*;
use crate::core::AppState;
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use tauri::State;

// ---------- helpers ----------

pub(crate) fn mp_state(state: &State<'_, AppState>) -> SharedMarketplace {
    state.marketplace.clone()
}

fn installed_files(models_dir: &std::path::Path) -> HashSet<String> {
    // Flat files + one level of per-model subdirectories.
    let mut files = HashSet::new();
    let mut dirs = vec![models_dir.to_path_buf()];
    if let Ok(rd) = std::fs::read_dir(models_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if let Some(n) = e.file_name().to_str() {
                files.insert(n.to_string());
            }
        }
    }
    for d in dirs.iter().skip(1) {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                if let Some(n) = e.file_name().to_str() {
                    files.insert(n.to_string());
                }
            }
        }
    }
    files
}

/// Directory name for a downloaded model: models/{slug}/ keeps each
/// model's shards + mmproj projector together instead of mixing every
/// file flat in the models folder.
pub(crate) fn model_dir_name(name: &str, fallback_id: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for c in name.chars().flat_map(|c| c.to_lowercase()) {
        if c.is_ascii_alphanumeric() || c == '_' {
            slug.push(c);
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') { slug.pop(); }
    if slug.len() > 60 { slug.truncate(60); while slug.ends_with('-') { slug.pop(); } }
    if slug.is_empty() {
        slug = format!("model-{}", &fallback_id.replace(|c: char| !c.is_ascii_alphanumeric(), "")[..8.min(fallback_id.len())]);
    }
    slug
}

pub(crate) fn mark_installed(models: &mut [MarketplaceModel], models_dir: &std::path::Path) {
    let files = installed_files(models_dir);
    for m in models.iter_mut() {
        m.installed_file = m.quantizations.iter()
            .flat_map(|q| q.files.iter())
            .map(|f| f.filename.clone())
            .find(|fn_| files.contains(fn_));
    }
}

pub(crate) async fn models_dir_of(state: &State<'_, AppState>) -> PathBuf {
    state.models_dir.lock().await.clone()
}

/// License text downloaded alongside an installed model. Licenses land
/// either in `models/licenses/` or inside each per-model subdir
/// (`models/{slug}/licenses/`) depending on the download path — both
/// are scanned. When nothing is stored locally, the repo's LICENSE is
/// fetched from Hugging Face on demand (covers models installed before
/// license fetching existed). Returns the raw file content.
#[tauri::command]
pub async fn mp_model_license(
    state: State<'_, AppState>,
    model_name: String,
    repo_id: Option<String>,
) -> Result<String, String> {
    let models_dir = models_dir_of(&state).await;
    let slug: String = model_name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .take(80).collect();
    let lower = slug.to_lowercase();

    let mut license_dirs = vec![models_dir.join("licenses")];
    if let Ok(rd) = std::fs::read_dir(&models_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                license_dirs.push(p.join("licenses"));
            }
        }
    }
    let mut candidates = Vec::new();
    for dir in &license_dirs {
        candidates.push(dir.join(format!("{}.txt", slug)));
        // Installed GGUF names carry quant/size suffixes the download
        // slug may not — fall back to a fuzzy scan on licenses folders.
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                let stem = name.trim_end_matches(".txt");
                let fuzzy = stem.len() >= 8 && (stem.contains(&lower) || lower.contains(stem));
                if stem == lower
                    || name.starts_with(&format!("{}.", lower))
                    || lower.starts_with(stem)
                    || fuzzy
                {
                    candidates.push(e.path());
                }
            }
        }
    }
    for c in candidates {
        if let Ok(text) = std::fs::read_to_string(&c) {
            if !text.trim().is_empty() {
                return Ok(text);
            }
        }
    }

    if let Some(repo) = repo_id.map(|r| r.trim().to_string()).filter(|r| !r.is_empty()) {
        if let Some(text) = fetch_hf_license(&state, &models_dir, &repo, &slug).await {
            return Ok(text);
        }
    }
    Err("No license file found for this model".into())
}

/// Fetch the repo's license file from Hugging Face and cache it under
/// `models/licenses/`. Returns the text on success. Best-effort: every
/// failure yields None so the caller can report "not found".
async fn fetch_hf_license(
    state: &State<'_, AppState>,
    models_dir: &std::path::Path,
    repo: &str,
    slug: &str,
) -> Option<String> {
    // repo must be exactly "owner/name".
    let mut segs = repo.split('/');
    let (owner, name) = (segs.next()?, segs.next()?);
    if owner.is_empty() || name.is_empty() || segs.next().is_some() {
        return None;
    }
    let ep = crate::marketplace::huggingface::hf_endpoint();
    let client = reqwest::Client::new();
    let token = state.marketplace.hf_token();
    for cand in crate::marketplace::download::LICENSE_CANDIDATES {
        let url = format!("{}/{}/resolve/main/{}", ep, repo, cand);
        let mut req = client.get(&url);
        // Token only goes to huggingface.co itself, never to a mirror.
        if url.starts_with("https://huggingface.co/") {
            if let Some(tok) = &token {
                req = req.header("Authorization", format!("Bearer {}", tok.trim()));
            }
        }
        let Ok(resp) = req.send().await else { continue };
        if !resp.status().is_success() { continue; }
        let Ok(bytes) = resp.bytes().await else { continue };
        if bytes.is_empty() || bytes.len() > 512 * 1024 { continue; }
        let Ok(text) = String::from_utf8(bytes.to_vec()) else { continue };
        if text.trim().is_empty() { continue; }
        // Cache for next time — never fail the read on a write error.
        let dir = models_dir.join("licenses");
        if std::fs::create_dir_all(&dir).is_ok() {
            let safe: String = slug.chars()
                .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
                .take(80).collect();
            let fname = if safe.is_empty() { "model".to_string() } else { safe };
            let _ = std::fs::write(dir.join(format!("{}.txt", fname)), &text);
        }
        return Some(text);
    }
    None
}

/// Aggregated inference metrics for an installed model — avg tokens per
/// response, generation/prefill speeds, run count, last use.
#[tauri::command]
pub async fn mp_model_metrics(state: State<'_, AppState>, model_name: String) -> Result<crate::core::ModelMetricsSummary, String> {
    state.db.model_metrics_summary(&model_name).map_err(|e| e.to_string())
}

/// Some catalog entries contain several files detected under the same
/// quant name (variants in different repo subdirs). Keep the largest —
/// it is the real model file, not a stub/preview.
fn dedupe_quants(m: &mut MarketplaceModel) {
    if m.quantizations.len() < 2 { return; }
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut out: Vec<QuantInfo> = Vec::with_capacity(m.quantizations.len());
    for q in m.quantizations.drain(..) {
        match seen.get(&q.name) {
            Some(&i) => {
                let better = q.total_bytes > out[i].total_bytes
                    || (q.total_bytes == out[i].total_bytes && q.recommended && !out[i].recommended);
                if better { out[i] = q; }
            }
            None => { seen.insert(q.name.clone(), out.len()); out.push(q); }
        }
    }
    m.quantizations = out;
}

pub(crate) fn enrich(models: &mut Vec<MarketplaceModel>, hw: &HardwareSnapshot, ctx: Option<u64>) {
    for m in models.iter_mut() {
        dedupe_quants(m);
        compatibility::evaluate_model(hw, m, ctx);
        m.recommended_quant = compatibility::recommend_quant(hw, m);
    }
}

/// Hardware signature — the enriched cache is only valid for identical hw.
fn hw_signature(hw: &HardwareSnapshot) -> String {
    let vram: u64 = hw.gpus.iter().map(|g| g.dedicated_vram_bytes).sum();
    format!("{}|{}|{}|{}", hw.total_ram_bytes, vram, hw.gpus.len(), hw.gpu_backend)
}

/// Fingerprint of the on-disk catalog — delegates to
/// CatalogManager::fingerprint so local catalogs
/// (AURALYNE_CATALOG_DIR) invalidate the enriched cache too.
fn catalog_fingerprint(mp: &SharedMarketplace) -> String {
    mp.catalog.fingerprint()
}

/// Catalog fully loaded + compatibility-enriched, cached per
/// (hardware, catalog) pair. Returns an owned clone — callers may
/// still mutate (mark_installed) safely. First call after a hardware
/// or catalog change pays the full evaluation cost; every subsequent
/// call is a memory copy.
async fn enriched_models(state: &State<'_, AppState>)
    -> Result<(Vec<MarketplaceModel>, CatalogStatus), String>
{
    let mp = mp_state(state);
    let hw = hardware::snapshot();
    let key = format!("{}|{}", hw_signature(&hw), catalog_fingerprint(&mp));
    {
        let guard = mp.enriched.lock().await;
        if let Some(snap) = guard.as_ref() {
            if snap.key == key {
                return Ok((snap.models.as_ref().clone(), snap.status.clone()));
            }
        }
    }
    let (mut models, status) = mp.catalog.load().await;
    enrich(&mut models, &hw, None);
    let arc = std::sync::Arc::new(models);
    *mp.enriched.lock().await = Some(crate::marketplace::state::EnrichedSnapshot {
        key,
        status: status.clone(),
        models: arc.clone(),
    });
    Ok((arc.as_ref().clone(), status))
}

// ---------- hardware / status ----------

#[tauri::command]
pub async fn mp_hardware(_state: State<'_, AppState>) -> Result<HardwareSnapshot, String> {
    Ok(hardware::snapshot())
}

/// Never-synced or >6h-old catalog → worth a background refresh.
fn catalog_is_stale(status: &CatalogStatus) -> bool {
    status.last_sync.as_ref()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|t| chrono::Utc::now().signed_duration_since(t.with_timezone(&chrono::Utc)).num_hours() >= 6)
        .unwrap_or(true)
}

/// Auto-sync when stale — background, never blocks the UI, and
/// `try_spawn_sync` coalesces concurrent triggers into one download.
fn maybe_auto_sync_catalog(mp: &SharedMarketplace, status: &CatalogStatus) {
    if catalog_is_stale(status) {
        mp.catalog.try_spawn_sync();
    }
}

#[tauri::command]
pub async fn mp_catalog_status(state: State<'_, AppState>) -> Result<CatalogStatus, String> {
    let (models, status) = mp_state(&state).catalog.load().await;
    let mut s = status;
    s.model_count = models.len();
    maybe_auto_sync_catalog(&mp_state(&state), &s);
    Ok(s)
}

#[tauri::command]
pub async fn mp_sync_catalog(state: State<'_, AppState>) -> Result<CatalogStatus, String> {
    let status = mp_state(&state).catalog.sync().await.map_err(|e| e.to_string())?;
    // Catalog changed on disk — drop the enriched cache.
    *mp_state(&state).enriched.lock().await = None;
    Ok(status)
}

// ---------- catalog browsing ----------

#[tauri::command]
pub async fn mp_list_catalog(state: State<'_, AppState>) -> Result<Vec<MarketplaceModel>, String> {
    let (mut models, _status) = enriched_models(&state).await?;
    let dir = models_dir_of(&state).await;
    mark_installed(&mut models, &dir);
    // Duplicate re-uploads (same base model, other publisher) are
    // hidden from browsing — their quants were merged into the
    // canonical entry; detail still resolves them by id.
    models.retain(|m| m.duplicate_of.is_none());
    // Precompute each score once (sort_by_cached_key) instead of
    // re-scoring inside the comparator — O(n) instead of O(n log n).
    models.sort_by_cached_key(|m| -(recommendation::score_value(m) as i64));
    Ok(models)
}

#[derive(Serialize)]
pub struct DiscoverSection {
    pub id: String,
    pub label: String,
    pub model: Option<ScoredModel>,
}

#[derive(Serialize)]
pub struct DiscoverPayload {
    pub hardware: HardwareSnapshot,
    pub catalog_status: CatalogStatus,
    pub sections: Vec<DiscoverSection>,
    pub top_models: Vec<ScoredModel>,
    pub new_models: Vec<ScoredModel>,
    pub light_models: Vec<ScoredModel>,
    /// Broader scored pool for role-based home picks (VRAM-window,
    /// MoE, category filters need more than the top-8).
    pub pool_models: Vec<ScoredModel>,
}

const SECTION_LABELS: &[(&str, &str)] = &[
    ("best_generalist", "Meilleur généraliste"),
    ("best_coding", "Meilleur programmation"),
    ("best_vision", "Meilleur vision"),
    ("best_reasoning", "Meilleur raisonnement"),
    ("best_lightweight", "Meilleur modèle léger"),
    ("best_long_context", "Meilleur longue conversation"),
    ("best_value", "Meilleur rapport qualité/performance"),
    ("new_releases", "Nouveautés"),
];

#[tauri::command]
pub async fn mp_discover(state: State<'_, AppState>) -> Result<DiscoverPayload, String> {
    let (models, status) = enriched_models(&state).await?;
    // Never-synced catalog (fresh install, first-run onboarding polls
    // this every ~2.5 s): kick the GitHub download in the background —
    // the next poll picks up the real catalog once it lands.
    maybe_auto_sync_catalog(&mp_state(&state), &status);
    let hw = hardware::snapshot();
    let mut models = models;
    models.retain(|m| m.duplicate_of.is_none());
    let dir = models_dir_of(&state).await;
    mark_installed(&mut models, &dir);

    let mut scored: Vec<ScoredModel> = models.iter().map(recommendation::score).collect();
    scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));

    let sections = SECTION_LABELS.iter().map(|(id, label)| DiscoverSection {
        id: id.to_string(),
        label: label.to_string(),
        model: recommendation::pick_for_section(&scored, id).cloned(),
    }).collect();

    let new_models = scored.iter().filter(|s| s.model.is_new).take(6).cloned().collect();
    let light_models = {
        let mut v: Vec<ScoredModel> = scored.iter()
            .filter(|s| s.model.quantizations.iter()
                .filter(|q| q.compatibility.as_ref().map(|c| c.level == CompatLevel::Excellent).unwrap_or(false))
                .map(|q| q.total_bytes).min().map(|b| b < 6_000_000_000).unwrap_or(false))
            .take(6).cloned().collect();
        v.sort_by_key(|s| s.model.quantizations.iter().map(|q| q.total_bytes).min().unwrap_or(u64::MAX));
        v
    };

    Ok(DiscoverPayload {
        hardware: hw,
        catalog_status: status,
        sections,
        top_models: scored.iter().take(8).cloned().collect(),
        new_models,
        light_models,
        pool_models: scored.iter().filter(|s| s.score >= 30.0).take(200).cloned().collect(),
    })
}

// ---------- categories ----------

const CATEGORY_DEFS: &[(&str, &str, &str)] = &[
    ("generalist", "Généralistes", "Modèles polyvalents pour le chat, la rédaction et les tâches variées."),
    ("coding", "Programmation", "Modèles spécialisés code : complétion, debug, refactoring, agents."),
    ("vision", "Vision", "Modèles multimodaux capables d'analyser images et documents."),
    ("reasoning", "Raisonnement", "Modèles à forte capacité de raisonnement et de réflexion."),
    ("long-context", "Longue conversation", "Grandes fenêtres de contexte pour documents et historiques longs."),
    ("lightweight", "Légers", "Petits modèles rapides, idéaux pour machines modestes."),
    ("audio", "Audio", "Modèles audio : reconnaissance et synthèse vocale."),
    ("image-generation", "Génération d'images", "Modèles de génération et d'édition d'images."),
    ("embeddings", "Embeddings", "Représentations vectorielles pour recherche et RAG."),
    ("tts", "Synthèse vocale", "Text-to-Speech."),
    ("stt", "Reconnaissance vocale", "Speech-to-Text."),
    ("translation", "Traduction", "Modèles de traduction automatique."),
    ("classification", "Classification", "Classification de texte et modération."),
    ("reranking", "Reranking", "Reclassement de résultats pour la recherche."),
    ("specialized", "Spécialisés", "Modèles dédiés à des domaines précis (sciences, droit, math…)."),
    ("experimental", "Expérimental", "Nouveautés et modèles en évaluation."),
    ("compatible", "Compatible avec votre machine", "Filtré dynamiquement selon le matériel détecté."),
];

#[derive(Serialize)]
pub struct CategoryInfo {
    pub id: String,
    pub label: String,
    pub description: String,
    pub model_count: usize,
    pub dynamic: bool,
    /// Optional icon name + per-language label/description overrides
    /// shipped by the remote catalog (categories.json).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_i18n: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_i18n: Option<serde_json::Map<String, serde_json::Value>>,
    /// Library-grid card this category customizes (frontend only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid: Option<String>,
}

#[tauri::command]
pub async fn mp_categories(state: State<'_, AppState>) -> Result<Vec<CategoryInfo>, String> {
    let (models, _s) = enriched_models(&state).await?;
    let models: Vec<MarketplaceModel> = models.into_iter()
        .filter(|m| m.duplicate_of.is_none()).collect();
    let remote = mp_state(&state).catalog.categories();
    // Remote categories.json replaces the built-in list when present —
    // the "compatible" pseudo-category is always appended.
    let defs: Vec<(String, String, String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>, Option<serde_json::Map<String, serde_json::Value>>, Option<String>)> =
        if remote.is_empty() {
            CATEGORY_DEFS.iter().map(|(id, l, d)| {
                (id.to_string(), l.to_string(), d.to_string(), None, None, None, None)
            }).collect()
        } else {
            let mut v: Vec<_> = remote.iter().map(|c| {
                (c.id.clone(), c.label.clone(), c.description.clone(),
                 c.icon.clone(), c.label_i18n.clone(), c.description_i18n.clone(), c.grid.clone())
            }).collect();
            v.sort_by_key(|c| c.0.clone());
            v
        };
    let mut out = Vec::new();
    for (id, label, desc, icon, label_i18n, desc_i18n, grid) in defs {
        let count = if id == "compatible" {
            models.iter().filter(|m| m.quantizations.iter()
                .any(|q| q.compatibility.as_ref().map(|c| matches!(c.level, CompatLevel::Excellent | CompatLevel::Compatible)).unwrap_or(false))).count()
        } else {
            models.iter().filter(|m| m.categories.iter().any(|c| c == &id)
                || (id == "lightweight" && m.tags.iter().any(|t| t == "lightweight"))
                || (id == "long-context" && m.context_length.map(|c| c >= 32768).unwrap_or(false))
            ).count()
        };
        out.push(CategoryInfo {
            id: id.clone(), label, description: desc, model_count: count,
            dynamic: id == "compatible",
            icon, label_i18n, description_i18n: desc_i18n, grid,
        });
    }
    // Ensure the dynamic "compatible" filter exists even when the
    // remote list forgot it.
    if !remote.is_empty() && !out.iter().any(|c| c.id == "compatible") {
        let count = models.iter().filter(|m| m.quantizations.iter()
            .any(|q| q.compatibility.as_ref().map(|c| matches!(c.level, CompatLevel::Excellent | CompatLevel::Compatible)).unwrap_or(false))).count();
        out.push(CategoryInfo {
            id: "compatible".into(), label: "Compatible avec votre machine".into(),
            description: String::new(), model_count: count, dynamic: true,
            icon: None, label_i18n: None, description_i18n: None, grid: None,
        });
    }
    Ok(out)
}

/// Resolve a catalog media reference (model logo/cover) to a `data:`
/// URL — fetched lazily from the cached release tag and stored on disk.
#[tauri::command]
pub async fn mp_media(state: State<'_, AppState>, reference: String) -> Result<String, String> {
    mp_state(&state)
        .catalog
        .media_data_url(&reference)
        .await
        .map_err(|e| e.to_string())
}

/// Models in a category (id or "compatible").
#[tauri::command]
pub async fn mp_category_models(state: State<'_, AppState>, category: String) -> Result<Vec<ScoredModel>, String> {
    let (mut models, _s) = enriched_models(&state).await?;
    let dir = models_dir_of(&state).await;
    mark_installed(&mut models, &dir);
    models.retain(|m| m.duplicate_of.is_none());

    let filtered: Vec<MarketplaceModel> = if category == "compatible" {
        models.into_iter().filter(|m| m.quantizations.iter()
            .any(|q| q.compatibility.as_ref().map(|c| matches!(c.level, CompatLevel::Excellent | CompatLevel::Compatible)).unwrap_or(false))).collect()
    } else {
        models.into_iter().filter(|m| {
            m.categories.iter().any(|c| c == &category)
                || m.tags.iter().any(|t| t == &category)
                || (category == "lightweight" && m.quantizations.iter().map(|q| q.total_bytes).min().map(|b| b < 6_000_000_000).unwrap_or(false))
                || (category == "long-context" && m.context_length.map(|c| c >= 32768).unwrap_or(false))
        }).collect()
    };
    let mut scored: Vec<ScoredModel> = filtered.iter().map(recommendation::score).collect();
    scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    Ok(scored)
}

// ---------- model detail ----------

#[tauri::command]
pub async fn mp_model_detail(state: State<'_, AppState>, model_id: String) -> Result<MarketplaceModel, String> {
    if let Some(rest) = model_id.strip_prefix("hf:") {
        return hf_model_as_marketplace(&state, rest).await;
    }
    let (mut models, _s) = enriched_models(&state).await?;
    let dir = models_dir_of(&state).await;
    mark_installed(&mut models, &dir);
    models.into_iter()
        .find(|m| m.id == model_id || m.id.strip_prefix("catalog:") == Some(model_id.as_str()))
        .ok_or_else(|| format!("Model not found: {}", model_id))
}

/// Convert an HF repo analysis into a MarketplaceModel for the detail page.
mod hf;
mod favorites;
mod downloads;
mod gguf;

pub use hf::*;
pub use favorites::*;
pub use downloads::*;
pub use gguf::*;



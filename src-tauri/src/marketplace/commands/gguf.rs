use super::*;
use crate::core::AppState;
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use std::path::PathBuf;
use std::time::Instant;
use tauri::{Manager, State};

#[derive(Serialize)]
pub struct GgufProbeResult {
    pub ok: bool,
    pub error: Option<String>,
    pub file_name: String,
    pub size_bytes: u64,
    pub name: Option<String>,
    pub architecture: Option<String>,
    pub quant_name: String,
    pub context_length: Option<u64>,
    pub llama_supported: bool,
    pub already_installed: bool,
    /// True when the file looks like a vision projector (mmproj) rather
    /// than a chat model — detected by filename or GGUF architecture.
    pub is_mmproj: bool,
    /// True for speculative-decoding draft heads (dflash/dspark/draft/
    /// eagle-N/mtp) — companions consumed via -md, never standalone models.
    pub is_draft: bool,
    /// GGUF supply-chain scan: "clean" | "suspicious" | "malicious".
    /// None when the file isn't a readable GGUF.
    pub safety_level: Option<String>,
    /// User-facing warning for suspicious/malicious findings (includes
    /// the Malspark research link). None when clean.
    pub safety_warning: Option<String>,
}

pub(crate) fn sanitize_model_name(s: &str) -> String {
    let cleaned: String = s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ' | '(' | ')') { c } else { '_' })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').chars().take(80).collect::<String>();
    if cleaned.is_empty() { "model".to_string() } else { cleaned }
}

/// Validate a local file as GGUF and extract header metadata.
/// Does NOT copy anything — the file stays where it is.
#[tauri::command]
pub async fn mp_gguf_probe(path: String) -> Result<GgufProbeResult, String> {
    let p = std::path::Path::new(&path);
    let meta = std::fs::metadata(p).map_err(|e| format!("Fichier inaccessible : {}", e))?;
    if !meta.is_file() { return Err("Le chemin ne pointe pas vers un fichier".into()); }
    let file_name = p.file_name().and_then(|n| n.to_str()).unwrap_or("model.gguf").to_string();
    if !crate::marketplace::quantization::is_gguf(&file_name) {
        return Ok(GgufProbeResult {
            ok: false, error: Some("Seuls les fichiers .gguf sont acceptés".into()),
            file_name, size_bytes: meta.len(), name: None, architecture: None,
            quant_name: "unknown".into(), context_length: None,
            llama_supported: false, already_installed: false, is_mmproj: false,
            is_draft: false, safety_level: None, safety_warning: None,
        });
    }
    let info = crate::models::gguf_meta::read_info(p);
    let Some(info) = info else {
        return Ok(GgufProbeResult {
            ok: false, error: Some("Fichier invalide : en-tête GGUF illisible ou corrompu".into()),
            file_name, size_bytes: meta.len(), name: None, architecture: None,
            quant_name: "unknown".into(), context_length: None,
            llama_supported: false, already_installed: false, is_mmproj: false,
            is_draft: false, safety_level: None, safety_warning: None,
        });
    };
    let arch_supported = info.architecture.as_deref()
        .map(|a| crate::models::gguf_meta::llama_cpp_supported(a)).unwrap_or(false);
    // Filename quant first, file_type header as fallback.
    let fname_quant = crate::marketplace::quantization::detect_quant(&file_name).name;
    let quant_name = if fname_quant != "unknown" {
        fname_quant
    } else {
        info.file_type.map(|ft| crate::models::gguf_meta::file_type_quant_name(ft).to_string())
            .unwrap_or_else(|| "unknown".to_string())
    };
    let is_mmproj = detect_mmproj(&file_name, info.architecture.as_deref(), arch_supported);
    let is_draft = is_draft_companion(&file_name);
    // Supply-chain scan: chat-template patterns known from real
    // malicious GGUF campaigns (Malspark/gguf-radar rules).
    let report = crate::models::safety::scan_gguf(p);
    let safety_warning = if report.level == crate::models::safety::SafetyLevel::Clean {
        None
    } else {
        Some(crate::models::safety::user_message(
            report.level,
            &report.reasons,
            None,
        ))
    };
    Ok(GgufProbeResult {
        ok: true, error: None,
        file_name, size_bytes: meta.len(),
        name: info.name, architecture: info.architecture,
        quant_name, context_length: info.context_length,
        llama_supported: arch_supported,
        already_installed: false, // filled by caller via models dir check
        is_mmproj,
        is_draft,
        safety_level: Some(report.level.as_str().to_string()),
        safety_warning,
    })
}

/// Draft-head companion heuristic shared by probe classification and
/// sibling auto-detection: marketplace draft names plus mtp-* heads.
fn is_draft_companion(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    crate::marketplace::quantization::is_draft_gguf(&lower) || lower.starts_with("mtp-")
}

/// Heuristic mmproj detection: filename markers first, then GGUF
/// architecture — a projector arch that is NOT a supported LLM arch.
fn detect_mmproj(file_name: &str, arch: Option<&str>, llama_supported: bool) -> bool {
    if crate::vision::mmproj::looks_like_mmproj(file_name) {
        return true;
    }
    match arch {
        Some(a) => {
            !llama_supported
                && crate::vision::mmproj::mmproj_compatible(None, a)
        }
        None => false,
    }
}

/// Copy `src` to `dest` in chunks, emitting `mp_import_progress` events so
/// the UI can show real progress on multi-GB files (a silent
/// `tokio::fs::copy` looks frozen forever).
async fn copy_with_progress(
    app: &tauri::AppHandle,
    src: &std::path::Path,
    dest: &std::path::Path,
    total: u64,
) -> Result<(), String> {
    let mut input = tokio::fs::File::open(src)
        .await
        .map_err(|e| format!("Cannot open source: {}", e))?;
    let mut output = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("Cannot create destination: {}", e))?;

    let mut buf = vec![0u8; 8 * 1024 * 1024];
    let mut copied: u64 = 0;
    let mut last_emit = Instant::now() - std::time::Duration::from_millis(300);
    loop {
        let n = input
            .read(&mut buf)
            .await
            .map_err(|e| format!("Read error during copy: {}", e))?;
        if n == 0 {
            break;
        }
        output
            .write_all(&buf[..n])
            .await
            .map_err(|e| format!("Write error during copy: {}", e))?;
        copied += n as u64;
        if last_emit.elapsed() >= std::time::Duration::from_millis(250) {
            last_emit = Instant::now();
            let payload = serde_json::json!({
                "copied_bytes": copied,
                "total_bytes": total,
                "percent": if total > 0 { (copied as f64 / total as f64 * 100.0).min(100.0) } else { 0.0 },
            });
            for (_label, w) in app.windows() {
                let _ = w.emit("mp_import_progress", payload.clone());
            }
        }
    }
    output
        .flush()
        .await
        .map_err(|e| format!("Flush error during copy: {}", e))?;
    Ok(())
}

#[derive(Serialize)]
pub struct GgufImportResult {
    pub file_name: String,
    pub renamed: bool,
    /// Supply-chain warnings (suspicious chat-template findings) to
    /// surface to the user after a successful import.
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Multi-file (Ollama-style) import helpers
// ---------------------------------------------------------------------------

/// Split a GGUF stem into (model prefix, shard suffix).
/// "Qwen-00001-of-00002" -> Some(("Qwen", "-00001-of-00002")).
fn shard_parts(stem: &str) -> Option<(&str, &str)> {
    let (prefix, suffix) = stem.rsplit_once("-of-")?;
    let (name_part, num) = prefix.rsplit_once('-')?;
    if !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
        && !suffix.is_empty()
        && suffix.chars().all(|c| c.is_ascii_digit())
    {
        Some((name_part, &stem[name_part.len()..]))
    } else {
        None
    }
}

fn gguf_stem_of(file_name: &str) -> &str {
    file_name
        .strip_suffix(".gguf")
        .or_else(|| file_name.strip_suffix(".GGUF"))
        .unwrap_or(file_name)
}

/// Role an extra GGUF plays relative to the main model being imported.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtraKind {
    /// Shard of the same sharded model (`-0000N-of-0000M` suffix kept).
    Shard,
    /// Speculative-decoding draft head.
    Draft,
    /// Vision projector.
    Mmproj,
    /// Unrelated file — explicit picks are rejected, auto-scan skips them.
    Other,
}

/// Classify `file_name` against the main model's shard prefix.
fn classify_extra_gguf(file_name: &str, main_prefix: &str) -> ExtraKind {
    let lower = file_name.to_lowercase();
    if !lower.ends_with(".gguf") {
        return ExtraKind::Other;
    }
    let stem = &lower[..lower.len() - 5];
    if let Some((prefix, _)) = shard_parts(stem) {
        return if prefix == main_prefix {
            ExtraKind::Shard
        } else {
            ExtraKind::Other
        };
    }
    if stem == main_prefix {
        // Same model, non-sharded duplicate name — nothing to add.
        return ExtraKind::Other;
    }
    if crate::vision::mmproj::looks_like_mmproj(&lower)
        || crate::marketplace::quantization::is_mmproj(&lower)
    {
        return ExtraKind::Mmproj;
    }
    if is_draft_companion(&lower) {
        return ExtraKind::Draft;
    }
    ExtraKind::Other
}

/// Scan the main file's directory for Ollama-style companions: sibling
/// shards of the same model plus draft/mmproj sidecars. Returns
/// (path, kind) sorted by file name; the caller dedupes and ranks.
fn sibling_extras(src: &std::path::Path, main_prefix: &str) -> Vec<(PathBuf, ExtraKind)> {
    let Some(dir) = src.parent() else { return Vec::new() };
    let mut names: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect(),
        Err(_) => return Vec::new(),
    };
    names.sort();
    names
        .into_iter()
        .filter(|p| p != src)
        .filter_map(|p| {
            let fname = p.file_name()?.to_str()?;
            match classify_extra_gguf(fname, main_prefix) {
                ExtraKind::Other => None,
                kind => Some((p, kind)),
            }
        })
        .collect()
}

/// Copy `src` into `dest_dir` under an explicit `dest_name` (used for
/// model shards whose `-0000N-of-0000M` suffix must be preserved).
async fn copy_shard_named(
    app: &tauri::AppHandle,
    src: &std::path::Path,
    dest_dir: &std::path::Path,
    dest_name: &str,
) -> Result<(), String> {
    let meta = std::fs::metadata(src)
        .map_err(|e| format!("Fichier shard inaccessible : {}", e))?;
    if !meta.is_file() {
        return Err("Le shard n'est pas un fichier".into());
    }
    let dest = dest_dir.join(dest_name);
    if dest.exists() {
        let same = std::fs::metadata(&dest).ok().map(|m| m.len()) == Some(meta.len());
        if same {
            return Ok(());
        }
        return Err(format!("'{}' existe déjà dans le dossier du modèle", dest_name));
    }
    let src_canon = src.canonicalize().unwrap_or_else(|_| src.to_path_buf());
    let dest_dir_canon = dest_dir.canonicalize().unwrap_or_else(|_| dest_dir.to_path_buf());
    if src_canon.parent() == Some(dest_dir_canon.as_path()) {
        if src.file_name().and_then(|n| n.to_str()) != Some(dest_name) {
            std::fs::rename(src, &dest).map_err(|e| format!("Renommage impossible : {}", e))?;
        }
        return Ok(());
    }
    copy_with_progress(app, src, &dest, meta.len()).await
}

/// Copy a probed GGUF into its own per-model subdirectory
/// (`models/{slug}/file.gguf`, same layout as marketplace downloads),
/// optionally renaming it, then refresh the model cache.
/// Copy `src` into `dest_dir` (used for companion files picked in the
/// import dialog: MTP/zflash draft heads, mmproj projectors). Keeps the
/// source basename; mmproj files get the "mmproj-" prefix when missing.
async fn copy_companion(
    app: &tauri::AppHandle,
    src_path: &str,
    dest_dir: &std::path::Path,
    force_mmproj_prefix: bool,
) -> Result<String, String> {
    let src = PathBuf::from(src_path);
    let meta = std::fs::metadata(&src).map_err(|e| format!("Fichier compagnon inaccessible : {}", e))?;
    if !meta.is_file() { return Err("Le fichier compagnon n'est pas un fichier".into()); }
    let mut name = src.file_name().and_then(|n| n.to_str()).unwrap_or("companion.gguf").to_string();
    if force_mmproj_prefix && !name.to_lowercase().contains("mmproj") {
        name = format!("mmproj-{}", name);
    }
    let dest = dest_dir.join(&name);
    if dest.exists() {
        let same = std::fs::metadata(&dest).ok().map(|m| m.len()) == Some(meta.len());
        if same { return Ok(name); }
        return Err(format!("'{}' existe déjà dans le dossier du modèle", name));
    }
    copy_with_progress(app, &src, &dest, meta.len()).await?;
    Ok(name)
}

#[tauri::command]
pub async fn mp_gguf_import(
    path: String,
    custom_name: Option<String>,
    draft_path: Option<String>,
    mmproj_path: Option<String>,
    extra_files: Option<Vec<String>>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<GgufImportResult, String> {
    // Re-validate: the probe result is never trusted blindly.
    let probe = mp_gguf_probe(path.clone()).await?;
    if !probe.ok {
        return Err(probe.error.unwrap_or_else(|| "Fichier GGUF invalide".into()));
    }
    if probe.is_mmproj {
        return Err("Ce fichier ressemble à un mmproj (projecteur vision). Utilisez l'import mmproj et choisissez le modèle cible.".into());
    }

    let src = PathBuf::from(&path);

    // Supply-chain gate: known-malicious GGUFs (poisoned chat templates,
    // hidden RAT overlays — see Malspark/gguf-radar) are refused before
    // anything is copied. Suspicious findings import but surface a
    // warning to the user.
    let mut import_warnings: Vec<String> = Vec::new();
    {
        let report = crate::models::safety::scan_gguf(&src);
        match report.level {
            crate::models::safety::SafetyLevel::Malicious => {
                return Err(crate::models::safety::user_message(
                    report.level, &report.reasons, None,
                ));
            }
            crate::models::safety::SafetyLevel::Suspicious => {
                import_warnings.push(crate::models::safety::user_message(
                    report.level, &report.reasons, None,
                ));
            }
            crate::models::safety::SafetyLevel::Clean => {}
        }
    }
    let dir = models_dir_of(&state).await;
    let _ = std::fs::create_dir_all(&dir);

    let main_stem = gguf_stem_of(&probe.file_name);
    let main_shard_suffix = shard_parts(main_stem).map(|(_, s)| s.to_string());
    // Lowercase prefix shared by every shard of this model.
    let main_prefix = shard_parts(main_stem)
        .map(|(p, _)| p.to_lowercase())
        .unwrap_or_else(|| main_stem.to_lowercase());

    // Custom base name: strip ".gguf" and any shard suffix BEFORE
    // sanitizing, otherwise a pasted "model-00001-of-00002.gguf" would
    // produce doubled "-of-00002-of-00002" names and break the shard
    // pattern llama.cpp relies on.
    let custom_base = custom_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let mut b = s.to_string();
            if b.len() >= 5 && b[b.len() - 5..].eq_ignore_ascii_case(".gguf") {
                b.truncate(b.len() - 5);
            }
            if let Some((prefix, _)) = shard_parts(b.trim_end()) {
                b = prefix.to_string();
            }
            sanitize_model_name(b.trim())
        });

    // Slug for the per-model folder: custom name > detected model name >
    // file stem (shard suffix stripped so all shards share one folder).
    let slug_source = custom_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| probe.name.clone())
        .unwrap_or_else(|| {
            shard_parts(main_stem)
                .map(|(p, _)| p.to_string())
                .unwrap_or_else(|| main_stem.to_string())
        });
    let slug = super::model_dir_name(&slug_source, &slug_source);
    let dest_dir = dir.join(&slug);
    let _ = std::fs::create_dir_all(&dest_dir);

    // Sharded mains keep their "-0000N-of-0000M" suffix even when renamed —
    // llama.cpp only recognises the shard pattern.
    let mut dest_name = probe.file_name.clone();
    if let Some(base) = &custom_base {
        dest_name = match &main_shard_suffix {
            Some(suf) => format!("{}{}.gguf", base, suf),
            None => format!("{}.gguf", base),
        };
    }
    // Never clobber an existing different file.
    let dest = dest_dir.join(&dest_name);
    let src_canon = src.canonicalize().unwrap_or_else(|_| src.clone());
    let already_inside = src_canon.parent() == Some(dest_dir.as_path());
    if dest.exists() && !already_inside {
        let same = std::fs::metadata(&dest).ok().map(|m| m.len()) == Some(probe.size_bytes)
            && dest.file_name().and_then(|n| n.to_str()) == Some(probe.file_name.as_str());
        if !same {
            return Err(format!("Un fichier '{}' existe déjà dans le dossier du modèle", dest_name));
        }
    }

    let final_name = if already_inside {
        // Already in the right folder: just rename if a custom name was given.
        let current = src.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        if dest_name != current {
            let target = dest_dir.join(&dest_name);
            if target.exists() { return Err(format!("'{}' existe déjà", dest_name)); }
            std::fs::rename(&src, &target).map_err(|e| format!("Renommage impossible : {}", e))?;
        }
        dest_name
    } else {
        // Chunked copy with progress events (multi-GB safe + visible).
        copy_with_progress(&app, &src, &dest, probe.size_bytes).await?;
        dest_name
    };

    // --- Companions: explicit picks + extra_files + sibling auto-detect ---
    // (path, kind, shard_suffix). Canonical-path dedupe against `src`.
    let mut companions: Vec<(PathBuf, ExtraKind, String)> = Vec::new();
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    seen.insert(src_canon.clone());
    let push_extra = |p: PathBuf, kind: ExtraKind, companions: &mut Vec<(PathBuf, ExtraKind, String)>, seen: &mut std::collections::HashSet<PathBuf>| {
        let canon = p.canonicalize().unwrap_or_else(|_| p.clone());
        if !seen.insert(canon) {
            return;
        }
        let suffix = p
            .file_name()
            .and_then(|n| n.to_str())
            .map(gguf_stem_of)
            .and_then(|stem| shard_parts(stem).map(|(_, s)| s.to_string()))
            .unwrap_or_default();
        companions.push((p, kind, suffix));
    };

    // Explicit dialog picks (single draft / single mmproj).
    if let Some(d) = draft_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        push_extra(PathBuf::from(d), ExtraKind::Draft, &mut companions, &mut seen);
    }
    if let Some(m) = mmproj_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        push_extra(PathBuf::from(m), ExtraKind::Mmproj, &mut companions, &mut seen);
    }

    // Multi-file selection: every extra GGUF the user picked alongside the
    // main file is classified — shards of the same model, draft heads and
    // mmproj projectors are imported; anything else is rejected so two
    // unrelated models can't be merged into one folder by accident.
    if let Some(extras) = extra_files.as_ref() {
        for e in extras {
            let p = PathBuf::from(e);
            let fname = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            match classify_extra_gguf(&fname, &main_prefix) {
                ExtraKind::Other => {
                    return Err(format!(
                        "'{}' ne semble pas appartenir à ce modèle (ni shard, ni draft, ni mmproj)",
                        fname
                    ));
                }
                kind => push_extra(p, kind, &mut companions, &mut seen),
            }
        }
    }

    // Ollama-style folder import: when the main file lives in its own
    // directory (not loose in the models root, where unrelated sidecars
    // also live), sibling shards/drafts/mmproj are pulled in automatically.
    let src_dir = src_canon.parent().map(|p| p.to_path_buf());
    let models_dir_canon = dir.canonicalize().unwrap_or_else(|_| dir.clone());
    let auto_scan = src_dir.as_deref() != Some(models_dir_canon.as_path());
    if auto_scan {
        let mut auto = sibling_extras(&src, &main_prefix);
        auto.retain(|(p, _)| {
            let canon = p.canonicalize().unwrap_or_else(|_| p.clone());
            !seen.contains(&canon)
        });
        // At most one auto draft (best quant rank) and one auto mmproj —
        // explicit/extra picks always win and are never displaced.
        let has_draft = companions.iter().any(|(_, k, _)| *k == ExtraKind::Draft);
        let has_mmproj = companions.iter().any(|(_, k, _)| *k == ExtraKind::Mmproj);
        let mut auto_draft: Option<(PathBuf, u8)> = None;
        let mut auto_mmproj: Option<PathBuf> = None;
        for (p, kind) in auto {
            match kind {
                ExtraKind::Shard => {
                    let canon = p.canonicalize().unwrap_or_else(|_| p.clone());
                    seen.insert(canon);
                    let suffix = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(gguf_stem_of)
                        .and_then(|stem| shard_parts(stem).map(|(_, s)| s.to_string()))
                        .unwrap_or_default();
                    companions.push((p, ExtraKind::Shard, suffix));
                }
                ExtraKind::Draft if !has_draft => {
                    let rank = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(crate::marketplace::quantization::draft_file_rank)
                        .unwrap_or(4);
                    if auto_draft.as_ref().map(|(_, r)| rank < *r).unwrap_or(true) {
                        auto_draft = Some((p, rank));
                    }
                }
                ExtraKind::Mmproj if !has_mmproj && auto_mmproj.is_none() => {
                    auto_mmproj = Some(p);
                }
                _ => {}
            }
        }
        if let Some((p, _)) = auto_draft {
            push_extra(p, ExtraKind::Draft, &mut companions, &mut seen);
        }
        if let Some(p) = auto_mmproj {
            push_extra(p, ExtraKind::Mmproj, &mut companions, &mut seen);
        }
    }

    // Scan every companion BEFORE copying: a poisoned shard/draft/
    // mmproj is as dangerous as a poisoned main file.
    for (xpath, _, _) in &companions {
        let report = crate::models::safety::scan_gguf(xpath);
        match report.level {
            crate::models::safety::SafetyLevel::Malicious => {
                return Err(format!(
                    "{}: {}",
                    xpath
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("fichier compagnon"),
                    crate::models::safety::user_message(
                        report.level, &report.reasons, None,
                    )
                ));
            }
            crate::models::safety::SafetyLevel::Suspicious => {
                import_warnings.push(crate::models::safety::user_message(
                    report.level, &report.reasons, None,
                ));
            }
            crate::models::safety::SafetyLevel::Clean => {}
        }
    }

    for (xpath, kind, suffix) in &companions {
        match kind {
            ExtraKind::Shard => {
                let name = match &custom_base {
                    Some(b) => format!("{}{}.gguf", b, suffix),
                    None => xpath
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("shard.gguf")
                        .to_string(),
                };
                copy_shard_named(&app, xpath, &dest_dir, &name).await?;
            }
            ExtraKind::Draft => {
                copy_companion(&app, &xpath.to_string_lossy(), &dest_dir, false).await?;
            }
            ExtraKind::Mmproj => {
                copy_companion(&app, &xpath.to_string_lossy(), &dest_dir, true).await?;
            }
            ExtraKind::Other => {}
        }
    }

    // Refresh discovery so the model appears immediately.
    *state.discovered_models.lock().await = None;

    let renamed = final_name != probe.file_name;
    Ok(GgufImportResult { file_name: final_name, renamed, warnings: import_warnings })
}

/// Import a local mmproj (vision projector) GGUF into the folder of an
/// installed model. `model` accepts a model name, file name or folder
/// slug — resolved against `models/{slug}/` subdirectories and flat files.
#[tauri::command]
pub async fn mp_mmproj_import(
    path: String,
    model: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<GgufImportResult, String> {
    let probe = mp_gguf_probe(path.clone()).await?;
    if !probe.ok {
        return Err(probe.error.unwrap_or_else(|| "Fichier GGUF invalide".into()));
    }
    if !probe.is_mmproj {
        // Soft warning only: arch-unreadable projectors still pass.
        println!("[MMProj] Importing '{}' — mmproj detection was inconclusive", probe.file_name);
    }
    let src = PathBuf::from(&path);

    // Same supply-chain gate as the model import path.
    let mut import_warnings: Vec<String> = Vec::new();
    {
        let report = crate::models::safety::scan_gguf(&src);
        match report.level {
            crate::models::safety::SafetyLevel::Malicious => {
                return Err(crate::models::safety::user_message(
                    report.level, &report.reasons, None,
                ));
            }
            crate::models::safety::SafetyLevel::Suspicious => {
                import_warnings.push(crate::models::safety::user_message(
                    report.level, &report.reasons, None,
                ));
            }
            crate::models::safety::SafetyLevel::Clean => {}
        }
    }
    let dir = models_dir_of(&state).await;

    // Resolve the target model's directory.
    let dest_dir = resolve_model_dir(&dir, &model)
        .ok_or_else(|| format!("Modèle '{}' introuvable dans le dossier des modèles", model))?;

    // mmproj candidates must carry "mmproj" in their name to be picked up
    // reliably — prefix when missing.
    let mut dest_name = probe.file_name.clone();
    if !dest_name.to_lowercase().contains("mmproj") {
        dest_name = format!("mmproj-{}", dest_name);
    }
    let dest = dest_dir.join(&dest_name);
    if dest.exists() {
        let same = std::fs::metadata(&dest).ok().map(|m| m.len()) == Some(probe.size_bytes);
        if !same {
            return Err(format!("Un fichier '{}' existe déjà dans le dossier du modèle", dest_name));
        }
        return Ok(GgufImportResult { file_name: dest_name, renamed: true, warnings: import_warnings });
    }

    let src_canon = src.canonicalize().unwrap_or_else(|_| src.clone());
    let dest_dir_canon = dest_dir.canonicalize().unwrap_or_else(|_| dest_dir.clone());
    if src_canon.parent() == Some(dest_dir_canon.as_path()) {
        // Already next to the model: just rename if needed.
        let current = src.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        if dest_name != current {
            std::fs::rename(&src, &dest).map_err(|e| format!("Renommage impossible : {}", e))?;
        }
    } else {
        copy_with_progress(&app, &src, &dest, probe.size_bytes).await?;
    }

    *state.discovered_models.lock().await = None;
    Ok(GgufImportResult { file_name: dest_name, renamed: true, warnings: import_warnings })
}

/// Find the directory holding a model's GGUF file(s): a `models/{slug}/`
/// subdirectory whose slug or contained file names match `model`, or the
/// flat models dir when the model file sits at top level.
fn resolve_model_dir(models_dir: &std::path::Path, model: &str) -> Option<PathBuf> {
    // Direct path wins: an existing directory, or a .gguf file whose
    // parent directory is the model's folder (flat or per-model).
    let direct = std::path::Path::new(model);
    if direct.is_dir() {
        return Some(direct.to_path_buf());
    }
    if direct.is_file()
        && direct.extension().and_then(|x| x.to_str()) == Some("gguf")
    {
        return direct.parent().map(|p| p.to_path_buf());
    }

    let needle = model.trim().to_lowercase();
    let slug = super::model_dir_name(model, model).to_lowercase();

    let mut flat_match: Option<PathBuf> = None;
    let entries = std::fs::read_dir(models_dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            let dname = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            if dname == slug || (!needle.is_empty() && dname.contains(&needle)) {
                return Some(p);
            }
            // Slug didn't match the dir name: check contained GGUF stems.
            if let Ok(inner) = std::fs::read_dir(&p) {
                for f in inner.flatten() {
                    let fp = f.path();
                    if fp.extension().and_then(|x| x.to_str()) != Some("gguf") {
                        continue;
                    }
                    if fp.file_name().and_then(|n| n.to_str()).map(|n| n.to_lowercase().contains("mmproj")).unwrap_or(false) {
                        continue;
                    }
                    let stem = fp.file_stem().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
                    if stem.contains(&needle) || needle.contains(&stem) {
                        return Some(p.clone());
                    }
                }
            }
        } else if p.is_file()
            && p.extension().and_then(|x| x.to_str()) == Some("gguf")
        {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            if name.contains("mmproj") {
                continue;
            }
            if name.contains(&needle) || needle.contains(name.trim_end_matches(".gguf")) {
                flat_match = Some(models_dir.to_path_buf());
            }
        }
    }
    flat_match
}


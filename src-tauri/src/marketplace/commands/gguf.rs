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
        });
    }
    let info = crate::models::gguf_meta::read_info(p);
    let Some(info) = info else {
        return Ok(GgufProbeResult {
            ok: false, error: Some("Fichier invalide : en-tête GGUF illisible ou corrompu".into()),
            file_name, size_bytes: meta.len(), name: None, architecture: None,
            quant_name: "unknown".into(), context_length: None,
            llama_supported: false, already_installed: false, is_mmproj: false,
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
    Ok(GgufProbeResult {
        ok: true, error: None,
        file_name, size_bytes: meta.len(),
        name: info.name, architecture: info.architecture,
        quant_name, context_length: info.context_length,
        llama_supported: arch_supported,
        already_installed: false, // filled by caller via models dir check
        is_mmproj,
    })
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
    let dir = models_dir_of(&state).await;
    let _ = std::fs::create_dir_all(&dir);

    let mut dest_name = probe.file_name.clone();
    // Slug for the per-model folder: custom name > detected model name >
    // file stem. Keeps each model + its mmproj together.
    let slug_source = custom_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| probe.name.clone())
        .unwrap_or_else(|| {
            probe
                .file_name
                .trim_end_matches(".gguf")
                .to_string()
        });
    let slug = super::model_dir_name(&slug_source, &slug_source);
    let dest_dir = dir.join(&slug);
    let _ = std::fs::create_dir_all(&dest_dir);

    if let Some(custom) = custom_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let base = sanitize_model_name(custom);
        dest_name = if base.to_lowercase().ends_with(".gguf") { base } else { format!("{}.gguf", base) };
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

    // Companion files picked in the import dialog (MTP/zflash draft,
    // mmproj projector) land in the same per-model folder.
    if let Some(d) = draft_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        copy_companion(&app, d, &dest_dir, false).await?;
    }
    if let Some(m) = mmproj_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        copy_companion(&app, m, &dest_dir, true).await?;
    }

    // Refresh discovery so the model appears immediately.
    *state.discovered_models.lock().await = None;

    let renamed = final_name != probe.file_name;
    Ok(GgufImportResult { file_name: final_name, renamed })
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
        return Ok(GgufImportResult { file_name: dest_name, renamed: true });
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
    Ok(GgufImportResult { file_name: dest_name, renamed: true })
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


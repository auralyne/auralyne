// Speculative-decoding draft head discovery.
//
// Repos ship draft models next to the main GGUF (dflash-*.gguf,
// dspark-*, eagleN-*, …). When one is present and the user enabled the
// MTP toggle, llama-server gets `-md <draft> --spec-type draft-dflash2`
// instead of (or on top of nothing — external drafts replace the
// embedded NextN head path).
//
// Ownership matters: picking another model's draft would make
// llama-server fail at load (tensor mismatch). Candidates are accepted
// unconditionally inside a dedicated per-model subdirectory; in a
// shared/flat directory the draft filename must contain the model's
// first name token (same rule as mmproj name_match).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// A draft-head GGUF found next to the model file.
#[derive(Debug, Clone)]
pub struct DraftFile {
    pub path: PathBuf,
    pub file_name: String,
    pub size_bytes: u64,
    /// Draft family token: "dflash" | "dspark" | "eagle" | "draft" | "other".
    pub kind: String,
}

fn is_gguf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("gguf"))
        .unwrap_or(false)
}

fn draft_kind(lower_name: &str) -> &'static str {
    if lower_name.contains("dflash") || lower_name.contains("dfly") {
        "dflash"
    } else if lower_name.contains("dspark") {
        "dspark"
    } else if lower_name.contains("eagle") {
        "eagle"
    } else if lower_name.contains("draft") {
        "draft"
    } else {
        "other"
    }
}

impl DraftFile {
    /// llama-server args to run this draft for speculative decoding, or
    /// None when the family/spec-type is unsupported or the runtime is
    /// too old (probe mirrors server_supports_media_path).
    pub fn launch_args(&self, server_path: &Path) -> Option<Vec<String>> {
        // Only DFlash-family drafts are wired today — other families need
        // their own --spec-type mapping and acceptance tuning.
        if self.kind != "dflash" {
            return None;
        }
        // The GGUF's general.architecture selects the spec-type:
        // "dflash" -> draft-dflash, "dflash2" -> draft-dflash2. Passing
        // the wrong one makes llama-server silently drop speculative
        // decoding ("--spec-type X does not match the draft model: use Y")
        // after paying the draft load cost. Unknown/unreadable arch
        // keeps the previous default.
        let arch = crate::models::gguf_meta::read_architecture(&self.path)
            .unwrap_or_default()
            .to_lowercase();
        let spec_type = match arch.as_str() {
            "dflash" => "draft-dflash",
            "dflash2" => "draft-dflash2",
            _ => "draft-dflash2",
        };
        if !crate::core::client::monitored::server_supports_flags(
            server_path,
            &["--model-draft", spec_type],
        ) {
            return None;
        }
        Some(vec![
            "-md".to_string(),
            self.path.display().to_string(),
            "--spec-type".to_string(),
            spec_type.to_string(),
            "--spec-draft-n-max".to_string(),
            "15".to_string(),
        ])
    }
}

/// Select the best draft companion for `model_path`, or None.
///
/// Ranking mirrors the download pick (`quantization::draft_file_rank`):
/// Q8_0 drafts maximize token acceptance, FP drafts are last resort.
pub fn select_draft(model_path: &Path) -> Option<DraftFile> {
    let dir = model_path.parent()?;
    let model_stem = model_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    // First significant name token ("muse" for Muse-Glimmer-…, "qwen3"
    // for Qwen3-8B) — required when the directory hosts several models.
    let name_token = model_stem
        .split(['-', '_', '.'])
        .find(|t| t.len() >= 4)
        .map(|t| t.to_string());

    let mut main_groups: HashSet<String> = HashSet::new();
    let mut candidates: Vec<DraftFile> = Vec::new();

    let Ok(rd) = std::fs::read_dir(dir) else { return None };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() || !is_gguf(&p) {
            continue;
        }
        let fname = e.file_name().to_string_lossy().to_string();
        let lower = fname.to_lowercase();
        if crate::marketplace::quantization::is_draft_gguf(&lower) {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            candidates.push(DraftFile {
                path: p,
                file_name: fname,
                size_bytes: size,
                kind: draft_kind(&lower).to_string(),
            });
            continue;
        }
        // Count distinct main-model groups (shards share a shard_key) to
        // detect shared/flat directories.
        if !crate::marketplace::quantization::is_mmproj(&lower)
            && !crate::marketplace::quantization::is_auxiliary_gguf(&lower)
        {
            main_groups.insert(crate::marketplace::quantization::shard_key(&fname).to_lowercase());
        }
    }
    if candidates.is_empty() {
        return None;
    }

    let shared_dir = main_groups.len() > 1;
    let mut best: Option<DraftFile> = None;
    let mut best_key = (u8::MAX, u64::MAX);
    for c in candidates {
        if shared_dir {
            let owned = name_token
                .as_ref()
                .map(|t| c.file_name.to_lowercase().contains(t.as_str()))
                .unwrap_or(false);
            if !owned {
                continue;
            }
        }
        let key = (
            crate::marketplace::quantization::draft_file_rank(&c.file_name),
            c.size_bytes,
        );
        if key < best_key {
            best_key = key;
            best = Some(c);
        }
    }
    best
}

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum CapabilityStatus {
    Supported,
    Unsupported,
    Unknown,
}

impl Default for CapabilityStatus {
    fn default() -> Self {
        CapabilityStatus::Unknown
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisionCapability {
    pub status: CapabilityStatus,
    pub requires_mmproj: bool,
    pub mmproj_available: bool,
    pub mmproj_path: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThinkingCapability {
    pub status: CapabilityStatus,
    pub enabled_by_default: bool,
    pub controllable: bool,
    /// Template reads an `enable_thinking` boolean kwarg (Qwen-style
    /// on/off). False for effort-only templates like gpt-oss harmony,
    /// where reasoning cannot be disabled — only its effort tuned.
    pub has_enable_thinking: bool,
    pub effort_levels: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCapability {
    pub status: CapabilityStatus,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCapabilitiesDetailed {
    pub vision: VisionCapability,
    pub thinking: ThinkingCapability,
    pub tools: ToolCapability,
}

impl Default for VisionCapability {
    fn default() -> Self {
        Self {
            status: CapabilityStatus::Unknown,
            requires_mmproj: false,
            mmproj_available: false,
            mmproj_path: None,
            reason: "Not detected".to_string(),
        }
    }
}

impl Default for ThinkingCapability {
    fn default() -> Self {
        Self {
            status: CapabilityStatus::Unknown,
            enabled_by_default: false,
            controllable: false,
            has_enable_thinking: false,
            effort_levels: Vec::new(),
            reason: "Not detected".to_string(),
        }
    }
}

impl Default for ModelCapabilitiesDetailed {
    fn default() -> Self {
        Self {
            vision: VisionCapability::default(),
            thinking: ThinkingCapability::default(),
            tools: ToolCapability {
                status: CapabilityStatus::Supported,
                reason: "Tools enabled for all models".to_string(),
            },
        }
    }
}

/// Thinking controls advertised by a chat template, parsed from the
/// template text itself (works for GGUF-embedded templates and the
/// llama-server /props `chat_template` field alike).
#[derive(Debug, Clone, Default)]
pub struct TemplateThinkingInfo {
    /// Template reads an `enable_thinking` boolean kwarg (Qwen-style
    /// on/off switch).
    pub has_enable_thinking: bool,
    /// Template reads a `reasoning_effort` kwarg at all (gpt-oss harmony,
    /// Qwen4-style effort tuples).
    pub mentions_reasoning_effort: bool,
    /// Selectable effort levels, sorted weakest→strongest. 'off'/'none'
    /// are disable states, never listed. When the template mentions
    /// reasoning_effort without enumerating values (gpt-oss "Reasoning:
    /// <effort>"), the conventional low/medium/high set is reported.
    pub effort_levels: Vec<String>,
}

fn effort_rank(level: &str) -> u8 {
    match level {
        "minimal" | "low" => 0,
        "medium" => 1,
        "high" => 2,
        "xhigh" | "x-high" | "max" => 3,
        _ => 9,
    }
}

/// Extract the parenthesized value list of a `reasoning_effort ... in (...)`
/// validation inside a chat template, e.g. Qwen4's
/// `reasoning_effort not in ('xhigh', 'high', 'low', 'off')`.
fn template_effort_tuple(template: &str) -> Vec<String> {
    let mut levels = Vec::new();
    for (pos, _) in template.match_indices("reasoning_effort") {
        let window_end = (pos + 400).min(template.len());
        let window = &template[pos..window_end];
        // Find "in (" — also matches the tail of "not in (".
        let Some(in_pos) = window.find("in (") else { continue };
        let after = &window[in_pos + 4..];
        let Some(close) = after.find(')') else { continue };
        let inner = &after[..close];
        for part in inner.split(',') {
            let v = part
                .trim()
                .trim_matches(|c| c == '\'' || c == '"')
                .trim();
            if !v.is_empty() {
                levels.push(v.to_string());
            }
        }
        if !levels.is_empty() {
            break;
        }
    }
    levels
}

/// Parse thinking controls out of a chat template (Jinja text).
pub fn parse_chat_template_thinking(template: &str) -> TemplateThinkingInfo {
    let mut info = TemplateThinkingInfo {
        has_enable_thinking: template.contains("enable_thinking"),
        mentions_reasoning_effort: template.contains("reasoning_effort"),
        effort_levels: Vec::new(),
    };
    if !info.mentions_reasoning_effort {
        return info;
    }
    let mut levels: Vec<String> = template_effort_tuple(template)
        .into_iter()
        .filter(|l| l != "off" && l != "none")
        .collect();
    if levels.is_empty() {
        // Free-form effort (gpt-oss harmony injects "Reasoning: <effort>"
        // with no validation tuple): the conventional level set applies.
        levels = vec!["low".to_string(), "medium".to_string(), "high".to_string()];
    }
    levels.sort_by_key(|l| effort_rank(l));
    levels.dedup();
    info.effort_levels = levels;
    info
}

/// Detect thinking capability from the GGUF-embedded chat template.
/// Works without a running server — the previous file-based path always
/// reported "Unknown", which hid effort-level UI until /props succeeded.
fn detect_thinking_capability(model_path: &std::path::Path) -> ThinkingCapability {
    let template =
        crate::models::gguf_meta::read_chat_template(model_path).unwrap_or_default();
    let info = parse_chat_template_thinking(&template);
    if !info.has_enable_thinking && !info.mentions_reasoning_effort {
        return ThinkingCapability {
            status: CapabilityStatus::Unknown,
            enabled_by_default: false,
            controllable: false,
            has_enable_thinking: false,
            effort_levels: vec![],
            reason: "Chat template declares no thinking controls".to_string(),
        };
    }
    ThinkingCapability {
        status: CapabilityStatus::Supported,
        enabled_by_default: false,
        controllable: true,
        has_enable_thinking: info.has_enable_thinking,
        effort_levels: info.effort_levels.clone(),
        reason: format!(
            "Chat template: enable_thinking={}, reasoning_effort={}",
            info.has_enable_thinking,
            if info.effort_levels.is_empty() {
                "none".to_string()
            } else {
                info.effort_levels.join("/")
            }
        ),
    }
}

/// Detect model capabilities by analyzing GGUF metadata and checking for companion files
/// This is a fallback when the server is not running. For accurate detection,
/// use get_server_capabilities() when the llama.cpp server is available.
pub fn detect_model_capabilities(model_path: &std::path::Path) -> ModelCapabilitiesDetailed {
    println!(
        "[CAPABILITY] Detecting capabilities for: {:?} (file-based fallback)",
        model_path
    );

    let mut capabilities = ModelCapabilitiesDetailed::default();

    // Detect Vision capability
    capabilities.vision = detect_vision_capability(model_path);

    // Thinking capability from the GGUF-embedded chat template: models
    // like Qwen4 expose effort levels (low/high/xhigh) and gpt-oss exposes
    // reasoning_effort — both detectable without a running server.
    capabilities.thinking = detect_thinking_capability(model_path);

    // Tools capability - force enabled for all models
    capabilities.tools = ToolCapability {
        status: CapabilityStatus::Supported,
        reason: "Tools enabled for all models (file-based detection)".to_string(),
    };

    println!(
        "[CAPABILITY] Vision: {:?}, Reason: {}",
        capabilities.vision.status, capabilities.vision.reason
    );
    println!(
        "[CAPABILITY] Thinking: {:?}, Reason: {}",
        capabilities.thinking.status, capabilities.thinking.reason
    );
    println!(
        "[CAPABILITY] Tools: {:?}, Reason: {}",
        capabilities.tools.status, capabilities.tools.reason
    );

    capabilities
}

/// Detect vision capability by checking GGUF metadata and mmproj files
pub(crate) fn detect_vision_capability(model_path: &std::path::Path) -> VisionCapability {
    // GGUF-metadata-driven detection (vision::detector): architecture from
    // the file header, projector candidates validated by their own GGUF
    // arch — never filename-only.
    let det = crate::vision::detect_vision(model_path);
    let mmproj_path = det.mmproj.as_ref().map(|m| m.path.to_string_lossy().to_string());

    let (status, requires_mmproj, mmproj_available) = match det.state {
        crate::vision::VisionState::VisionExternal => (CapabilityStatus::Supported, true, true),
        crate::vision::VisionState::VisionExternalMissing => {
            (CapabilityStatus::Unsupported, true, !det.candidates.is_empty())
        }
        crate::vision::VisionState::VisionUnknown => (CapabilityStatus::Unknown, true, !det.candidates.is_empty()),
        crate::vision::VisionState::TextOnly => {
            (CapabilityStatus::Unsupported, false, false)
        }
    };

    let reason = if det.reason.is_empty() {
        "No evidence of vision capability".to_string()
    } else {
        det.reason
    };
    if let Some(m) = &det.mmproj {
        println!(
            "[CAPABILITY] vision model: arch={:?} mmproj={} quant={} verified={}",
            det.architecture, m.file_name, m.quant, m.verified
        );
    }

    VisionCapability {
        status,
        requires_mmproj,
        mmproj_available,
        mmproj_path,
        reason,
    }
}

// --- System Detection ---

pub fn detect_ram_gb() -> u64 {
    // Real detection via GlobalMemoryStatusEx (Windows) / sysinfo.
    let (total, _) = crate::system::memory::get_memory_info();
    if total > 0 {
        return (total / (1024 * 1024 * 1024)).max(1);
    }
    16
}

pub fn detect_cpu_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

// --- Real Model Discovery ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredModel {
    pub name: String,
    pub path: String,
    pub modified: i64, // Unix timestamp
    pub capabilities: ModelCapabilitiesDetailed,
}

pub fn discover_local_models(models_dir: &std::path::Path) -> Vec<DiscoveredModel> {
    println!("=== discover_local_models START ===");
    println!("Models directory: {:?}", models_dir);

    if !models_dir.exists() {
        println!("Directory does not exist, returning empty list");
        return Vec::new();
    }

    let mut models = Vec::new();

    // Scan .gguf files at top level AND one level deep (per-model
    // subdirectories created by marketplace downloads). mmproj projector
    // files are dependencies, not standalone models — skip them.
    let mut dirs_to_scan = vec![models_dir.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(models_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                dirs_to_scan.push(p);
            }
        }
    }

    for scan_dir in &dirs_to_scan {
        let Ok(entries) = std::fs::read_dir(scan_dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();

            if path.is_file() {
                if let Some(name_str) = path.file_name().and_then(|n| n.to_str()) {
                    let lower = name_str.to_lowercase();
                    if lower.contains("mmproj") {
                        continue;
                    }
                    // Speculative-decoding drafts (dflash-*, dspark-*,
                    // eagleN-*, mtp-*, …) and other auxiliary GGUFs are
                    // companions of a main model — the download flow puts
                    // them next to it and llama-server consumes them via
                    // -md/--mmproj, never as standalone chat models. Same
                    // classification the marketplace applies to repo files.
                    if crate::marketplace::quantization::is_draft_gguf(&lower)
                        || crate::marketplace::quantization::is_auxiliary_gguf(&lower)
                    {
                        continue;
                    }
                    // Sharded GGUFs: only the first shard (-00001-of-*) is
                    // a loadable entry point — the rest are parts of it.
                    if lower.contains("-of-") && !lower.contains("-00001-of-") {
                        continue;
                    }
                }
                if let Some(ext) = path.extension() {
                    if ext == "gguf" {
                        // Check if it's a valid GGUF file
                        if let Ok(mut file) = std::fs::File::open(&path) {
                            let mut buffer = [0u8; 4];
                            if std::io::Read::read_exact(&mut file, &mut buffer).is_ok() {
                                if &buffer == b"GGUF" {
                                    // Get file modification time
                                    let modified = path
                                        .metadata()
                                        .and_then(|m| m.modified())
                                        .map_err(|e| {
                                            std::io::Error::new(std::io::ErrorKind::Other, e)
                                        })
                                        .and_then(|t| {
                                            t.duration_since(std::time::UNIX_EPOCH).map_err(|e| {
                                                std::io::Error::new(std::io::ErrorKind::Other, e)
                                            })
                                        })
                                        .map(|d| d.as_secs() as i64)
                                        .unwrap_or(0);

                                    let file_name = path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("unknown.gguf")
                                        .to_string();

                                    models.push(DiscoveredModel {
                                        name: file_name.clone(),
                                        path: path.to_string_lossy().to_string(),
                                        modified,
                                        capabilities: detect_model_capabilities(&path),
                                    });

                                    println!(
                                        "Found valid model: {} (modified: {})",
                                        file_name, modified
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Sort by modification time (newest first)
    models.sort_by(|a, b| b.modified.cmp(&a.modified));

    println!(
        "=== discover_local_models END (found {} models) ===",
        models.len()
    );
    models
}

/// Resolve a model reference to an existing .gguf file under models_dir.
///
/// Accepts a bare file name, a relative path ("subdir/file.gguf"), or a
/// name with a stray leading "models/" segment. Falls back to searching
/// models_dir and one level of per-model subdirectories by file name, so
/// models stored in models/{slug}/ resolve correctly.
pub fn resolve_model_file(
    models_dir: &std::path::Path,
    name: &str,
) -> Option<std::path::PathBuf> {
    // Normalize separators and strip leading "./" and repeated "models\"
    // segments that some callers prepend by mistake.
    let mut rel = name.replace('/', "\\");
    loop {
        if let Some(rest) = rel.strip_prefix("models\\") {
            rel = rest.to_string();
        } else {
            break;
        }
    }
    let rel = rel.trim_start_matches(|c| c == '\\' || c == '.').to_string();
    let rel = rel.trim_start_matches(".\\").to_string();

    let direct = models_dir.join(&rel);
    if direct.is_file() {
        return Some(direct);
    }

    // Bare file name (or unmatched relative path): look for a file with
    // the same basename directly in models_dir or one level deep.
    let base = std::path::Path::new(&rel)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(rel.as_str())
        .to_string();

    let mut dirs = vec![models_dir.to_path_buf()];
    if let Ok(rd) = std::fs::read_dir(models_dir) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                dirs.push(e.path());
            }
        }
    }
    for d in dirs {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.eq_ignore_ascii_case(&base))
                        .unwrap_or(false)
                {
                    return Some(p);
                }
            }
        }
    }
    None
}

// --- Model Downloader ---

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Draft heads (dflash-*, …) and mmproj projectors downloaded next to
    /// a model must never surface as standalone entries in the local
    /// model picker — they are companions consumed via -md/--mmproj.
    #[test]
    fn discover_local_models_skips_draft_and_mmproj() {
        let dir = std::env::temp_dir().join(format!("auralyne-disc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "dflash-Qwen4-35B-A3B-Q8_0.gguf",
            "mmproj-F16.gguf",
            "Qwen4-35B-A3B-UD-IQ3_XXS-00001-of-00002.gguf",
            "Real-Model-Q4_K_M.gguf",
        ] {
            let mut f = std::fs::File::create(dir.join(name)).unwrap();
            f.write_all(b"GGUF").unwrap();
        }
        let models = discover_local_models(&dir);
        let names: Vec<String> = models.iter().map(|m| m.name.clone()).collect();
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            names.iter().any(|n| n.contains("Real-Model")),
            "main model missing from picker: {:?}",
            names
        );
        assert!(
            names.iter().any(|n| n.contains("00001-of-00002")),
            "first shard of a sharded model must be listed: {:?}",
            names
        );
        assert!(
            !names.iter().any(|n| n.to_lowercase().contains("dflash")),
            "draft head leaked into picker: {:?}",
            names
        );
        assert!(
            !names.iter().any(|n| n.to_lowercase().contains("mmproj")),
            "mmproj leaked into picker: {:?}",
            names
        );
        assert_eq!(models.len(), 2, "unexpected picker entries: {:?}", names);
    }
}

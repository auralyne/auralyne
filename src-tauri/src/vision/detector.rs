// GGUF-metadata-driven vision compatibility detection.
//
// Never decides on file names alone: the model's `general.architecture`
// (via gguf_meta) is matched against the multimodal architectures that
// this llama.cpp build's mtmd layer actually supports, and mmproj
// candidates are validated by their own GGUF architecture.
//
// llama.cpp mtmd ALWAYS uses a separate projector file — there is no
// "embedded vision" GGUF variant — so VisionState::VisionEmbedded is
// kept for forward compatibility but is not produced today.

use std::path::Path;

use crate::models::gguf_meta;
use crate::vision::mmproj::{self, MmprojCandidate};

/// Compatibility state, per spec. Serialized to the frontend as snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VisionState {
    /// Multimodal model + usable external mmproj selected.
    VisionExternal,
    /// Multimodal architecture but no usable mmproj found.
    VisionExternalMissing,
    /// Insufficient evidence either way — do NOT treat as compatible.
    VisionUnknown,
    /// Confirmed text-only architecture.
    TextOnly,
}

#[derive(Debug, Clone)]
pub struct VisionDetection {
    pub state: VisionState,
    /// `general.architecture` read from the GGUF header, if any.
    pub architecture: Option<String>,
    /// Whether the model family requires an external projector.
    pub requires_mmproj: bool,
    /// Selected projector, when state == VisionExternal.
    pub mmproj: Option<MmprojCandidate>,
    /// All mmproj candidates found (for manual selection UI).
    pub candidates: Vec<MmprojCandidate>,
    /// 0.0 (guess) .. 1.0 (verified by metadata).
    pub confidence: f32,
    pub reason: String,
}

impl VisionDetection {
}

/// LLM architectures that pair with an mtmd projector in this llama.cpp.
/// Prefix match on the normalized GGUF `general.architecture`.
const VISION_LLM_ARCH_PREFIXES: &[&str] = &[
    "qwen2vl", "qwen3vl", "qwen3vlmoe", "qwen35", "qwen35moe", "qwen4",
    "gemma3", "gemma3n", "gemma4",
    "llama4",
    "mistral3", "mistral4", "pixtral",
    "minicpm", "minicpm3",
    "granite", "granitevision",
    "hunyuan_vl", "hunyuanvl",
    "cogvlm", "glm4", "glm4v",
    "deepseek2-ocr", "deepseek2ocr", "paddleocr",
    "kimi", "mimo", "step3", "step35",
    "exaone", "nemotron", "dots", "youtu", "internvl",
    "smolvlm", "llava", "mobilevlm", "glmedge",
];

/// Architectures that are text-only by design in llama.cpp.
const TEXT_ONLY_PREFIXES: &[&str] = &[
    "llama", "qwen2", "qwen3", "qwen3moe", "qwen3next",
    "gemma", "gemma2", "phi", "mistral", "mixtral", "minicpm",
    "deepseek", "olmo", "smollm", "starcoder", "falcon", "stablelm",
    "command-r", "aya", "chatglm", "baichuan", "internlm", "yi", "dbrx",
    "jais", "orion", "mpt", "gpt", "refact", "arctic", "plamo", "bloom",
    "grok", "granite", "lfm", "mamba", "rwkv", "xverse", "megrez", "ernie",
];

fn norm_arch(arch: &str) -> String {
    arch.to_lowercase().replace(['-', '_'], "")
}

fn arch_matches(arch: &str, prefixes: &[&str]) -> bool {
    let a = norm_arch(arch);
    // Directional only: the GGUF arch must equal or extend the family
    // prefix. The reverse (prefix extends arch) would mark "gemma" as
        // gemma3-vision and "qwen" as qwen2vl — both wrong.
    prefixes.iter().any(|p| {
        let p = norm_arch(p);
        a == p || a.starts_with(&p)
    })
}

/// Does this GGUF architecture denote a multimodal LLM (needs mmproj)?
pub fn is_vision_arch(arch: &str) -> bool {
    arch_matches(arch, VISION_LLM_ARCH_PREFIXES)
}

/// LLM architectures whose mtmd projector carries an AUDIO encoder.
/// Prefix match on the normalized GGUF `general.architecture`. Used only
/// as a fallback when the mmproj's `clip.has_audio_encoder` key is
/// absent (older converters did not write encoder keys at all).
const AUDIO_LLM_ARCH_PREFIXES: &[&str] = &[
    "qwen2audio", "qwen2omni", "qwen25omni", "qwen3omni", "qwen3asr",
    "ultravox", "voxtral", "gemma4", "mimo", "step3",
];

/// Per-modality media capability of a model+mmproj pair.
/// llama.cpp reports these authoritatively via /props `modalities`
/// when the server runs; this file-based detection mirrors it so the
/// attach gate works even while the server spawned without --mmproj.
#[derive(Debug, Clone)]
pub struct MediaCapabilities {
    /// Still-image understanding (vision encoder).
    pub image: crate::core::CapabilityStatus,
    /// Video understanding — mtmd decodes containers to frames through
    /// the vision encoder, so it tracks image support.
    pub video: crate::core::CapabilityStatus,
    /// Audio understanding (audio encoder).
    pub audio: crate::core::CapabilityStatus,
    pub reason: String,
}

/// Detect image/video/audio capability from GGUF metadata.
///
/// The mmproj file is authoritative: `clip.has_vision_encoder` /
/// `clip.has_audio_encoder` are written by the converter only when the
/// encoder exists. When BOTH keys are absent (pre-keys converters) or
/// the header is unreadable, fall back to LLM-architecture families.
/// No mmproj at all → every modality Unsupported (mtmd always needs
/// the external projector).
pub fn detect_media_capabilities(model_path: &Path) -> MediaCapabilities {
    use crate::core::CapabilityStatus as CS;
    let det = detect_vision(model_path);

    let mut caps = MediaCapabilities {
        image: CS::Unsupported,
        video: CS::Unsupported,
        audio: CS::Unsupported,
        reason: String::new(),
    };

    let Some(mm) = &det.mmproj else {
        caps.reason = if det.candidates.is_empty() {
            "no mmproj projector found".to_string()
        } else {
            "mmproj candidates exist but none selected".to_string()
        };
        return caps;
    };

    // Encoder flags from the projector's own GGUF metadata.
    let enc = crate::models::gguf_meta::read_clip_encoders(&mm.path);
    let (mut vision_enc, mut audio_enc) = enc.map(|e| (e.vision, e.audio)).unwrap_or((false, false));

    // Arch fallback applies only when the encoder keys give NO signal:
    // unreadable header, or a complete read containing neither key
    // (pre-keys converters never wrote them). A present flag — even a
    // lone audio encoder — is authoritative and blocks guessing.
    let arch_fallback = match enc {
        None => true,
        Some(e) => e.complete && !e.vision && !e.audio,
    };
    if arch_fallback {
        let arch = det.architecture.as_deref().unwrap_or("");
        if is_vision_arch(arch) {
            vision_enc = true;
        }
        if arch_matches(arch, AUDIO_LLM_ARCH_PREFIXES) {
            audio_enc = true;
        }
    }

    if vision_enc {
        caps.image = CS::Supported;
        caps.video = CS::Supported;
    }
    if audio_enc {
        caps.audio = CS::Supported;
    }

    // Unverified projector (arch unreadable): never claim hard support.
    if !mm.verified {
        for s in [&mut caps.image, &mut caps.video, &mut caps.audio] {
            if *s == CS::Supported {
                *s = CS::Unknown;
            }
        }
    }

    caps.reason = format!(
        "mmproj '{}' (arch {:?}, verified={}): vision_enc={}, audio_enc={}",
        mm.file_name, mm.arch, mm.verified, vision_enc, audio_enc
    );
    caps
}

/// Run full detection for a model file.
pub fn detect_vision(model_path: &Path) -> VisionDetection {
    let arch = gguf_meta::read_architecture(model_path);
    let candidates = mmproj::find_candidates(model_path);

    let base = || VisionDetection {
        state: VisionState::VisionUnknown,
        architecture: arch.clone(),
        requires_mmproj: false,
        mmproj: None,
        candidates: candidates.clone(),
        confidence: 0.0,
        reason: String::new(),
    };

    let Some(arch_str) = arch.clone() else {
        // Cannot read GGUF metadata — fall back to mmproj presence only.
        let mut d = base();
        if let Some(sel) = mmproj::select_mmproj(model_path, arch.as_deref()) {
            d.state = VisionState::VisionExternal;
            d.requires_mmproj = true;
            d.mmproj = Some(sel);
            d.confidence = 0.4;
            d.reason =
                "GGUF metadata unreadable; mmproj found nearby — vision probable but unverified"
                    .to_string();
        } else {
            d.state = VisionState::VisionUnknown;
            d.confidence = 0.2;
            d.reason = "GGUF metadata unreadable; no mmproj found".to_string();
        }
        return d;
    };

    // Some omni families share one architecture string between text and
    // multimodal releases (e.g. `lfm3` covers LFM3-Omni). `general.tags`
    // is the model's own declaration — trust it when the arch prefix
    // lists don't know the family.
    let declared_mm = {
        let tags = crate::models::gguf_meta::read_tags(model_path);
        const MM_TAGS: &[&str] = &[
            "omni", "vision", "audio", "multimodal", "vl", "speech",
            "image", "any-to-any", "audiovisual",
        ];
        tags.iter().any(|t| {
            let t = t.to_lowercase();
            // Token match: "lfm3-omni" declares omni via its parts, but
            // a substring hit like "lvl" must not count as "vl".
            t.split(|c: char| !c.is_ascii_alphanumeric())
                .any(|tok| MM_TAGS.contains(&tok))
        })
    };
    let multimodal = is_vision_arch(&arch_str) || declared_mm;

    if multimodal {
        let mut d = base();
        d.requires_mmproj = true;
        // For tag-declared families the arch prefix lists can't verify
        // family compatibility — pass None so the projector is verified
        // by its own arch + encoder keys instead of rejected outright.
        let arch_hint = if is_vision_arch(&arch_str) {
            Some(arch_str.as_str())
        } else {
            None
        };
        match mmproj::select_mmproj(model_path, arch_hint) {
            Some(sel) => {
                d.state = VisionState::VisionExternal;
                d.mmproj = Some(sel);
                d.confidence = if d.mmproj.as_ref().map(|m| m.verified).unwrap_or(false) {
                    0.95
                } else {
                    0.7
                };
                d.reason = format!(
                    "Multimodal architecture '{}' with {} mmproj",
                    arch_str,
                    if d.mmproj.as_ref().map(|m| m.verified).unwrap_or(false) {
                        "verified"
                    } else {
                        "unverified"
                    }
                );
            }
            None => {
                d.state = VisionState::VisionExternalMissing;
                d.confidence = 0.9;
                d.reason = format!(
                    "Multimodal architecture '{}' but no compatible mmproj found",
                    arch_str
                );
            }
        }
        return d;
    }

    // mmproj sitting next to a non-VL architecture: suspicious but let the
    // user decide — report unknown rather than claiming support.
    if !candidates.is_empty() && !arch_matches(&arch_str, TEXT_ONLY_PREFIXES) {
        let mut d = base();
        d.state = VisionState::VisionUnknown;
        d.confidence = 0.4;
        d.reason = format!(
            "Architecture '{}' is not a known multimodal family, but mmproj file(s) are present",
            arch_str
        );
        return d;
    }

    let mut d = base();
    d.state = VisionState::TextOnly;
    d.confidence = 0.9;
    d.reason = format!("Text-only architecture '{}'", arch_str);
    d
}



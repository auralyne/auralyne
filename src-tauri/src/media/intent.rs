//! Intent resolution: turn a generation request (kind hint + prompt +
//! reference image paths) into a concrete `MediaIntent` and validate it
//! against declared capabilities.
//!
//! The chat model decides *that* a generation is wanted (via the tool
//! descriptions); this module decides *which* intent it is — so
//! "analyse this image" never becomes an edit, and "transform this
//! photo" never silently degrades to text-to-image.

use super::errors::{MediaError, MediaErrorCode, MediaResult};
use super::types::{MediaCapabilities, MediaIntent, MediaKind};
use std::path::Path;

/// Caller-provided request shape (from the tool arguments).
#[derive(Debug, Clone, Default)]
pub struct GenRequest {
    pub prompt: String,
    /// Optional explicit kind; inferred from prompt/attachments when None.
    pub kind: Option<MediaKind>,
    /// Absolute paths of reference images attached by the user.
    pub reference_images: Vec<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// 0..=1 — lower = closer to the reference (more "edit").
    pub strength: Option<f32>,
    pub negative_prompt: Option<String>,
    pub seed: Option<i64>,
    pub steps: Option<u32>,
    /// CFG scale override — omit for the model/recipe default.
    pub cfg_scale: Option<f32>,
    /// Sampling method override (e.g. "euler") — omit for recipe default.
    pub sampler: Option<String>,
    /// Explicit catalog model id (e.g. "z-image-turbo") — overrides
    /// settings pins and auto-scoring when set.
    pub model_id: Option<String>,
    /// Video: requested length in seconds (converted to frames).
    pub duration_seconds: Option<u32>,
    /// Provider override: "local" or a configured API provider id.
    pub provider: Option<String>,
    /// True when reference images were auto-attached by the executor
    /// (the model did not pass them explicitly) — surfaced in the tool
    /// result so the model can mention it honestly.
    pub auto_refs: bool,
}

/// Resolve the intent from request + attachments.
///
/// Rules:
/// - kind=Video + 1 image → ImageToVideo
/// - kind=Video + 0 image → TextToVideo
/// - kind=Image + ≥2 refs → MultiReference
/// - kind=Image + 1 ref + low strength (≤0.6) or edit-ish prompt → ImageEdit
/// - kind=Image + 1 ref → ImageReference
/// - kind=Image + 0 refs → TextToImage
/// - kind=None: image refs present → Image; else default Image
///   (the tool itself is kind-specific, so inference rarely matters).
pub fn resolve_intent(req: &GenRequest) -> MediaIntent {
    let kind = req.kind.unwrap_or(MediaKind::Image);
    let refs = req.reference_images.len();
    match kind {
        MediaKind::Video => {
            if refs >= 1 {
                MediaIntent::ImageToVideo
            } else {
                MediaIntent::TextToVideo
            }
        }
        MediaKind::Image => {
            if refs >= 2 {
                MediaIntent::MultiReference
            } else if refs == 1 {
                let editish = req
                    .strength
                    .map(|s| s <= 0.6)
                    .unwrap_or_else(|| looks_like_edit(&req.prompt));
                if editish {
                    MediaIntent::ImageEdit
                } else {
                    MediaIntent::ImageReference
                }
            } else {
                MediaIntent::TextToImage
            }
        }
    }
}

/// Heuristic: does the prompt read like an edit instruction rather than
/// a style reference? Used only to nudge intent — capability checks
/// still gate the final choice.
fn looks_like_edit(prompt: &str) -> bool {
    let p = prompt.to_lowercase();
    const EDIT_HINTS: &[&str] = &[
        "transforme", "transform", "modifie", "edit", "change", "remplace",
        "replace", "efface", "remove", "supprime", "ajoute", "add ", "mets ",
        "put ", "make it", "turn this", "into a ", "en ", "corrige", "fix",
        "ameliore", "enhance", "retouche", "inpaint", "remplis",
    ];
    EDIT_HINTS.iter().any(|h| p.contains(h))
}

/// Validate that `caps` can serve `intent`, including reference count.
pub fn check_capability(
    caps: &MediaCapabilities,
    intent: MediaIntent,
    ref_count: usize,
) -> MediaResult<()> {
    if !caps.supports(intent) {
        return Err(MediaError::new(
            MediaErrorCode::UnsupportedCapability,
            format!("intent {:?} not in capabilities", intent),
        ));
    }
    if ref_count > 0 && (ref_count as u32) > caps.max_reference_images {
        return Err(MediaError::new(
            MediaErrorCode::UnsupportedCapability,
            format!(
                "{} reference images requested, model supports {}",
                ref_count, caps.max_reference_images
            ),
        ));
    }
    Ok(())
}

/// Verify a reference image exists on disk and has a plausible image
/// extension. Content sniffing is left to the engine decoder — a bad
/// file surfaces as a clean engine error, not a silent text fallback.
pub fn validate_reference_images(paths: &[String]) -> MediaResult<()> {
    const OK_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];
    for p in paths {
        let path = Path::new(p);
        if !path.is_file() {
            return Err(MediaError::new(
                MediaErrorCode::InvalidReferenceImage,
                format!("reference image not found: {}", p),
            ));
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !OK_EXT.contains(&ext.as_str()) {
            return Err(MediaError::new(
                MediaErrorCode::InvalidReferenceImage,
                format!("unsupported reference image format: .{} ({})", ext, p),
            ));
        }
        // Reject empty files early.
        if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) == 0 {
            return Err(MediaError::new(
                MediaErrorCode::InvalidReferenceImage,
                format!("reference image is empty: {}", p),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_only_image_request() {
        let req = GenRequest {
            prompt: "un chat".into(),
            kind: Some(MediaKind::Image),
            ..Default::default()
        };
        assert_eq!(resolve_intent(&req), MediaIntent::TextToImage);
    }

    #[test]
    fn image_plus_prompt_defaults_to_reference() {
        let req = GenRequest {
            prompt: "dans le style de".into(),
            kind: Some(MediaKind::Image),
            reference_images: vec!["C:\\img.png".into()],
            ..Default::default()
        };
        assert_eq!(resolve_intent(&req), MediaIntent::ImageReference);
    }

    #[test]
    fn edit_prompt_with_image_is_image_edit() {
        let req = GenRequest {
            prompt: "transforme cette photo en illustration".into(),
            kind: Some(MediaKind::Image),
            reference_images: vec!["C:\\img.png".into()],
            ..Default::default()
        };
        assert_eq!(resolve_intent(&req), MediaIntent::ImageEdit);
    }

    #[test]
    fn low_strength_forces_edit() {
        let req = GenRequest {
            prompt: "style cinématique".into(),
            kind: Some(MediaKind::Image),
            reference_images: vec!["C:\\img.png".into()],
            strength: Some(0.4),
            ..Default::default()
        };
        assert_eq!(resolve_intent(&req), MediaIntent::ImageEdit);
    }

    #[test]
    fn two_refs_is_multi_reference() {
        let req = GenRequest {
            prompt: "fusionne".into(),
            kind: Some(MediaKind::Image),
            reference_images: vec!["a.png".into(), "b.png".into()],
            ..Default::default()
        };
        assert_eq!(resolve_intent(&req), MediaIntent::MultiReference);
    }

    #[test]
    fn image_for_video_is_image_to_video() {
        let req = GenRequest {
            prompt: "anime cette image".into(),
            kind: Some(MediaKind::Video),
            reference_images: vec!["a.png".into()],
            ..Default::default()
        };
        assert_eq!(resolve_intent(&req), MediaIntent::ImageToVideo);
    }

    #[test]
    fn capability_gate_blocks_unsupported() {
        let caps = MediaCapabilities {
            text_to_video: true,
            image_to_video: false,
            ..Default::default()
        };
        assert!(check_capability(&caps, MediaIntent::ImageToVideo, 1).is_err());
        assert!(check_capability(&caps, MediaIntent::TextToVideo, 0).is_ok());
    }

    #[test]
    fn ref_count_enforced() {
        let caps = MediaCapabilities {
            image_reference: true,
            max_reference_images: 1,
            ..Default::default()
        };
        assert!(check_capability(&caps, MediaIntent::MultiReference, 2).is_err());
    }
}

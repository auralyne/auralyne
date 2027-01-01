//! Hardware-aware model scoring. Pure logic — fully unit-testable.
//!
//! The scorer never picks "the biggest/newest" model: it ranks by
//! reliability first (will it fit?), then quality, then speed, then
//! download size. Missing hardware info degrades gracefully to the
//! conservative profile instead of inventing compatibility.

use super::types::{CatalogModel, HardwareProfile, MediaIntent};

#[derive(Debug, Clone)]
pub struct ScoredModel {
    pub model: CatalogModel,
    /// 0..=100 — higher is better *for this machine and request*.
    pub score: u32,
    /// Human-readable reasons (English; UI may summarize).
    pub reasons: Vec<String>,
    /// Hard blockers — model is not selectable at all.
    pub blocked: Option<String>,
}

/// Score every catalog model of `kind` that declares `intent` support.
/// Returns sorted best-first; blocked models are included with
/// `blocked = Some(reason)` so the UI can explain why nothing ran.
/// `missing_bytes` reports how many payload bytes a model still needs
/// on disk — the disk floor only counts what is NOT already downloaded.
pub fn score_models(
    models: &[CatalogModel],
    hw: &HardwareProfile,
    intent: MediaIntent,
    missing_bytes: &dyn Fn(&CatalogModel) -> u64,
) -> Vec<ScoredModel> {
    let mut out: Vec<ScoredModel> = models
        .iter()
        .filter(|m| m.kind == intent.kind())
        .map(|m| score_one(m, hw, intent, missing_bytes))
        .collect();
    out.sort_by(|a, b| {
        // Unblocked first, then score desc, then smaller download.
        b.blocked
            .is_none()
            .cmp(&a.blocked.is_none())
            .then(b.score.cmp(&a.score))
            .then(a.model.total_bytes.cmp(&b.model.total_bytes))
    });
    out
}

/// Best selectable model for `intent`, or the first entry (with its
/// blocker reason) when nothing fits.
pub fn best_model<'a>(
    scored: &'a [ScoredModel],
    intent: MediaIntent,
) -> Option<&'a ScoredModel> {
    scored.iter().find(|s| {
        s.blocked.is_none() && s.model.capabilities.supports(intent)
    })
}

fn score_one(
    m: &CatalogModel,
    hw: &HardwareProfile,
    intent: MediaIntent,
    missing_bytes: &dyn Fn(&CatalogModel) -> u64,
) -> ScoredModel {
    let mut reasons = Vec::new();
    let mut score: u32 = 0;

    // ---- capability gate (hard) ----
    let blocked = if !m.capabilities.supports(intent) {
        Some(format!(
            "model does not support {:?}",
            intent
        ))
    } else {
        None
    };

    // ---- memory floors (hard) ----
    let blocked = blocked.or_else(|| {
        if m.min_ram_mb > 0 && hw.ram_total_mb > 0 && hw.ram_total_mb < m.min_ram_mb as u64 {
            Some(format!(
                "needs {} MB RAM, machine has {} MB",
                m.min_ram_mb, hw.ram_total_mb
            ))
        } else if m.min_vram_mb > 0
            && hw.vram_total_mb > 0
            && hw.vram_total_mb < m.min_vram_mb as u64
        {
            Some(format!(
                "needs {} MB VRAM, GPU has {} MB",
                m.min_vram_mb, hw.vram_total_mb
            ))
        } else {
            None
        }
    });

    // ---- disk floor (hard when known) ----
    // Only bytes still missing count — an installed model must not be
    // blocked by the size of files it already has on disk.
    let blocked = blocked.or_else(|| {
        let need_mb = missing_bytes(m) / (1024 * 1024) + engine_overhead_mb(m);
        if hw.disk_free_mb > 0 && hw.disk_free_mb < need_mb {
            Some(format!(
                "needs ~{} MB disk, {} MB free",
                need_mb, hw.disk_free_mb
            ))
        } else {
            None
        }
    });

    if blocked.is_some() {
        return ScoredModel {
            model: m.clone(),
            score: 0,
            reasons,
            blocked,
        };
    }

    // ---- fit scoring ----
    // VRAM residency: full fit scores best; partial (offload) acceptable;
    // way-over scores poorly but sd.cpp auto-fits, so never hard-block
    // on vram_total alone (min_vram_mb=0 models rely on this).
    let vram_fit = if hw.vram_total_mb == 0 {
        // No GPU info: assume CPU-only path.
        reasons.push("no GPU detected — CPU inference".into());
        15
    } else if (m.est_vram_mb as u64) <= hw.vram_total_mb {
        score += 30;
        reasons.push(format!(
            "fits in VRAM ({:.1} / {:.1} GB)",
            m.est_vram_mb as f64 / 1024.0,
            hw.vram_total_mb as f64 / 1024.0
        ));
        30
    } else if (m.est_vram_mb as u64) <= hw.vram_total_mb + hw.ram_free_mb / 2 {
        score += 18;
        reasons.push("partial GPU offload expected".into());
        18
    } else {
        score += 8;
        reasons.push("heavy offload to system RAM expected".into());
        8
    };
    let _ = vram_fit;

    // RAM floor for offload path.
    if (m.est_ram_mb as u64) > hw.ram_total_mb && hw.ram_total_mb > 0 {
        score = score.saturating_sub(20);
        reasons.push("exceeds total RAM estimate".into());
    } else if hw.ram_total_mb > 0 && (m.est_ram_mb as u64) * 2 <= hw.ram_total_mb {
        score += 10;
        reasons.push("comfortable RAM headroom".into());
    }

    // ---- quality / speed / size trade-off ----
    // Quality dominates once the model fits comfortably — a 16 GB GPU
    // should get SDXL, not SD1.5. Speed only dominates on the CPU-only
    // path where a heavy model would take minutes per image.
    let cpu_only = hw.vram_total_mb == 0;
    let speed_w: u32 = if cpu_only { 10 } else { 3 };
    score += (m.quality.0 as u32) * 16;
    score += (m.speed as u32) * speed_w;
    reasons.push(format!("quality tier {}", m.quality.0));

    // CPU-only video generation is brutally slow (minutes per clip) —
    // demote video models by quality tier AND download size so a CPU
    // box picks the smallest Wan instead of a 19 GB flagship transformer.
    if cpu_only && m.kind == super::types::MediaKind::Video {
        let gb = (m.total_bytes as f64 / 1e9) as u32;
        score = score.saturating_sub((m.quality.0 as u32) * 12 + gb * 2);
        reasons.push("CPU-only: large video models are impractical".into());
    }

    // Download size penalty: every extra GB costs points — users on
    // metered connections shouldn't get a 7 GB model when a 4 GB one
    // is nearly as good *for their hardware*.
    let gb = m.total_bytes as f64 / 1e9;
    if gb > 8.0 {
        score = score.saturating_sub(15);
        reasons.push(format!("large download ({:.1} GB)", gb));
    } else if gb > 5.0 {
        score = score.saturating_sub(6);
    }

    // Intent-specific nudge: video models that can't do image-to-video
    // are already filtered by capability; nothing extra needed.

    ScoredModel {
        model: m.clone(),
        score: score.min(100),
        reasons,
        blocked: None,
    }
}

fn engine_overhead_mb(_m: &CatalogModel) -> u64 {
    // sd-server binary + working files ≈ 700 MB budget.
    700
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::catalog::catalog_models;
    use crate::media::types::MediaKind;

    fn hw(vram_mb: u64, ram_mb: u64, disk_mb: u64) -> HardwareProfile {
        HardwareProfile {
            gpu_name: Some("Test GPU".into()),
            gpu_vendor: Some("NVIDIA".into()),
            vram_total_mb: vram_mb,
            vram_free_mb: vram_mb,
            ram_total_mb: ram_mb,
            ram_free_mb: ram_mb,
            cpu_cores: 8,
            disk_free_mb: disk_mb,
            preferred_backend: Some("cuda".into()),
            engine_supported: true,
        }
    }

    #[test]
    fn modest_machine_picks_sd15_for_images() {
        let h = hw(4 * 1024, 16 * 1024, 100 * 1024);
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToImage, &|_| 0);
        let best = best_model(&scored, MediaIntent::TextToImage).expect("a model");
        assert_eq!(best.model.id, "sd15");
    }

    #[test]
    fn powerful_machine_prefers_sdxl() {
        let h = hw(16 * 1024, 64 * 1024, 200 * 1024);
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToImage, &|_| 0);
        let best = best_model(&scored, MediaIntent::TextToImage).expect("a model");
        assert_eq!(best.model.id, "sdxl-base");
    }

    #[test]
    fn video_only_returns_video_models() {
        let h = hw(16 * 1024, 64 * 1024, 200 * 1024);
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToVideo, &|_| 0);
        assert!(scored.iter().all(|s| s.model.kind == MediaKind::Video));
        assert!(best_model(&scored, MediaIntent::TextToVideo).is_some());
    }

    #[test]
    fn tiny_ram_blocks_video_model() {
        let h = hw(8 * 1024, 8 * 1024, 200 * 1024);
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToVideo, &|_| 0);
        assert!(scored.iter().all(|s| s.blocked.is_some()));
    }

    #[test]
    fn no_gpu_still_selects_cpu_capable_model() {
        let mut h = hw(0, 16 * 1024, 100 * 1024);
        h.gpu_name = None;
        h.gpu_vendor = None;
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToImage, &|_| 0);
        assert!(best_model(&scored, MediaIntent::TextToImage).is_some());
    }

    #[test]
    fn cpu_only_video_prefers_smallest_model() {
        // No GPU at all: the 1.3B Wan must beat the 19 GB MiniMax-H3 —
        // CPU video is already slow, flagship weights make it unusable.
        let mut h = hw(0, 64 * 1024, 300 * 1024);
        h.gpu_name = None;
        h.gpu_vendor = None;
        h.preferred_backend = Some("cpu".into());
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToVideo, &|_| 0);
        let best = best_model(&scored, MediaIntent::TextToVideo).expect("a model");
        assert_eq!(best.model.id, "wan21-t2v-1.3b");
    }

    #[test]
    fn big_gpu_prefers_h3_video() {
        // 24 GB+ VRAM with plenty of RAM: the flagship should win T2V.
        let h = hw(24 * 1024, 64 * 1024, 300 * 1024);
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToVideo, &|_| 0);
        let best = best_model(&scored, MediaIntent::TextToVideo).expect("a model");
        assert_eq!(best.model.id, "minimax-h3-fl2va");
    }

    #[test]
    fn image_edit_requires_edit_capability() {
        let h = hw(16 * 1024, 64 * 1024, 200 * 1024);
        let scored = score_models(&catalog_models(), &h, MediaIntent::ImageEdit, &|_| 0);
        let best = best_model(&scored, MediaIntent::ImageEdit).expect("edit-capable");
        assert!(best.model.capabilities.image_edit);
    }

    #[test]
    fn missing_hardware_info_degrades_to_conservative_not_blocked() {
        // All-zero profile = detection failed entirely. Floors are guarded
        // by `> 0` checks so nothing hard-blocks on absent data.
        let h = hw(0, 0, 0);
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToImage, &|_| 0);
        let best = best_model(&scored, MediaIntent::TextToImage).expect("a model");
        assert!(!best.model.id.is_empty());
    }

    #[test]
    fn tiny_disk_blocks_everything_with_reason() {
        let h = hw(16 * 1024, 64 * 1024, 100); // 100 MB free
        let scored = score_models(&catalog_models(), &h, MediaIntent::TextToImage, &|_| 0);
        assert!(scored.iter().all(|s| s.blocked.is_some()));
        assert!(scored[0].blocked.as_deref().unwrap().contains("disk"));
    }

    #[test]
    fn video_never_picked_for_image_intent() {
        let h = hw(16 * 1024, 64 * 1024, 200 * 1024);
        for intent in [
            MediaIntent::TextToImage,
            MediaIntent::ImageEdit,
            MediaIntent::ImageReference,
            MediaIntent::MultiReference,
        ] {
            let scored = score_models(&catalog_models(), &h, intent, &|_| 0);
            if let Some(b) = best_model(&scored, intent) {
                assert_eq!(b.model.kind, MediaKind::Image);
            }
        }
    }
}

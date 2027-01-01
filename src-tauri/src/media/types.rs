//! Shared types for the multimodal generation subsystem (image/video).

use serde::{Deserialize, Serialize};

/// What the user asked the engine to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    Video,
}

/// The concrete generation intent derived from the request + attachments.
/// Drives engine/model capability checks — a vision-capable chat model is
/// NOT the same thing as an image *editor*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaIntent {
    /// Prompt only → text-to-image.
    TextToImage,
    /// One reference image + edit-style prompt → image-to-image / edit.
    ImageEdit,
    /// Reference image(s) used as conditioning/style, not as the canvas.
    ImageReference,
    /// Prompt only → text-to-video.
    TextToVideo,
    /// One image + prompt → image-to-video (animation).
    ImageToVideo,
    /// Several reference images → multi-reference conditioning.
    MultiReference,
}

impl MediaIntent {
    pub fn kind(&self) -> MediaKind {
        match self {
            MediaIntent::TextToImage
            | MediaIntent::ImageEdit
            | MediaIntent::ImageReference
            | MediaIntent::MultiReference => MediaKind::Image,
            MediaIntent::TextToVideo | MediaIntent::ImageToVideo => MediaKind::Video,
        }
    }
}

/// Capabilities a generation engine/model declares. Every field is explicit:
/// we never assume a model supports something it did not declare.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MediaCapabilities {
    pub text_to_image: bool,
    pub image_edit: bool,
    pub image_reference: bool,
    /// Max number of reference images accepted (0 = none).
    pub max_reference_images: u32,
    pub inpaint: bool,
    pub text_to_video: bool,
    pub image_to_video: bool,
    /// Video length bounds in frames (model-dependent); 0 = unknown.
    pub min_video_frames: u32,
    pub max_video_frames: u32,
}

impl MediaCapabilities {
    /// Does this capability set cover `intent`?
    pub fn supports(&self, intent: MediaIntent) -> bool {
        match intent {
            MediaIntent::TextToImage => self.text_to_image,
            // Reference-driven editors (Qwen-Image-Edit) take the source
            // image through `ref_images` rather than img2img `strength` —
            // they satisfy a single-image edit request too.
            MediaIntent::ImageEdit => {
                self.image_edit
                    || (self.image_reference && self.max_reference_images >= 1)
            }
            MediaIntent::ImageReference => self.image_reference,
            MediaIntent::MultiReference => {
                self.image_reference && self.max_reference_images >= 2
            }
            MediaIntent::TextToVideo => self.text_to_video,
            MediaIntent::ImageToVideo => self.image_to_video,
        }
    }
}

/// A downloadable file belonging to an engine or a model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaFile {
    /// Where the file lands, relative to the model/engine dir
    /// (e.g. "checkpoints/v1-5-pruned-emaonly.safetensors").
    pub rel_path: String,
    pub url: String,
    /// Expected size in bytes; 0 = unknown (verified by completeness only).
    pub size_bytes: u64,
    /// Expected SHA-256 (lowercase hex); None = unverified download.
    pub sha256: Option<String>,
}

/// An sd.cpp server variant for a given OS/arch/backend combination.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineAsset {
    /// Stable id, e.g. "win-x64-vulkan".
    pub id: String,
    pub os: String,    // "windows" | "linux" | "macos"
    pub arch: String,  // "x64" | "arm64"
    pub backend: String, // "vulkan" | "cuda" | "cpu" | "metal"
    /// GitHub release download URL of the zip asset.
    pub url: String,
    /// Path of the server binary inside the zip (after extraction,
    /// relative to the zip root or the single top-level folder).
    pub binary_in_zip: String,
    /// Extra files in the same zip that must also be extracted
    /// (e.g. cudart dlls) — same archive, extra member paths.
    #[serde(default)]
    pub extra_members: Vec<String>,
    pub size_bytes: u64,
}

/// A generation engine integration (installed lazily on first use).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSpec {
    pub id: String,
    pub name: String,
    pub kind: MediaKind,
    /// sd.cpp release tag the assets were pinned against.
    pub release_tag: String,
    pub release_base: String,
    pub assets: Vec<EngineAsset>,
    /// True when the engine exposes the native async job API we drive.
    pub job_api: bool,
}

/// Quality/speed tiers used by the scorer (1 = lowest, 3 = highest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct QualityTier(pub u8);

/// A catalog model entry: verified metadata only — never invented
/// compatibility. `min_vram_mb`/`min_ram_mb` are the floors below which
/// the model is not selectable at all.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    pub engine_id: String,
    pub kind: MediaKind,
    pub recipe: Option<String>,
    /// Server launch component spec for models that need component files
    /// instead of a single checkpoint (e.g. SDXL). Empty = use `files`
    /// with the first file as `--model`.
    #[serde(default)]
    pub launch_args: Vec<String>,
    pub files: Vec<MediaFile>,
    pub total_bytes: u64,
    pub capabilities: MediaCapabilities,
    /// Estimated VRAM footprint in MB (weights + activations at default res).
    pub est_vram_mb: u32,
    /// Estimated system RAM footprint in MB when mostly offloaded.
    pub est_ram_mb: u32,
    /// Hard floors for selection.
    pub min_vram_mb: u32,
    pub min_ram_mb: u32,
    pub quality: QualityTier,
    /// Relative generation speed estimate (higher = faster), 1..=5.
    pub speed: u8,
    pub license: String,
    pub description: String,
    /// Default generation parameters tuned for this model.
    #[serde(default)]
    pub defaults: ModelDefaults,
    /// Model-specific resolution ceiling: each side may not exceed
    /// `max_width`/`max_height` and `width*height` may not exceed
    /// `max_pixels` (0 = uncapped). Requests above the cap are scaled
    /// down proportionally — never hard-rejected — then snapped to
    /// `defaults.size_multiple`. These are the model's real limits,
    /// not an app-imposed restriction.
    #[serde(default)]
    pub max_width: u32,
    #[serde(default)]
    pub max_height: u32,
    #[serde(default)]
    pub max_pixels: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDefaults {
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg_scale: f32,
    /// Video only.
    pub video_frames: u32,
    pub fps: u32,
    /// Engine alignment requirement: width/height snap to this multiple
    /// (recipe `size_multiple`; 0 treated as 16).
    #[serde(default)]
    pub size_multiple: u32,
    /// Flow-matching shift sent as `sample_params.flow_shift`
    /// (Wan recipes need 5; 0 = omit, recipe default applies).
    #[serde(default)]
    pub flow_shift: f32,
    /// Engine video-frame alignment: valid counts are
    /// `frame_offset + frame_step * k` (Wan 4/1, MiniMax-H3 17/5).
    /// 0 = no snapping.
    #[serde(default)]
    pub frame_step: u32,
    #[serde(default)]
    pub frame_offset: u32,
}

impl Default for ModelDefaults {
    fn default() -> Self {
        Self {
            width: 512,
            height: 512,
            steps: 20,
            cfg_scale: 7.0,
            video_frames: 25,
            fps: 8,
            size_multiple: 16,
            flow_shift: 0.0,
            frame_step: 0,
            frame_offset: 0,
        }
    }
}

/// Lifecycle of a media job inside the manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    /// Created, waiting for approval/resources.
    Queued,
    /// Waiting for the user to approve the install proposal.
    AwaitingApproval,
    /// Downloading runtime/model files.
    Installing,
    /// Preparing engine (spawn, model load).
    Preparing,
    /// Generation running on the engine.
    Generating,
    /// Post-processing / saving result.
    Finalizing,
    Completed,
    Failed,
    Cancelled,
}

/// A unit of media work tracked end-to-end (install + generate).
#[derive(Debug, Clone, Serialize)]
pub struct MediaJob {
    pub id: String,
    pub kind: MediaKind,
    pub intent: MediaIntent,
    pub state: JobState,
    /// 0..=1 coarse progress for the UI.
    pub progress: f32,
    /// Human stage label key for the UI ("installing", "generating"…).
    pub stage: String,
    pub prompt: String,
    /// Requested output dimensions (after settings defaults) — the UI
    /// sizes the generation canvas from these.
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// Reference image paths handed to the engine (never silently dropped).
    pub reference_images: Vec<String>,
    pub provider: String,
    /// Selected catalog model id, when local.
    pub model_id: Option<String>,
    pub engine_job_id: Option<String>,
    pub result_path: Option<String>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub conversation_id: Option<i64>,
    pub created_at: String,
    pub bytes_total: u64,
    pub bytes_done: u64,
}

/// Hardware snapshot used by scoring + resource checks.
#[derive(Debug, Clone, Default, Serialize)]
pub struct HardwareProfile {
    pub gpu_name: Option<String>,
    pub gpu_vendor: Option<String>,
    pub vram_total_mb: u64,
    pub vram_free_mb: u64,
    pub ram_total_mb: u64,
    pub ram_free_mb: u64,
    pub cpu_cores: u32,
    pub disk_free_mb: u64,
    /// Preferred sd.cpp backend for this machine ("vulkan"|"cuda"|"cpu"|"metal").
    pub preferred_backend: Option<String>,
    /// True when sd.cpp publishes a compatible binary for this platform.
    pub engine_supported: bool,
}

/// A finished generation recorded in the results index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaRecord {
    pub id: String,
    pub kind: MediaKind,
    pub path: String,
    pub prompt: String,
    pub model_id: Option<String>,
    pub provider: String,
    pub width: u32,
    pub height: u32,
    pub created_at: String,
    pub conversation_id: Option<i64>,
}

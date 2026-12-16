// Multimodal (vision) support for Auralyne.
#![allow(unused_imports)]
//
// Centralizes everything related to image understanding with local
// GGUF models running on llama.cpp's mtmd stack:
//   - detector: GGUF metadata -> compatibility state (never filename-only)
//   - mmproj:   discovery, validation and selection of projector files
//   - error:    typed VISION_* errors surfaced to the frontend
//
// llama-server has NO runtime mmproj loading API: the projector must be
// passed with --mmproj at process spawn. VisionManager-level lazy
// loading is therefore implemented as "mmproj attached at spawn for
// models that ship one" — the cost (~1-2 GB) is only paid by models the
// user actually downloaded for vision.

pub mod audio;
pub mod detector;
pub mod error;
pub mod ffmpeg;
pub mod image;
pub mod mmproj;
pub mod screen;
pub mod stage;
pub mod video;

pub use audio::{is_audio_extension, prepare_audio, PreparedAudio};
pub use detector::{
    detect_media_capabilities, detect_vision, MediaCapabilities, VisionDetection, VisionState,
};
pub use error::{
    VisionError, VISION_COMPONENT_MISSING, VISION_IMAGE_FORMAT_UNSUPPORTED,
    VISION_IMAGE_INVALID, VISION_IMAGE_TOO_LARGE, VISION_NOT_SUPPORTED,
};
pub use image::{is_image_extension, prepare_image, PreparedImage};
pub use mmproj::{select_mmproj, MmprojCandidate};
pub use screen::{
    capture_monitor, list_monitors, screen_tool_definitions, target_height_for_context,
    target_size_for_context, CapturedScreen, MonitorInfo,
};
pub use stage::{cleanup_staging as cleanup_media_staging, media_dir, stage_media};
pub use video::{is_video_extension, prepare_video, PreparedVideo};

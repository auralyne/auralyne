//! Stable error taxonomy for media generation. Every failure maps to a
//! `MediaErrorCode` (stable, machine-readable) + a user-facing message +
//! technical detail for logs + a recovery hint the UI/agent can act on.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaErrorCode {
    /// No compatible engine binary for this platform.
    UnsupportedPlatform,
    /// Engine binary missing/corrupt — reinstall fixes it.
    RuntimeUnavailable,
    /// Selected model files missing or failed verification.
    ModelNotFound,
    /// Not enough free VRAM for the chosen configuration.
    InsufficientVram,
    /// Not enough free system RAM.
    InsufficientRam,
    /// Not enough free disk space for download/install.
    InsufficientDisk,
    /// Download failed mid-way (resumable on next attempt).
    DownloadFailed,
    /// Downloaded file failed integrity check (size/hash).
    CorruptFile,
    /// GPU/backend cannot run the selected model.
    IncompatibleGpu,
    /// Engine ran out of memory during generation.
    OutOfMemory,
    /// Engine process died or stopped responding.
    BackendCrashed,
    /// Generation exceeded its time budget.
    BackendTimeout,
    /// The engine reported a generation failure.
    GenerationFailed,
    /// User or system cancelled the job.
    Cancelled,
    /// Network unreachable / request failed.
    NetworkError,
    /// No usable provider (nothing installed, no API key configured).
    NoProvider,
    /// API key missing or rejected.
    ApiKeyMissing,
    /// Remote provider returned an error.
    ApiError,
    /// Requested capability not declared by the selected model/provider.
    UnsupportedCapability,
    /// Reference image unreadable or unsupported format.
    InvalidReferenceImage,
    /// Prompt refused by the content guardrails (minors, NCII/deepfake,
    /// sexual violence, serious-crime facilitation).
    ContentPolicy,
    /// Catch-all for unexpected failures.
    Internal,
}

impl MediaErrorCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaErrorCode::UnsupportedPlatform => "unsupported_platform",
            MediaErrorCode::RuntimeUnavailable => "runtime_unavailable",
            MediaErrorCode::ModelNotFound => "model_not_found",
            MediaErrorCode::InsufficientVram => "insufficient_vram",
            MediaErrorCode::InsufficientRam => "insufficient_ram",
            MediaErrorCode::InsufficientDisk => "insufficient_disk",
            MediaErrorCode::DownloadFailed => "download_failed",
            MediaErrorCode::CorruptFile => "corrupt_file",
            MediaErrorCode::IncompatibleGpu => "incompatible_gpu",
            MediaErrorCode::OutOfMemory => "out_of_memory",
            MediaErrorCode::BackendCrashed => "backend_crashed",
            MediaErrorCode::BackendTimeout => "backend_timeout",
            MediaErrorCode::GenerationFailed => "generation_failed",
            MediaErrorCode::Cancelled => "cancelled",
            MediaErrorCode::NetworkError => "network_error",
            MediaErrorCode::NoProvider => "no_provider",
            MediaErrorCode::ApiKeyMissing => "api_key_missing",
            MediaErrorCode::ApiError => "api_error",
            MediaErrorCode::UnsupportedCapability => "unsupported_capability",
            MediaErrorCode::InvalidReferenceImage => "invalid_reference_image",
            MediaErrorCode::ContentPolicy => "content_policy",
            MediaErrorCode::Internal => "internal",
        }
    }

    /// Coarse severity for telemetry/UX decisions.
    pub fn severity(&self) -> &'static str {
        match self {
            MediaErrorCode::Cancelled | MediaErrorCode::NoProvider => "info",
            MediaErrorCode::InsufficientVram
            | MediaErrorCode::InsufficientRam
            | MediaErrorCode::InsufficientDisk
            | MediaErrorCode::UnsupportedCapability
            | MediaErrorCode::UnsupportedPlatform
            | MediaErrorCode::ApiKeyMissing
            | MediaErrorCode::ContentPolicy => "warning",
            _ => "error",
        }
    }

    /// Short user-facing explanation (English; the UI may localize by code).
    pub fn user_message(&self) -> &'static str {
        match self {
            MediaErrorCode::UnsupportedPlatform => {
                "Media generation is not available on this platform yet."
            }
            MediaErrorCode::RuntimeUnavailable => {
                "The media engine is missing or damaged. Reinstall it from Settings."
            }
            MediaErrorCode::ModelNotFound => {
                "The selected generation model is missing. Reinstall it from Settings."
            }
            MediaErrorCode::InsufficientVram => {
                "Not enough video memory for this generation. Try a smaller model or close other GPU apps."
            }
            MediaErrorCode::InsufficientRam => {
                "Not enough free system memory — close other apps (browser, games) and retry, or choose a lighter model in Settings."
            }
            MediaErrorCode::InsufficientDisk => {
                "Not enough disk space to download the required files."
            }
            MediaErrorCode::DownloadFailed => {
                "The download was interrupted. It will resume automatically on the next attempt."
            }
            MediaErrorCode::CorruptFile => {
                "A downloaded file failed verification and will be fetched again."
            }
            MediaErrorCode::IncompatibleGpu => {
                "Your GPU cannot run the selected generation model."
            }
            MediaErrorCode::OutOfMemory => {
                "The generation engine ran out of memory. Try a smaller resolution or model."
            }
            MediaErrorCode::BackendCrashed => {
                "The generation engine stopped unexpectedly."
            }
            MediaErrorCode::BackendTimeout => {
                "The generation took too long and was stopped."
            }
            MediaErrorCode::GenerationFailed => "The generation failed.",
            MediaErrorCode::Cancelled => "Generation cancelled.",
            MediaErrorCode::NetworkError => "Network error while contacting the provider.",
            MediaErrorCode::NoProvider => {
                "No generation provider is available. Install a local engine or configure an API provider."
            }
            MediaErrorCode::ApiKeyMissing => {
                "The API provider key is missing or invalid."
            }
            MediaErrorCode::ApiError => "The generation provider returned an error.",
            MediaErrorCode::UnsupportedCapability => {
                "The selected model does not support this kind of generation."
            }
            MediaErrorCode::InvalidReferenceImage => {
                "A reference image could not be read or is in an unsupported format."
            }
            MediaErrorCode::ContentPolicy => {
                "This request can't be generated — it violates the content policy."
            }
            MediaErrorCode::Internal => "An unexpected error occurred.",
        }
    }

    /// Suggested next step, machine-readable-ish hint for the agent/UI.
    pub fn recovery(&self) -> &'static str {
        match self {
            MediaErrorCode::CorruptFile | MediaErrorCode::RuntimeUnavailable | MediaErrorCode::ModelNotFound => {
                "reinstall"
            }
            MediaErrorCode::InsufficientVram | MediaErrorCode::IncompatibleGpu => {
                "smaller_model_or_api"
            }
            MediaErrorCode::InsufficientRam | MediaErrorCode::OutOfMemory => {
                "reduce_resolution_or_api"
            }
            MediaErrorCode::InsufficientDisk => "free_disk_space",
            MediaErrorCode::DownloadFailed | MediaErrorCode::NetworkError => "retry",
            MediaErrorCode::BackendCrashed | MediaErrorCode::BackendTimeout => "retry_once",
            MediaErrorCode::ApiKeyMissing => "configure_api_key",
            MediaErrorCode::NoProvider => "install_engine_or_api",
            _ => "none",
        }
    }
}

/// Rich error carried through jobs, tool results and events.
#[derive(Debug, Clone, Serialize)]
pub struct MediaError {
    pub code: MediaErrorCode,
    /// Stable string form of `code` (serde would emit the enum; we keep
    /// the string for JS consumers that match on it).
    pub code_str: String,
    pub user_message: String,
    /// Technical detail for logs — never shown raw in chat.
    pub tech_detail: String,
    pub severity: String,
    pub recovery: String,
}

impl MediaError {
    pub fn new(code: MediaErrorCode, tech_detail: impl Into<String>) -> Self {
        let tech = tech_detail.into();
        Self {
            code,
            code_str: code.as_str().to_string(),
            user_message: code.user_message().to_string(),
            tech_detail: tech,
            severity: code.severity().to_string(),
            recovery: code.recovery().to_string(),
        }
    }

    pub fn cancelled() -> Self {
        Self::new(MediaErrorCode::Cancelled, "job cancelled")
    }
}

pub type MediaResult<T> = Result<T, MediaError>;

impl From<MediaErrorCode> for MediaError {
    fn from(code: MediaErrorCode) -> Self {
        Self::new(code, code.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[MediaErrorCode] = &[
        MediaErrorCode::UnsupportedPlatform,
        MediaErrorCode::RuntimeUnavailable,
        MediaErrorCode::ModelNotFound,
        MediaErrorCode::InsufficientVram,
        MediaErrorCode::InsufficientRam,
        MediaErrorCode::InsufficientDisk,
        MediaErrorCode::DownloadFailed,
        MediaErrorCode::CorruptFile,
        MediaErrorCode::IncompatibleGpu,
        MediaErrorCode::OutOfMemory,
        MediaErrorCode::BackendCrashed,
        MediaErrorCode::BackendTimeout,
        MediaErrorCode::GenerationFailed,
        MediaErrorCode::Cancelled,
        MediaErrorCode::NetworkError,
        MediaErrorCode::NoProvider,
        MediaErrorCode::ApiKeyMissing,
        MediaErrorCode::ApiError,
        MediaErrorCode::UnsupportedCapability,
        MediaErrorCode::InvalidReferenceImage,
        MediaErrorCode::ContentPolicy,
        MediaErrorCode::Internal,
    ];

    #[test]
    fn every_code_has_stable_strings() {
        for c in ALL {
            assert!(!c.as_str().is_empty());
            assert!(!c.user_message().is_empty());
            assert!(matches!(c.severity(), "info" | "warning" | "error"));
            assert!(!c.recovery().is_empty());
        }
    }

    #[test]
    fn codes_are_unique_and_snake_case() {
        let mut seen = std::collections::HashSet::new();
        for c in ALL {
            assert!(seen.insert(c.as_str()), "duplicate code {}", c.as_str());
            assert!(!c.as_str().contains(' '));
        }
    }

    #[test]
    fn media_error_carries_all_fields() {
        let e = MediaError::new(MediaErrorCode::OutOfMemory, "cuda oom at step 12");
        assert_eq!(e.code_str, "out_of_memory");
        assert_eq!(e.severity, "error");
        assert_eq!(e.recovery, "reduce_resolution_or_api");
        assert_eq!(e.tech_detail, "cuda oom at step 12");
        assert!(!e.user_message.is_empty());
    }

    #[test]
    fn cancelled_is_info_not_error() {
        let e = MediaError::cancelled();
        assert_eq!(e.code, MediaErrorCode::Cancelled);
        assert_eq!(e.severity, "info");
    }
}

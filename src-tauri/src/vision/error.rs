// Typed vision errors. Every variant carries a stable VISION_* code that
// the frontend maps to a user-facing message; `tech` keeps the raw detail
// for logs. Errors are rendered as "CODE: message" strings so they flow
// through the existing String-based Tauri command error channel.

pub const VISION_NOT_SUPPORTED: &str = "VISION_NOT_SUPPORTED";
pub const VISION_COMPONENT_MISSING: &str = "VISION_COMPONENT_MISSING";
pub const VISION_IMAGE_INVALID: &str = "VISION_IMAGE_INVALID";
pub const VISION_IMAGE_TOO_LARGE: &str = "VISION_IMAGE_TOO_LARGE";
pub const VISION_IMAGE_FORMAT_UNSUPPORTED: &str = "VISION_IMAGE_FORMAT_UNSUPPORTED";

#[derive(Debug, Clone)]
pub struct VisionError {
    pub code: &'static str,
    /// User-facing message (French-friendly, no raw paths).
    pub message: String,
    /// Technical detail for logs.
    pub tech: String,
    /// Optional remediation hint appended for the user.
    pub hint: Option<String>,
}

impl VisionError {
    pub fn new(code: &'static str, message: impl Into<String>, tech: impl Into<String>) -> Self {
        Self { code, message: message.into(), tech: tech.into(), hint: None }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Full user-facing text: message + optional hint.
    pub fn user_message(&self) -> String {
        match &self.hint {
            Some(h) => format!("{} {}", self.message, h),
            None => self.message.clone(),
        }
    }
}

impl std::fmt::Display for VisionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.user_message())
    }
}

impl std::error::Error for VisionError {}

impl From<VisionError> for String {
    fn from(e: VisionError) -> String {
        e.to_string()
    }
}

/// Model cannot do vision at all.
pub fn not_supported(model: &str, reason: &str) -> VisionError {
    VisionError::new(
        VISION_NOT_SUPPORTED,
        "Ce modèle ne prend pas en charge l'analyse d'images avec le moteur actuel.",
        format!("model={model} reason={reason}"),
    )
}

/// Vision model but no usable mmproj file found.
pub fn component_missing(model: &str, searched: &str) -> VisionError {
    VisionError::new(
        VISION_COMPONENT_MISSING,
        "Le composant vision de ce modèle est introuvable.",
        format!("model={model} searched={searched}"),
    )
    .with_hint("Téléchargez le mmproj correspondant depuis le Marketplace.".to_string())
}

/// Image file itself is unusable.
pub fn image_invalid(name: &str, detail: &str) -> VisionError {
    VisionError::new(
        VISION_IMAGE_INVALID,
        format!("L'image « {} » est invalide ou corrompue.", name),
        format!("file={name} detail={detail}"),
    )
}

/// Image exceeds configured limits.
pub fn image_too_large(name: &str, size_mb: f64, max_mb: u64) -> VisionError {
    VisionError::new(
        VISION_IMAGE_TOO_LARGE,
        format!("L'image « {} » est trop volumineuse ({:.1} Mo, max {} Mo).", name, size_mb, max_mb),
        format!("file={name} size_bytes~{} max_mb={}", (size_mb * 1_000_000.0) as u64, max_mb),
    )
}

/// Extension/format llama.cpp mtmd cannot decode.
pub fn image_format_unsupported(name: &str, ext: &str) -> VisionError {
    VisionError::new(
        VISION_IMAGE_FORMAT_UNSUPPORTED,
        format!("Le format « .{} » n'est pas supporté pour l'analyse d'images.", ext),
        format!("file={name} ext={ext}"),
    )
    .with_hint("Formats acceptés : PNG, JPEG, WebP, GIF, BMP.".to_string())
}

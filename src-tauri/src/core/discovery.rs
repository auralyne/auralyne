use super::*;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FileInfo {
    pub path: String,
    pub size: u64,
    pub name: String,
    pub extension: String,
    pub is_file: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SystemInfo {
    pub cpu: String,
    pub gpu: String,
    pub ram_gb: u64,
    pub os: String,
    pub compatible_models: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Attachment {
    pub id: String,
    pub conversation_id: i64,
    pub original_name: String,
    pub file_path: String,
    pub mime_type: Option<String>,
    pub extension: String,
    pub size_bytes: i64,
    pub sha256: String,
}

// Attachment processing status
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum AttachmentStatus {
    Pending,
    Validating,
    Ready,
    Processing,
    Processed,
    Partial,
    Error(String),
}

// Attachment processing result
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AttachmentContent {
    pub attachment_id: String,
    pub content_type: AttachmentContentType,
    pub extracted_text: Option<String>,
    pub metadata: serde_json::Value,
    pub status: AttachmentStatus,
    pub error_message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum AttachmentContentType {
    Text,
    Code,
    Pdf,
    Image,
    Unsupported,
}

// Temporary attachment reference (before sending)
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TempAttachment {
    pub id: String,
    pub original_path: String,
    pub original_name: String,
    pub size_bytes: u64,
    pub mime_type: Option<String>,
    pub extension: String,
    pub status: AttachmentStatus,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum ModelProfile {
    Fast,
    Intelligent,
    Code,
}

// Attachment commands - Tauri command handlers for attachment operations
use crate::core::AppState;
use std::path::PathBuf;
use tauri::api::dialog::FileDialogBuilder;
use tauri::State;

// Reuse constants from core
use crate::core::{PDF_EXTENSIONS, TEXT_EXTENSIONS};

#[derive(serde::Serialize)]
pub struct SelectedFile {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub extension: String,
    pub mime_type: Option<String>,
}

// File validation configuration
const MAX_FILE_SIZE: u64 = 50 * 1024 * 1024; // 50 MB
const MAX_FILES_PER_MESSAGE: usize = 10;
const MAX_TOTAL_SIZE: u64 = 1024 * 1024 * 1024; // 1 GiB (videos stream via file://)

/// Per-extension size ceiling: videos get the mtmd budget, everything
/// else keeps the classic 50 MB document cap.
fn max_size_for(extension: &str) -> u64 {
    if crate::vision::is_video_extension(extension) {
        crate::vision::video::MAX_VIDEO_BYTES
    } else if crate::vision::is_audio_extension(extension) {
        crate::vision::audio::MAX_AUDIO_BYTES
    } else {
        MAX_FILE_SIZE
    }
}

// Validate a single file
fn validate_file(path: &PathBuf) -> Result<SelectedFile, String> {
    // Check if file exists
    if !path.exists() {
        return Err("File does not exist".to_string());
    }

    // Check if it's a file (not a directory)
    if !path.is_file() {
        return Err("Path is not a file".to_string());
    }

    // Get metadata
    let metadata =
        std::fs::metadata(path).map_err(|e| format!("Cannot read file metadata: {}", e))?;

    // Get extension early: the size ceiling depends on the file kind.
    let ext_lower = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    // Check file size
    let size = metadata.len();
    let size_cap = max_size_for(&ext_lower);
    if size > size_cap {
        return Err(format!(
            "File exceeds maximum size of {} MB",
            size_cap / 1024 / 1024
        ));
    }

    if size == 0 {
        return Err("File is empty".to_string());
    }

    // Get file name
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();

    if name.is_empty() {
        return Err("File has no name".to_string());
    }

    // Get extension
    let extension = ext_lower;

    // Detect MIME type
    let mime_type = detect_mime_type(&extension);

    // Check if format is supported: text/code + universal documents +
    // mtmd-decodable media (images, ffmpeg videos, miniaudio audio).
    // Media support is gated again at send time by the loaded model's
    // per-modality capabilities.
    let ext = extension.as_str();
    let is_image = crate::vision::is_image_extension(ext);
    let is_video = crate::vision::is_video_extension(ext);
    let is_audio = crate::vision::is_audio_extension(ext);
    if !is_image
        && !is_video
        && !is_audio
        && !TEXT_EXTENSIONS.contains(&ext)
        && !PDF_EXTENSIONS.contains(&ext)
        && !crate::documents::is_document_extension(ext)
    {
        return Err(format!(
            "File type '.{}' is not supported. Supported: text, code, PDF, Office \
             (docx/pptx/xlsx), LibreOffice (odt/ods/odp), EPUB, EML, RTF, SQLite, \
             images, videos (mp4/mov/mkv/webm/...) and audio (mp3/wav/flac/ogg)",
            ext
        ));
    }

    Ok(SelectedFile {
        path: path.to_string_lossy().to_string(),
        name,
        size,
        extension,
        mime_type,
    })
}

// Simple MIME type detection based on extension
fn detect_mime_type(extension: &str) -> Option<String> {
    match extension {
        "txt" => Some("text/plain".to_string()),
        "md" => Some("text/markdown".to_string()),
        "json" => Some("application/json".to_string()),
        "xml" => Some("application/xml".to_string()),
        "html" => Some("text/html".to_string()),
        "css" => Some("text/css".to_string()),
        "js" => Some("text/javascript".to_string()),
        "ts" => Some("text/typescript".to_string()),
        "pdf" => Some("application/pdf".to_string()),
        "csv" => Some("text/csv".to_string()),
        "bat" | "cmd" => Some("application/x-msdos-program".to_string()),
        "sh" | "bash" | "zsh" | "fish" => Some("application/x-sh".to_string()),
        "ps1" | "psm1" => Some("application/x-powershell".to_string()),
        "py" => Some("text/x-python".to_string()),
        "java" => Some("text/x-java-source".to_string()),
        "cpp" | "c" | "h" | "hpp" => Some("text/x-c++src".to_string()),
        "rs" => Some("text/x-rust".to_string()),
        "go" => Some("text/x-go".to_string()),
        "rb" => Some("text/x-ruby".to_string()),
        "php" => Some("text/x-php".to_string()),
        "sql" => Some("application/sql".to_string()),
        "docx" | "docm" | "dotx" | "dotm" => {
            Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_string())
        }
        "pptx" | "ppsx" | "potx" | "pptm" => {
            Some("application/vnd.openxmlformats-officedocument.presentationml.presentation".to_string())
        }
        "xlsx" | "xlsm" | "xltx" | "xltm" => {
            Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string())
        }
        "xls" | "xlsb" => Some("application/vnd.ms-excel".to_string()),
        "odt" | "ods" | "odp" | "odg" | "odf" => Some("application/vnd.oasis.opendocument.text".to_string()),
        "epub" => Some("application/epub+zip".to_string()),
        "eml" => Some("message/rfc822".to_string()),
        "rtf" => Some("application/rtf".to_string()),
        "sqlite" | "sqlite3" | "db" | "db3" => Some("application/vnd.sqlite3".to_string()),
        "yaml" | "yml" => Some("application/x-yaml".to_string()),
        "toml" => Some("application/toml".to_string()),
        "ini" | "cfg" | "conf" => Some("text/plain".to_string()),
        "env" => Some("text/plain".to_string()),
        "gitignore" | "gitattributes" => Some("text/plain".to_string()),
        "png" => Some("image/png".to_string()),
        "jpg" | "jpeg" => Some("image/jpeg".to_string()),
        "webp" => Some("image/webp".to_string()),
        "gif" => Some("image/gif".to_string()),
        "bmp" => Some("image/bmp".to_string()),
        "mp4" | "m4v" => Some("video/mp4".to_string()),
        "mov" => Some("video/quicktime".to_string()),
        "mkv" => Some("video/x-matroska".to_string()),
        "webm" => Some("video/webm".to_string()),
        "avi" => Some("video/x-msvideo".to_string()),
        "wmv" => Some("video/x-ms-wmv".to_string()),
        "flv" => Some("video/x-flv".to_string()),
        "mpg" | "mpeg" => Some("video/mpeg".to_string()),
        "3gp" | "3g2" => Some("video/3gpp".to_string()),
        "mts" | "m2ts" => Some("video/mp2t".to_string()),
        "mp3" => Some("audio/mpeg".to_string()),
        "wav" => Some("audio/wav".to_string()),
        "flac" => Some("audio/flac".to_string()),
        "ogg" | "oga" => Some("audio/ogg".to_string()),
        _ => Some("text/plain".to_string()),
    }
}

#[tauri::command]
pub async fn open_file_dialog() -> Result<Vec<SelectedFile>, String> {
    // Use a channel to get the file paths asynchronously
    let (tx, rx) = std::sync::mpsc::channel();

    // Open file dialog with multi-selection
    FileDialogBuilder::new()
        .set_title("Select files to attach")
        .pick_files(move |paths| {
            let _ = tx.send(paths);
        });

    // Wait for the dialog result
    let file_paths = rx.recv().map_err(|e| e.to_string())?;

    match file_paths {
        Some(paths) => {
            let mut selected_files = Vec::new();
            let mut rejected: Vec<String> = Vec::new();
            let mut total_size: u64 = 0;

            for path in paths {
                let path_buf = PathBuf::from(&path);

                // Validate file
                match validate_file(&path_buf) {
                    Ok(file) => {
                        // Check file count limit
                        if selected_files.len() >= MAX_FILES_PER_MESSAGE {
                            rejected.push(format!(
                                "{}: maximum {} files per message reached",
                                file.name, MAX_FILES_PER_MESSAGE
                            ));
                            continue;
                        }

                        // Check total size limit
                        if total_size + file.size > MAX_TOTAL_SIZE {
                            rejected.push(format!(
                                "{}: total attachment size exceeds {} MB",
                                file.name,
                                MAX_TOTAL_SIZE / 1024 / 1024
                            ));
                            continue;
                        }
                        total_size += file.size;

                        selected_files.push(file);
                    }
                    Err(e) => {
                        let name = path_buf
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file");
                        rejected.push(format!("{}: {}", name, e));
                    }
                }
            }

            if selected_files.is_empty() {
                if !rejected.is_empty() {
                    return Err(format!(
                        "No valid files selected — {}",
                        rejected.join("; ")
                    ));
                }
                return Err(
                    "No valid files selected. Supported formats: text, code, PDF".to_string(),
                );
            }

            Ok(selected_files)
        }
        None => Ok(vec![]), // User cancelled dialog
    }
}

#[tauri::command]
pub async fn open_folder_dialog() -> Result<String, String> {
    // Use a channel to get the folder path asynchronously
    let (tx, rx) = std::sync::mpsc::channel();

    // Open folder dialog
    FileDialogBuilder::new()
        .set_title("Select project folder to attach")
        .pick_folder(move |folder_path| {
            let _ = tx.send(folder_path);
        });

    // Wait for the dialog result
    let folder_path = rx.recv().map_err(|e| e.to_string())?;

    match folder_path {
        Some(path) => Ok(path.to_string_lossy().to_string()),
        None => Err("No folder selected".to_string()), // User cancelled dialog
    }
}

#[tauri::command]
pub async fn add_attachment(
    conversation_id: i64,
    file_path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let path = std::path::Path::new(&file_path);
    let metadata = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("Path is not a file".to_string());
    }
    // Same ceiling as the file dialog: oversized files would hang or OOM the
    // extractor when the message is sent (it reads the whole file in memory).
    // Videos get the larger mtmd budget.
    let ext_lower = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let size_cap = max_size_for(&ext_lower);
    if metadata.len() > size_cap {
        return Err(format!(
            "File exceeds maximum size of {} MB",
            size_cap / 1024 / 1024
        ));
    }
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_string();
    let original_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    // Calculate SHA256 on the blocking pool: reading the whole file can
    // stall for a long time on cloud-synced (OneDrive) or network files,
    // and this runs inside an async command.
    let hash_path = file_path.clone();
    let sha256 = tokio::task::spawn_blocking(move || -> Result<String, String> {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        let mut file = std::fs::File::open(&hash_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut file, &mut hasher).map_err(|e| e.to_string())?;
        Ok(format!("{:x}", hasher.finalize()))
    })
    .await
    .map_err(|e| e.to_string())??;

    let mime_type = match extension.to_lowercase().as_str() {
        "pdf" => Some("application/pdf".to_string()),
        "png" => Some("image/png".to_string()),
        "jpg" | "jpeg" => Some("image/jpeg".to_string()),
        "gif" => Some("image/gif".to_string()),
        "webp" => Some("image/webp".to_string()),
        "txt" | "md" => Some("text/plain".to_string()),
        "json" => Some("application/json".to_string()),
        "html" | "htm" => Some("text/html".to_string()),
        "csv" => Some("text/csv".to_string()),
        "doc" | "docx" => Some("application/msword".to_string()),
        "xls" | "xlsx" => Some("application/vnd.ms-excel".to_string()),
        "zip" => Some("application/zip".to_string()),
        "mp4" | "m4v" => Some("video/mp4".to_string()),
        "mov" => Some("video/quicktime".to_string()),
        "mkv" => Some("video/x-matroska".to_string()),
        "webm" => Some("video/webm".to_string()),
        "avi" => Some("video/x-msvideo".to_string()),
        _ => None,
    };

    let id = format!(
        "att_{}_{}",
        chrono::Utc::now().timestamp_millis(),
        &sha256[..8]
    );

    // Persist so the file stays pinned to the conversation like projects do.
    state
        .db
        .as_ref()
        .add_attachment(&crate::core::Attachment {
            id: id.clone(),
            conversation_id,
            original_name,
            file_path: file_path.clone(),
            mime_type,
            extension,
            size_bytes: metadata.len() as i64,
            sha256,
        })
        .map_err(|e| e.to_string())?;

    Ok(id)
}

#[tauri::command]
pub async fn list_attachments(
    conversation_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<crate::core::Attachment>, String> {
    state
        .db
        .as_ref()
        .get_attachments_for_conversation(conversation_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_attachment(
    attachment_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .as_ref()
        .delete_attachment(&attachment_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_file_info(file_path: String) -> Result<crate::core::FileInfo, String> {
    let path = std::path::PathBuf::from(&file_path);
    let metadata = std::fs::metadata(&path).map_err(|e| e.to_string())?;

    Ok(crate::core::FileInfo {
        path: file_path,
        size: metadata.len(),
        name: path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string(),
        extension: path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_string(),
        is_file: metadata.is_file(),
    })
}

// Return a base64 data-URL for an image file so the UI can show an
// instant thumbnail in the attachment tray without a project-FS read.
#[tauri::command]
pub async fn get_image_data_url(file_path: String) -> Result<String, String> {
    let path = std::path::Path::new(&file_path);
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return Err("not an image file".to_string()),
    };
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > 30 * 1024 * 1024 {
        return Err("image unreadable or too large".to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    use base64::Engine;
    Ok(format!(
        "data:{};base64,{}",
        mime,
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

// Prepare attachments for sending - validate and extract metadata
#[tauri::command]
pub async fn prepare_attachments(
    file_paths: Vec<String>,
    _state: State<'_, AppState>,
) -> Result<Vec<crate::core::TempAttachment>, String> {
    let mut temp_attachments = Vec::new();

    for file_path in file_paths {
        let path = std::path::PathBuf::from(&file_path);

        // Validate file
        match validate_file(&path) {
            Ok(selected_file) => {
                // Generate temporary ID
                let id = format!("temp_{}", uuid::Uuid::new_v4());

                let temp_attachment = crate::core::TempAttachment {
                    id: id.clone(),
                    original_path: file_path.clone(),
                    original_name: selected_file.name.clone(),
                    size_bytes: selected_file.size,
                    mime_type: selected_file.mime_type,
                    extension: selected_file.extension,
                    status: crate::core::AttachmentStatus::Ready,
                };

                temp_attachments.push(temp_attachment);
            }
            Err(e) => {
                eprintln!("[Attachment] Failed to prepare {}: {}", file_path, e);
                // Return error for this specific file
                return Err(format!("Failed to prepare file {}: {}", file_path, e));
            }
        }
    }

    Ok(temp_attachments)
}

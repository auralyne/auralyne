// Professional logging system for Auralyne
// Clean, readable, and colored logs with human-readable timestamps

use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    Info,
    Error,
}

impl LogLevel {
    fn as_str(&self) -> &'static str {
        match self {
            LogLevel::Debug => "DEBUG",
            LogLevel::Info => "INFO",
            LogLevel::Error => "ERROR",
        }
    }

    fn color_code(&self) -> &'static str {
        match self {
            LogLevel::Debug => "\x1b[95m", // Purple
            LogLevel::Info => "\x1b[32m",  // Green
            LogLevel::Error => "\x1b[31m", // Red
        }
    }
}

const RESET: &str = "\x1b[0m";
const TIMESTAMP_COLOR: &str = "\x1b[90m";
const CATEGORY_COLOR: &str = "\x1b[36m"; // Cyan for categories

/// Persistent log file (`<data>/logs/app.log`), set once at startup via
/// `init_file_logging`. The release exe is GUI-subsystem: println! goes
/// nowhere, so without this every backend diagnostic is lost. Rotated at
/// 4 MiB (single .1 backup).
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
const LOG_MAX_BYTES: u64 = 4 * 1024 * 1024;

pub fn init_file_logging(data_dir: &std::path::Path) {
    let _ = LOG_PATH.set(data_dir.join("logs").join("app.log"));
}

fn file_log(line: &str) {
    let Some(path) = LOG_PATH.get() else { return };
    // Rotate once per call site check — cheap metadata stat, and logs are
    // not hot enough to need a buffered writer.
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > LOG_MAX_BYTES {
            let _ = std::fs::rename(path, path.with_extension("log.1"));
        }
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{}", line);
    }
}

fn get_timestamp() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = duration.as_secs();
    let hours = (total_secs % 86400) / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    let millis = duration.subsec_millis();
    format!("{:02}:{:02}:{:02}.{:03}", hours, minutes, seconds, millis)
}

/// Professional log function with timestamp and colors
/// Usage: log("Backend", LogLevel::Info, "Application started")
pub fn log(category: &str, level: LogLevel, message: &str) {
    let timestamp = get_timestamp();
    let level_color = level.color_code();

    let plain = format!("[{}] [{}] {}", timestamp, level.as_str(), message);
    println!(
        "{}{}{} [{}{}{}] [{}{}{}] {}",
        TIMESTAMP_COLOR,
        timestamp,
        RESET,
        CATEGORY_COLOR,
        category,
        RESET,
        level_color,
        level.as_str(),
        RESET,
        message
    );
    file_log(&format!("{} [{}] {}", plain, category, message));
}

// Convenience functions for common categories
pub fn log_info_backend(message: &str) {
    log("Backend", LogLevel::Info, message);
}

pub fn log_error_backend(message: &str) {
    log("Backend", LogLevel::Error, message);
    // Anonymous telemetry hook: reports only a bucketed error_category
    // code when the user consented — the message itself never leaves
    // the machine. Cheap no-op until the telemetry context is set.
    crate::telemetry::on_error_logged(message);
}

// Additional helpers for common categories
pub fn log_debug_trace(message: &str) {
    log("TRACE CONTEXT", LogLevel::Debug, message);
}

pub fn log_info_window(message: &str) {
    log("Window", LogLevel::Info, message);
}

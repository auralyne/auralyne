// Professional logging system for Auralyne
// Clean, readable, and colored logs with human-readable timestamps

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
}

// Convenience functions for common categories
pub fn log_info_backend(message: &str) {
    log("Backend", LogLevel::Info, message);
}

pub fn log_error_backend(message: &str) {
    log("Backend", LogLevel::Error, message);
}

// Additional helpers for common categories
pub fn log_debug_trace(message: &str) {
    log("TRACE CONTEXT", LogLevel::Debug, message);
}

pub fn log_info_tools(message: &str) {
    log("TOOLS", LogLevel::Info, message);
}

pub fn log_info_window(message: &str) {
    log("Window", LogLevel::Info, message);
}

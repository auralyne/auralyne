use serde::{Deserialize, Serialize};
use std::time::SystemTime;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum NotificationType {
    Info,
    Progress,
    Error,
    Success,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NotificationAction {
    Retry,
    Ignore,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub id: String,
    pub notification_type: NotificationType,
    pub title: String,
    pub message: String,
    pub progress: Option<f64>, // 0.0 to 1.0 for progress notifications
    pub action: NotificationAction,
    pub created_at: SystemTime,
    pub dismissible: bool,
    /// Display duration in milliseconds. None => frontend default per type.
    /// Chosen by the backend/emitter, never exposed to the end user.
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

impl Notification {
    pub fn new(notification_type: NotificationType, title: String, message: String) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            notification_type,
            title,
            message,
            progress: None,
            action: NotificationAction::None,
            created_at: SystemTime::now(),
            dismissible: false,
            duration_ms: None,
        }
    }

    pub fn with_duration(mut self, duration_ms: u64) -> Self {
        self.duration_ms = Some(duration_ms);
        self
    }



    pub fn with_dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }



}

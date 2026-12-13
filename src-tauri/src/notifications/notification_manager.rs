use super::notification::{Notification, NotificationAction};
use std::sync::Arc;
use tauri::{Manager, Runtime};
use tokio::sync::Mutex;

pub struct NotificationManager {
    current_notification: Arc<Mutex<Option<Notification>>>,
    notification_queue: Arc<Mutex<Vec<Notification>>>,
}

impl NotificationManager {
    pub fn new() -> Self {
        Self {
            current_notification: Arc::new(Mutex::new(None)),
            notification_queue: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Show a notification. If one is already displayed, queue it.
    pub async fn show<R: Runtime>(&self, manager: &impl Manager<R>, notification: Notification) {
        let mut current = self.current_notification.lock().await;

        if current.is_some() {
            // Queue the notification
            let mut queue = self.notification_queue.lock().await;
            queue.push(notification);
            drop(queue);
            drop(current);
            return;
        }

        // Display the notification
        *current = Some(notification.clone());
        drop(current);

        // Emit to frontend
        if let Some(window) = manager.get_window("main") {
            let _ = window.emit("notification_show", &notification);
        }
    }


    /// Dismiss the current notification and show the next queued one if any
    pub async fn dismiss<R: Runtime>(&self, manager: &impl Manager<R>) {
        let mut current = self.current_notification.lock().await;
        *current = None;
        drop(current);

        if let Some(window) = manager.get_window("main") {
            let _ = window.emit("notification_hide", ());
        }

        // Show next queued notification
        let mut queue = self.notification_queue.lock().await;
        if let Some(next) = queue.pop() {
            drop(queue);
            self.show(manager, next).await;
        }
    }

    /// Handle a notification action (retry, ignore, etc.)
    pub async fn handle_action<R: Runtime>(
        &self,
        manager: &impl Manager<R>,
        notification_id: &str,
        action: NotificationAction,
    ) {
        let current = self.current_notification.lock().await;
        if let Some(ref notif) = *current {
            if notif.id == notification_id {
                drop(current);
                match action {
                    NotificationAction::Retry => {
                        // Emit retry event for the specific notification type
                        if let Some(window) = manager.get_window("main") {
                            let _ = window.emit("notification_retry", notification_id);
                        }
                    }
                    NotificationAction::Ignore => {
                        self.dismiss(manager).await;
                    }
                    NotificationAction::None => {
                        // Do nothing
                    }
                }
            }
        }
    }

}

impl Default for NotificationManager {
    fn default() -> Self {
        Self::new()
    }
}

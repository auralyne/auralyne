use crate::notifications::NotificationAction;
use crate::core::AppState;
use tauri::State;

#[tauri::command]
pub async fn handle_notification_action(
    notification_id: String,
    action: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let manager = &state.notification_manager;

    let notification_action = match action.as_str() {
        "Retry" => NotificationAction::Retry,
        "Ignore" => NotificationAction::Ignore,
        _ => NotificationAction::None,
    };

    manager
        .handle_action(&app, &notification_id, notification_action)
        .await;
    Ok(())
}

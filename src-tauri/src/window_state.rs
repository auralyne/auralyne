use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Default)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

pub(crate) fn get_window_state_path() -> PathBuf {
    let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("auralyne");
    path.push("window_state.json");
    path
}

pub(crate) fn get_last_model_path() -> PathBuf {
    let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("auralyne");
    path.push("last_model.json");
    path
}


pub(crate) fn load_last_model() -> Option<String> {
    let path = get_last_model_path();
    if path.exists() {
        if let Ok(json) = fs::read_to_string(&path) {
            if let Ok(model_name) = serde_json::from_str::<String>(&json) {
                return Some(model_name);
            }
        }
    }
    None
}

pub(crate) fn save_window_state(window: &tauri::Window) {
    let is_maximized = window.is_maximized().unwrap_or(false);

    // Save current dimensions
    let pos = window.outer_position().ok();
    let size = window.outer_size().ok();
    let x = pos.map(|p| p.x).unwrap_or(0);
    let y = pos.map(|p| p.y).unwrap_or(0);
    let width = size.map(|s| s.width).unwrap_or(800);
    let height = size.map(|s| s.height).unwrap_or(600);

    let state = WindowState {
        x,
        y,
        width,
        height,
        maximized: is_maximized,
    };

    if let Ok(json) = serde_json::to_string(&state) {
        let path = get_window_state_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, json);
    }
}

pub(crate) fn load_window_state() -> Option<WindowState> {
    let path = get_window_state_path();
    if path.exists() {
        if let Ok(json) = fs::read_to_string(&path) {
            if let Ok(state) = serde_json::from_str::<WindowState>(&json) {
                return Some(state);
            }
        }
    }
    None
}

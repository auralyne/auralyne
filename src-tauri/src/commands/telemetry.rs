// Telemetry commands - anonymous opt-in usage stats consent.
use std::collections::BTreeMap;

use serde::Serialize;
use tauri::State;

use crate::core::AppState;
use crate::telemetry::{self, ConsentRecord, TelemetryContext, CATEGORIES};

/// Consent state exposed to the frontend. `decided=false` means the user
/// never chose — the app must show the consent dialog. `categories`
/// always contains every known category (missing stored keys read as
/// false), so the UI can render toggles directly.
#[derive(Debug, Clone, Serialize)]
pub struct TelemetryConsentView {
    pub decided: bool,
    pub version: u32,
    pub categories: BTreeMap<String, bool>,
}

fn view_from_record(record: Option<ConsentRecord>) -> TelemetryConsentView {
    let mut categories = BTreeMap::new();
    for cat in CATEGORIES {
        categories.insert(
            cat.to_string(),
            record.as_ref().map(|r| r.allows(cat)).unwrap_or(false),
        );
    }
    TelemetryConsentView {
        decided: record.is_some(),
        version: record.as_ref().map(|r| r.v).unwrap_or(0),
        categories,
    }
}

#[tauri::command]
pub async fn get_telemetry_consent(
    state: State<'_, AppState>,
) -> Result<TelemetryConsentView, String> {
    let record = telemetry::load_consent(&state.db);
    Ok(view_from_record(record))
}

/// Record the user's per-category choices. `categories` is a map of
/// category name -> allowed; unknown keys are dropped server-side so a
/// crafted request cannot enable anything outside the whitelist.
/// Saving an all-false map is an explicit refusal — it counts as a
/// decision and stops the consent dialog from reappearing.
#[tauri::command]
pub async fn set_telemetry_consent(
    categories: BTreeMap<String, bool>,
    state: State<'_, AppState>,
) -> Result<TelemetryConsentView, String> {
    telemetry::save_consent(&state.db, &categories)?;
    // If at least one category is now allowed, kick a send attempt —
    // the 24h gate and online check inside maybe_send still apply.
    let ctx = TelemetryContext::from_state(state.inner());
    telemetry::set_context(ctx.clone());
    let any_allowed = telemetry::load_consent(&state.db)
        .map(|c| !c.allowed_known().is_empty())
        .unwrap_or(false);
    if any_allowed {
        telemetry::spawn_send_after_consent(ctx);
    }
    let record = telemetry::load_consent(&state.db);
    Ok(view_from_record(record))
}

//! Tauri commands for BYOK provider management and engine selection.

use serde::Serialize;
use tauri::State;

use super::client::ApiClient;
use super::types::*;
use crate::core::AppState;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// ---------- Catalog / CRUD ----------

/// Built-in provider presets for the "add provider" UI.
#[tauri::command]
pub fn list_provider_presets() -> Vec<serde_json::Value> {
    crate::providers::catalog::PRESETS
        .iter()
        .map(|p| {
            serde_json::json!({
                "slug": p.slug,
                "name": p.display_name,
                "protocol": p.protocol,
                "base_url": p.base_url,
                "key_url": p.key_url,
                "description": p.description,
                "is_custom": p.slug == "custom",
            })
        })
        .collect()
}

#[tauri::command]
pub async fn list_api_providers(
    state: State<'_, AppState>,
) -> Result<Vec<ProviderInfo>, String> {
    state.db.list_api_provider_infos().map_err(err)
}

/// Add a provider connection. For presets, `preset_slug` fixes protocol +
/// base_url; `custom` requires base_url (+ optional protocol choice for
/// Anthropic/Gemini-compatible gateways).
#[tauri::command]
pub async fn add_api_provider(
    name: String,
    preset_slug: Option<String>,
    protocol: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
    state: State<'_, AppState>,
) -> Result<ProviderInfo, String> {
    let preset = preset_slug
        .as_deref()
        .and_then(crate::providers::catalog::preset_by_slug);

    let (id, proto, url, display_name) = if let Some(p) = preset {
        if p.slug == "custom" {
            let url = base_url
                .clone()
                .filter(|u| !u.trim().is_empty())
                .ok_or("base_url is required for a custom provider")?;
            let proto = protocol
                .as_deref()
                .and_then(ApiProtocol::parse)
                .unwrap_or(ApiProtocol::OpenAiCompat);
            (
                uuid::Uuid::new_v4().to_string(),
                proto,
                url.trim_end_matches('/').to_string(),
                if name.trim().is_empty() {
                    "Custom provider".to_string()
                } else {
                    name.trim().to_string()
                },
            )
        } else {
            (
                p.slug.to_string(),
                p.protocol,
                p.base_url.to_string(),
                if name.trim().is_empty() {
                    p.display_name.to_string()
                } else {
                    name.trim().to_string()
                },
            )
        }
    } else {
        // No preset: behave like custom.
        let url = base_url
            .clone()
            .filter(|u| !u.trim().is_empty())
            .ok_or("base_url is required")?;
        let proto = protocol
            .as_deref()
            .and_then(ApiProtocol::parse)
            .unwrap_or(ApiProtocol::OpenAiCompat);
        (
            uuid::Uuid::new_v4().to_string(),
            proto,
            url.trim_end_matches('/').to_string(),
            if name.trim().is_empty() {
                "Custom provider".to_string()
            } else {
                name.trim().to_string()
            },
        )
    };

    // Key required unless the auth style is None — presets never are, but
    // custom local gateways may be keyless; we still accept empty keys.
    let key = api_key.unwrap_or_default();

    let conn = ProviderConnection {
        id: id.clone(),
        name: display_name,
        protocol: proto,
        base_url: url,
        enabled: true,
        api_key: key,
        has_key: false,
        created_at: String::new(),
        updated_at: String::new(),
    };
    state.db.upsert_api_provider(&conn).map_err(err)?;

    state
        .db
        .list_api_provider_infos()
        .map_err(err)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "provider not found after insert".to_string())
}

#[tauri::command]
pub async fn update_api_provider(
    id: String,
    name: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    // Rename / base_url / key are independent partial updates.
    if let Some(n) = name {
        state.db.rename_api_provider(&id, n.trim()).map_err(err)?;
    }
    if let Some(u) = base_url {
        // base_url lives on the connection row; update via upsert of a
        // minimal provider (key empty = keep stored).
        let mut p = state
            .db
            .get_api_provider(&id)
            .map_err(err)?
            .ok_or("provider not found")?;
        p.base_url = u.trim_end_matches('/').to_string();
        p.api_key.clear(); // keep stored key
        state.db.upsert_api_provider(&p).map_err(err)?;
    }
    if let Some(k) = api_key {
        if !k.trim().is_empty() {
            state.db.set_api_provider_key(&id, k.trim()).map_err(err)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn set_api_provider_enabled(
    id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .set_api_provider_enabled(&id, enabled)
        .map_err(err)?;

    // Disabling the provider that currently drives the engine must not
    // leave sends pointing at a dead client.
    if !enabled {
        let sel = state.db.get_engine_selection().map_err(err)?;
        if sel.provider_id.as_deref() == Some(id.as_str()) {
            *state.engine_kind.lock().await = EngineKind::Local;
            let local_sel = EngineSelection {
                kind: EngineKind::Local,
                provider_id: None,
                model_id: None,
                local_model: sel.local_model,
            };
            let _ = state.db.set_engine_selection(&local_sel);
            *state.api.lock().await = None;
            println!("[ENGINE] active provider disabled - fell back to local engine");
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_api_provider(
    id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.db.delete_api_provider(&id).map_err(err)?;

    // If the deleted provider was the active engine, fall back to Local so
    // the next send does not error on a missing client.
    let sel = state.db.get_engine_selection().map_err(err)?;
    if sel.provider_id.as_deref() == Some(id.as_str()) {
        *state.engine_kind.lock().await = EngineKind::Local;
        let local_sel = EngineSelection {
            kind: EngineKind::Local,
            provider_id: None,
            model_id: None,
            local_model: sel.local_model,
        };
        let _ = state.db.set_engine_selection(&local_sel);
        *state.api.lock().await = None;
        println!("[ENGINE] active provider deleted - fell back to local engine");
    }
    Ok(())
}

// ---------- Connection test + model catalog ----------

/// Test connectivity AND refresh the cached model catalog on success.
#[tauri::command]
pub async fn test_api_provider(
    id: String,
    state: State<'_, AppState>,
) -> Result<ProviderTestResult, String> {
    let provider = state
        .db
        .get_api_provider(&id)
        .map_err(err)?
        .ok_or("provider not found")?;
    let client = build_api_client_for_provider(&state, &provider, None).await?;
    let result = client.test_connection().await;
    if result.ok {
        let _ = state.db.replace_api_provider_models(
            &provider.id,
            &provider.name,
            &result.models,
        );
    }
    Ok(result)
}

/// Refresh the cached model list without a full "test" ceremony.
#[tauri::command]
pub async fn refresh_provider_models(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<ApiModelInfo>, String> {
    let provider = state
        .db
        .get_api_provider(&id)
        .map_err(err)?
        .ok_or("provider not found")?;
    let client = build_api_client_for_provider(&state, &provider, None).await?;
    let models = client.fetch_models().await.map_err(err)?;
    state
        .db
        .replace_api_provider_models(&provider.id, &provider.name, &models)
        .map_err(err)?;
    Ok(models)
}

/// Cached models: all enabled providers, or one provider when filtered.
#[tauri::command]
pub async fn list_api_models(
    provider_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<ApiModelInfo>, String> {
    match provider_id {
        Some(pid) => state.db.list_api_provider_models(&pid).map_err(err),
        None => state.db.list_all_api_models().map_err(err),
    }
}

// ---------- Engine selection ----------

/// Currently selected engine + model, for frontend state restore.
#[derive(Debug, Serialize)]
pub struct EngineStatus {
    pub kind: EngineKind,
    pub provider_id: Option<String>,
    pub provider_name: Option<String>,
    pub model_id: Option<String>,
    pub model_label: Option<String>,
    pub local_model: Option<String>,
}

#[tauri::command]
pub async fn get_engine_status(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let kind = *state.engine_kind.lock().await;
    let sel = state.db.get_engine_selection().map_err(err)?;
    let (provider_name, model_label) = if kind == EngineKind::Api {
        let api = state.api.lock().await;
        match api.as_ref() {
            Some(a) => (
                Some(a.provider_name.clone()),
                Some(format!("{}/{}", a.provider_name, a.model_display_name)),
            ),
            None => (None, None),
        }
    } else {
        (None, None)
    };
    Ok(EngineStatus {
        kind,
        provider_id: sel.provider_id,
        provider_name,
        model_id: sel.model_id,
        model_label,
        local_model: sel.local_model,
    })
}

/// Engine-aware health: API mode reports configured/not-configured
/// instantly (no network poll); local mode probes llama-server.
#[tauri::command]
pub async fn check_engine_health(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let guard = state.engine_guard().await;
    let kind = guard.kind();
    let healthy = guard.health_check().await.unwrap_or(false);
    Ok(serde_json::json!({
        "kind": kind,
        "healthy": healthy,
        "model": guard.model_label(),
    }))
}

/// Select an API model: stops llama-server completely, activates the
/// provider client, persists the selection.
#[tauri::command]
pub async fn select_api_model(
    provider_id: String,
    model_id: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let provider = state
        .db
        .get_api_provider(&provider_id)
        .map_err(err)?
        .ok_or("provider not found")?;
    if !provider.enabled {
        return Err("provider is disabled".to_string());
    }

    // Load cached model metadata; fall back to a minimal entry so a model
    // id can still be selected before the first catalog refresh.
    let model_info = state
        .db
        .get_api_model(&provider_id, &model_id)
        .map_err(err)?
        .unwrap_or_else(|| ApiModelInfo {
            provider_id: provider_id.clone(),
            provider_name: provider.name.clone(),
            model_id: model_id.clone(),
            display_name: model_id.clone(),
            protocol: provider.protocol,
            capabilities: ApiModelCapabilities::default(),
            fetched_at: String::new(),
        });

    // 1. Stop llama.cpp completely — free GPU/RAM before activating API.
    {
        let llama = state.llama.lock().await;
        if let Err(e) = llama.stop_server().await {
            println!("[ENGINE] llama-server stop on API switch failed: {}", e);
        }
    }

    // 2. Build/reuse the ApiClient sharing the tool registry.
    let params = state.current_params.lock().await.clone();
    let vision_enabled = state
        .db
        .get_user_settings()
        .map(|s| s.vision_enabled)
        .unwrap_or(true);
    let tool_registry = {
        let llama = state.llama.lock().await;
        llama.tool_registry.clone()
    };

    let mut api_slot = state.api.lock().await;
    let reuse = matches!(api_slot.as_ref(), Some(e) if e.provider_id == provider_id);
    if reuse {
        // Same provider already active: refresh credentials/config and
        // switch the model in place (keeps stats/history continuity).
        if let Some(existing) = api_slot.as_mut() {
            existing.provider_name = provider.name.clone();
            existing.base_url = provider.base_url.clone();
            existing.api_key = provider.api_key.clone();
            existing.protocol = provider.protocol;
            existing.preset_slug = crate::providers::catalog::preset_by_slug(&provider.id)
                .map(|p| p.slug.to_string());
            existing.params = params;
            existing.vision_enabled = vision_enabled;
            existing.set_model(&model_info);
        }
    } else {
        *api_slot = Some(ApiClient::new(
            &provider,
            Some(&model_info),
            tool_registry,
            params,
            vision_enabled,
        ));
    }
    drop(api_slot);

    // 3. Engine kind + persistence.
    *state.engine_kind.lock().await = EngineKind::Api;
    let sel = EngineSelection {
        kind: EngineKind::Api,
        provider_id: Some(provider_id.clone()),
        model_id: Some(model_id.clone()),
        local_model: None,
    };
    state.db.set_engine_selection(&sel).map_err(err)?;

    // 4. Global state mirrors.
    {
        let mut cm = state.current_model.lock().await;
        *cm = format!("{}/{}", provider.name, model_info.display_name);
    }
    {
        let mut cp = state.current_provider.lock().await;
        *cp = provider.name.clone();
    }
    // Context budgeting in send_message reads current_config.context_length:
    // mirror the provider-reported window when known.
    if let Some(ctx) = model_info.capabilities.context_length {
        let mut config = state.current_config.lock().await;
        config.context_length = ctx;
    }

    println!(
        "[ENGINE] API engine active: {}/{} ({})",
        provider.name, model_id, provider.protocol.as_str()
    );

    Ok(serde_json::json!({
        "status": "switched",
        "kind": "api",
        "provider": provider.name,
        "model": model_id,
    }))
}

/// Switch back to a local GGUF model (thin wrapper used by the picker so
/// the frontend has ONE selection entry point for both categories).
/// `switch_model_impl` already flips engine_kind + persists the selection.
#[tauri::command]
pub async fn select_local_model(
    model_name: String,
    auto_fit: Option<bool>,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    crate::commands::model::switch_model_impl(model_name, auto_fit, state.inner()).await
}

/// Build an ApiClient for catalog operations (test/fetch) WITHOUT
/// touching engine state — used by test_api_provider/refresh.
async fn build_api_client_for_provider(
    state: &AppState,
    provider: &ProviderConnection,
    model: Option<&ApiModelInfo>,
) -> Result<ApiClient, String> {
    let params = state.current_params.lock().await.clone();
    let vision_enabled = state
        .db
        .get_user_settings()
        .map(|s| s.vision_enabled)
        .unwrap_or(true);
    let tool_registry = {
        let llama = state.llama.lock().await;
        llama.tool_registry.clone()
    };
    Ok(ApiClient::new(
        provider,
        model,
        tool_registry,
        params,
        vision_enabled,
    ))
}

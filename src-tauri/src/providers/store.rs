//! Persistence for BYOK providers: `api_providers` (connections, sealed
//! keys) and `api_provider_models` (cached catalogs), plus the persisted
//! engine selection on `user_settings.engine_selection`.

use rusqlite::params;

use super::types::*;
use crate::core::database::Database;
use anyhow::Result;
use chrono::Utc;

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn row_to_connection(
    id: String,
    name: String,
    protocol: String,
    base_url: String,
    api_key_sealed: String,
    enabled: i32,
    created_at: String,
    updated_at: String,
) -> ProviderConnection {
    // Unseal lazily at load time; a sealed value that fails to open (e.g.
    // master key rotated) yields an empty key — the provider then reports
    // "key required" instead of crashing the whole store.
    let api_key = if crate::secrets::is_sealed(&api_key_sealed) {
        crate::secrets::open(&api_key_sealed)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default()
    } else {
        api_key_sealed.clone()
    };
    let has_key = !api_key.is_empty();
    ProviderConnection {
        id,
        name,
        protocol: ApiProtocol::parse(&protocol).unwrap_or(ApiProtocol::OpenAiCompat),
        base_url,
        enabled: enabled != 0,
        api_key,
        has_key,
        created_at,
        updated_at,
    }
}

fn capabilities_from_json(s: &str) -> ApiModelCapabilities {
    serde_json::from_str(s).unwrap_or_default()
}

/// Normalise a user-pasted API key: drop surrounding quotes, an accidental
/// `Bearer ` prefix and any whitespace. The `sk-…` provider prefix itself
/// is part of the credential and is kept — providers reject keys without it.
fn sanitize_api_key(raw: &str) -> String {
    let mut k = raw.trim();
    for p in ["Bearer ", "bearer ", "BEARER "] {
        if let Some(rest) = k.strip_prefix(p) {
            k = rest.trim_start();
            break;
        }
    }
    k = k.trim_matches(|c| matches!(c, '"' | '\'' | '“' | '”' | '«' | '»'));
    k.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Masked fingerprint safe to show in the UI: keeps the provider prefix
/// (e.g. `sk-or-v1-`) plus the last 4 chars, never the secret middle.
fn key_hint(key: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    if key.chars().count() <= 8 {
        return Some("••••".to_string());
    }
    // A '-' within the first 12 chars marks a provider prefix boundary
    // (`sk-or-v1-`, `sk-ant-`, `sk-proj-`); keep it, mask the rest.
    let prefix_end = key
        .char_indices()
        .take_while(|(i, _)| *i < 12)
        .filter(|(_, c)| *c == '-')
        .map(|(i, c)| i + c.len_utf8())
        .last()
        .unwrap_or(0);
    let suffix: String = key.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    if prefix_end > 0 {
        Some(format!("{}…{}", &key[..prefix_end], suffix))
    } else {
        let head: String = key.chars().take(4).collect();
        Some(format!("{}…{}", head, suffix))
    }
}

impl Database {
    // ---------- Provider connections ----------

    /// Insert or update a provider connection. The API key is sealed before
    /// touching the DB; an empty `api_key` on update keeps the stored key.
    pub fn upsert_api_provider(&self, p: &ProviderConnection) -> Result<()> {
        let sealed = if p.api_key.is_empty() {
            String::new()
        } else {
            let bytes = sanitize_api_key(&p.api_key);
            if bytes.is_empty() {
                String::new()
            } else {
                crate::secrets::seal(bytes.as_bytes())?
            }
        };
        let ts = now();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO api_providers (id, name, protocol, base_url, api_key_sealed, enabled, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               protocol = excluded.protocol,
               base_url = excluded.base_url,
               api_key_sealed = CASE WHEN excluded.api_key_sealed != '' THEN excluded.api_key_sealed ELSE api_providers.api_key_sealed END,
               enabled = excluded.enabled,
               updated_at = excluded.updated_at",
            params![
                &p.id,
                &p.name,
                p.protocol.as_str(),
                &p.base_url,
                sealed,
                if p.enabled { 1 } else { 0 },
                ts,
                ts,
            ],
        )?;
        Ok(())
    }

    pub fn get_api_provider(&self, id: &str) -> Result<Option<ProviderConnection>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, protocol, base_url, api_key_sealed, enabled, created_at, updated_at
             FROM api_providers WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |row| {
            Ok(row_to_connection(
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
            ))
        })?;
        Ok(rows.next().transpose()?)
    }

    /// All connections, key material unsealed in memory.
    pub fn list_api_providers(&self) -> Result<Vec<ProviderConnection>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, protocol, base_url, api_key_sealed, enabled, created_at, updated_at
             FROM api_providers ORDER BY created_at",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(row_to_connection(
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Frontend-safe listing: no key material, plus cached model counts.
    pub fn list_api_provider_infos(&self) -> Result<Vec<ProviderInfo>> {
        let providers = self.list_api_providers()?;
        let conn = self.conn.lock().unwrap();
        let mut counts = std::collections::HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT provider_id, COUNT(*) FROM api_provider_models GROUP BY provider_id",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?;
            for r in rows.flatten() {
                counts.insert(r.0, r.1 as usize);
            }
        }
        Ok(providers
            .into_iter()
            .map(|p| ProviderInfo {
                id: p.id.clone(),
                name: p.name.clone(),
                protocol: p.protocol,
                base_url: p.base_url.clone(),
                enabled: p.enabled,
                has_key: p.has_key,
                created_at: p.created_at.clone(),
                updated_at: p.updated_at.clone(),
                model_count: *counts.get(&p.id).unwrap_or(&0),
                last_error: None,
                key_hint: key_hint(&p.api_key),
            })
            .collect())
    }

    /// Update only the enabled flag / display name without touching the key.
    pub fn set_api_provider_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE api_providers SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
            params![if enabled { 1 } else { 0 }, now(), id],
        )?;
        Ok(())
    }

    pub fn rename_api_provider(&self, id: &str, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE api_providers SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![name, now(), id],
        )?;
        Ok(())
    }

    pub fn delete_api_provider(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM api_provider_models WHERE provider_id = ?1", params![id])?;
        conn.execute("DELETE FROM api_providers WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Replace the stored key for a provider (sealed). Used by "replace key".
    pub fn set_api_provider_key(&self, id: &str, api_key: &str) -> Result<()> {
        let key = sanitize_api_key(api_key);
        let sealed = crate::secrets::seal(key.as_bytes())?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE api_providers SET api_key_sealed = ?1, updated_at = ?2 WHERE id = ?3",
            params![sealed, now(), id],
        )?;
        Ok(())
    }

    // ---------- Cached provider models ----------

    /// Replace the cached catalog for one provider (full refresh).
    pub fn replace_api_provider_models(
        &self,
        provider_id: &str,
        provider_name: &str,
        models: &[ApiModelInfo],
    ) -> Result<()> {
        let ts = now();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM api_provider_models WHERE provider_id = ?1",
            params![provider_id],
        )?;
        for m in models {
            let caps = serde_json::to_string(&m.capabilities).unwrap_or_else(|_| "{}".into());
            conn.execute(
                "INSERT OR REPLACE INTO api_provider_models
                 (provider_id, model_id, display_name, capabilities, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![provider_id, &m.model_id, &m.display_name, caps, ts],
            )?;
        }
        let _ = provider_name;
        Ok(())
    }

    pub fn list_api_provider_models(&self, provider_id: &str) -> Result<Vec<ApiModelInfo>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT m.provider_id, p.name, m.model_id, m.display_name, p.protocol, m.capabilities, m.fetched_at
             FROM api_provider_models m
             JOIN api_providers p ON p.id = m.provider_id
             WHERE m.provider_id = ?1
             ORDER BY m.display_name",
        )?;
        let rows = stmt
            .query_map(params![provider_id], |row| {
                let protocol_str: String = row.get(4)?;
                let caps_str: String = row.get(5)?;
                Ok(ApiModelInfo {
                    provider_id: row.get(0)?,
                    provider_name: row.get(1)?,
                    model_id: row.get(2)?,
                    display_name: row.get(3)?,
                    protocol: ApiProtocol::parse(&protocol_str)
                        .unwrap_or(ApiProtocol::OpenAiCompat),
                    capabilities: capabilities_from_json(&caps_str),
                    fetched_at: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// All cached models across all providers (for the picker).
    pub fn list_all_api_models(&self) -> Result<Vec<ApiModelInfo>> {
        let providers = self.list_api_providers()?;
        let mut all = Vec::new();
        for p in providers.iter().filter(|p| p.enabled) {
            if let Ok(models) = self.list_api_provider_models(&p.id) {
                all.extend(models);
            }
        }
        Ok(all)
    }

    /// Look up one cached model; used to rebuild an ApiClient at boot.
    pub fn get_api_model(&self, provider_id: &str, model_id: &str) -> Result<Option<ApiModelInfo>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT m.provider_id, p.name, m.model_id, m.display_name, p.protocol, m.capabilities, m.fetched_at
             FROM api_provider_models m
             JOIN api_providers p ON p.id = m.provider_id
             WHERE m.provider_id = ?1 AND m.model_id = ?2",
        )?;
        let mut rows = stmt.query_map(params![provider_id, model_id], |row| {
            let protocol_str: String = row.get(4)?;
            let caps_str: String = row.get(5)?;
            Ok(ApiModelInfo {
                provider_id: row.get(0)?,
                provider_name: row.get(1)?,
                model_id: row.get(2)?,
                display_name: row.get(3)?,
                protocol: ApiProtocol::parse(&protocol_str)
                    .unwrap_or(ApiProtocol::OpenAiCompat),
                capabilities: capabilities_from_json(&caps_str),
                fetched_at: row.get(6)?,
            })
        })?;
        Ok(rows.next().transpose()?)
    }

    // ---------- Engine selection ----------

    pub fn get_engine_selection(&self) -> Result<EngineSelection> {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row(
                "SELECT engine_selection FROM user_settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap_or(None);
        match raw {
            Some(s) if !s.trim().is_empty() => {
                Ok(serde_json::from_str(&s).unwrap_or_default())
            }
            _ => Ok(EngineSelection::default()),
        }
    }

    pub fn set_engine_selection(&self, sel: &EngineSelection) -> Result<()> {
        let json = serde_json::to_string(sel)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE user_settings SET engine_selection = ?1, updated_at = datetime('now') WHERE id = 1",
            params![json],
        )?;
        Ok(())
    }
}

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDownloadInfo {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub download_url: String,
    pub expected_size: Option<u64>,
}

pub struct ModelDownloadManager {}

impl ModelDownloadManager {

    /// No compiled-in model list: the official catalog is downloaded
    /// from the `models` GitHub release at startup. This stays empty so
    /// release builds ship zero catalog data.
    pub fn get_model_catalog() -> Vec<ModelDownloadInfo> {
        vec![]
    }

    pub fn get_model_info(model_id: &str) -> Option<ModelDownloadInfo> {
        Self::get_model_catalog()
            .into_iter()
            .find(|m| m.id == model_id)
    }
}

// MCP Integration

// MCP Integration
// Placeholder structure for MCP connectors - will be extended with actual MCP SDK integration

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct McpConnector {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub config: serde_json::Value,
}

pub struct McpManager {
    pub connectors: Arc<TokioMutex<Vec<McpConnector>>>,
    db: Arc<Database>,
    /// Legacy JSON path — kept only as a one-time migration source.
    path: std::path::PathBuf,
}

impl McpManager {
    pub fn new(db: Arc<Database>) -> Self {
        // Export/backup lives next to the database so dev and release
        // installs never overwrite each other's connector state.
        let dir = db.data_dir.clone();
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("mcp_connectors.json");
        // Legacy location (pre-DB builds wrote the sealed export to the
        // roaming app-data dir) — read-only migration source now.
        let legacy_path = dirs::data_dir()
            .map(|d| d.join("auralyne").join("mcp_connectors.json"))
            .unwrap_or_else(|| path.clone());

        // Connector storage lives in SQLite (spec: connectors in DB).
        {
            let conn = db.conn.lock().unwrap();
            let _ = conn.execute(
                "CREATE TABLE IF NOT EXISTS mcp_connectors (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    enabled INTEGER NOT NULL DEFAULT 1,
                    config TEXT NOT NULL DEFAULT '{}'
                )",
                [],
            );
        }

        let mut connectors = Self::load_from_db(&db);

        // One-time migration from the legacy JSON file (plaintext or
        // sealed export).
        if connectors.is_empty() {
            if let Ok(json) = std::fs::read_to_string(&legacy_path) {
                let plain = if crate::secrets::is_sealed(json.trim()) {
                    crate::secrets::open(json.trim())
                        .ok()
                        .map(|b| String::from_utf8_lossy(&b).to_string())
                        .unwrap_or_default()
                } else {
                    json
                };
                if let Ok(list) = serde_json::from_str::<Vec<McpConnector>>(&plain) {
                    if !list.is_empty() {
                        let mgr = Self {
                            connectors: Arc::new(TokioMutex::new(Vec::new())),
                            db: db.clone(),
                            path: path.clone(),
                        };
                        mgr.save(&list);
                        connectors = list;
                    }
                }
            }
        }

        // Installed connectors keep the config they were created with —
        // a fixed catalog entry never reaches existing installs. Heal
        // configs that exactly match a known-bad legacy signature.
        Self::heal_legacy_configs(&mut connectors);

        // Re-save once at startup: configs written before secret sealing
        // existed are plaintext in the DB — this rewrites them sealed
        // (and refreshes the encrypted JSON export) without waiting for
        // the first connector mutation.
        let initial = connectors.clone();
        let mgr = Self {
            connectors: Arc::new(TokioMutex::new(connectors)),
            db,
            path,
        };
        mgr.save(&initial);
        // Share the live connector list with the MCP runtime so the
        // model-facing meta-tools (search_mcp / describe_mcp /
        // call_mcp_tool) can enumerate connectors without AppState.
        crate::mcp::runtime::set_connector_source(mgr.connectors.clone());
        mgr
    }

    /// Legacy (command, args) signatures known to be broken, mapped to
    /// the replacement config per connector id. `npx -y blender-mcp`
    /// shipped an npm package whose bin (`dist/index.js`) has no
    /// shebang — the generated .cmd shim executes the .js directly and
    /// Windows opens it in the associated app instead of running node.
    /// The fixed config matches the current catalog entry
    /// (`uvx mcp-for-blender` + Blender auto-provisioning). Only exact
    /// legacy matches are touched — user edits are preserved.
    fn heal_legacy_configs(connectors: &mut [McpConnector]) {
        for c in connectors.iter_mut() {
            let replacement: Option<serde_json::Value> = match c.id.as_str() {
                "creative-blender"
                    if c.config.get("command").and_then(|v| v.as_str()) == Some("npx")
                        && c.config
                            .get("args")
                            .and_then(|v| v.as_array())
                            .map(|a| {
                                a.iter()
                                    .filter_map(|x| x.as_str())
                                    .collect::<Vec<_>>()
                                    == vec!["-y", "blender-mcp"]
                            })
                            .unwrap_or(false) =>
                {
                    Some(serde_json::json!({
                        "transport": "stdio",
                        "command": "uvx",
                        "args": ["mcp-for-blender"],
                        "autostart_blender": false,
                        "auth_subcommand": false
                    }))
                }
                _ => None,
            };
            let Some(mut new_cfg) = replacement else {
                // Connectors whose package has no `auth` subcommand at
                // all: without the flag, "Connect" appends a stray
                // `auth` arg and the CLI rejects it (obsidian-mcp →
                // CLI_MIXED_CONFIG_SYNTAX). Only fill the flag when the
                // stored config lacks it — explicit user settings win.
                const NO_AUTH_SUBCOMMAND: &[&str] =
                    &["memory", "puppeteer", "obsidian", "sequential-thinking"];
                if NO_AUTH_SUBCOMMAND.contains(&c.id.as_str())
                    && c.config.get("auth_subcommand").is_none()
                {
                    if let Some(obj) = c.config.as_object_mut() {
                        obj.insert("auth_subcommand".to_string(), serde_json::json!(false));
                    }
                }
                continue;
            };
            // Carry over display metadata stored next to the old config.
            for key in ["logo", "website"] {
                if let (Some(v), Some(obj)) = (c.config.get(key), new_cfg.as_object_mut()) {
                    obj.entry(key.to_string()).or_insert_with(|| v.clone());
                }
            }
            c.config = new_cfg;
        }
    }

    fn load_from_db(db: &Database) -> Vec<McpConnector> {
        let conn = db.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT id, name, description, enabled, config FROM mcp_connectors ORDER BY rowid",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |row| {
            let config_str: String = row.get(4)?;
            let config: serde_json::Value =
                serde_json::from_str(&config_str).unwrap_or(serde_json::json!({}));
            Ok(McpConnector {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                enabled: row.get::<_, i64>(3)? != 0,
                config: decrypt_config(&config),
            })
        });
        rows.map(|r| r.filter_map(|x| x.ok()).collect()).unwrap_or_default()
    }

    pub(crate) fn save(&self, connectors: &[McpConnector]) {
        let conn = self.db.conn.lock().unwrap();
        let tx = match conn.unchecked_transaction() {
            Ok(t) => t,
            Err(_) => return,
        };
        let _ = tx.execute("DELETE FROM mcp_connectors", []);
        for c in connectors {
            // Secrets inside the config (tokens, env credentials, auth
            // headers) are sealed before they touch the database — only
            // this OS user can unwrap them (see crate::secrets).
            let config =
                serde_json::to_string(&encrypt_config(&c.config)).unwrap_or_else(|_| "{}".to_string());
            let _ = tx.execute(
                "INSERT OR REPLACE INTO mcp_connectors (id, name, description, enabled, config)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    c.id,
                    c.name,
                    c.description,
                    c.enabled as i64,
                    config
                ],
            );
        }
        let _ = tx.commit();
        // Keep an encrypted JSON export as a backup next to the DB —
        // configs can carry secrets, so it gets the same sealing as
        // mcp_oauth.json instead of plaintext.
        if let Ok(json) = serde_json::to_string_pretty(connectors) {
            if let Ok(sealed) = crate::secrets::seal(json.as_bytes()) {
                let _ = std::fs::write(&self.path, sealed);
            }
        }
    }

    pub async fn add_connector(&self, connector: McpConnector) {
        let mut connectors = self.connectors.lock().await;
        if !connectors.iter().any(|c| c.id == connector.id) {
            connectors.push(connector);
            self.save(&connectors);
        }
    }

    pub async fn remove_connector(&self, id: &str) {
        let mut connectors = self.connectors.lock().await;
        connectors.retain(|c| c.id != id);
        self.save(&connectors);
    }

    pub async fn set_enabled(&self, id: &str, enabled: bool) {
        let mut connectors = self.connectors.lock().await;
        if let Some(c) = connectors.iter_mut().find(|c| c.id == id) {
            c.enabled = enabled;
            self.save(&connectors);
        }
    }

    pub async fn get_connectors(&self) -> Vec<McpConnector> {
        self.connectors.lock().await.clone()
    }

}

// ------------------------------------------------------------------
// Config secret sealing — values under sensitive keys (and everything
// inside env/headers/credentials maps) are stored as {"$enc": "..."}
// envelopes (AES-256-GCM, see crate::secrets) instead of plaintext.
// ------------------------------------------------------------------

/// Object keys whose whole subtree is treated as secret material.
fn is_secret_container(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "env" | "headers" | "variables" | "secrets" | "credentials" | "vars"
    )
}

/// Key names that mark a single string value as a secret.
fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    const NEEDLES: &[&str] = &[
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "authorization",
        "api_key",
        "apikey",
        "private_key",
        "client_secret",
        "session_key",
        "access_key",
        "auth",
    ];
    NEEDLES.iter().any(|n| k.contains(n))
}

fn encrypt_config(v: &serde_json::Value) -> serde_json::Value {
    encrypt_walk(v, false)
}

fn encrypt_walk(v: &serde_json::Value, sensitive: bool) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::Object(map) => {
            // Already-sealed marker — never double-wrap.
            if map.len() == 1 {
                if let Some(enc) = map.get("$enc").and_then(|x| x.as_str()) {
                    if crate::secrets::is_sealed(enc) {
                        return v.clone();
                    }
                }
            }
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, val) in map {
                let child_sensitive = sensitive || is_sensitive_key(k) || is_secret_container(k);
                out.insert(k.clone(), encrypt_walk(val, child_sensitive));
            }
            Value::Object(out)
        }
        Value::String(s) if sensitive => match crate::secrets::seal(s.as_bytes()) {
            Ok(env) => serde_json::json!({ "$enc": env }),
            Err(_) => v.clone(),
        },
        Value::Array(a) => Value::Array(a.iter().map(|x| encrypt_walk(x, sensitive)).collect()),
        _ => v.clone(),
    }
}

fn decrypt_config(v: &serde_json::Value) -> serde_json::Value {
    decrypt_walk(v)
}

fn decrypt_walk(v: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(enc) = map.get("$enc").and_then(|x| x.as_str()) {
                    if crate::secrets::is_sealed(enc) {
                        return match crate::secrets::open(enc) {
                            Ok(bytes) => Value::String(String::from_utf8_lossy(&bytes).to_string()),
                            Err(e) => {
                                crate::logging::log_error_backend(&format!(
                                    "[MCP] cannot decrypt connector secret: {e}"
                                ));
                                v.clone()
                            }
                        };
                    }
                }
            }
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, val) in map {
                out.insert(k.clone(), decrypt_walk(val));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(decrypt_walk).collect()),
        _ => v.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connector(id: &str, config: serde_json::Value) -> McpConnector {
        McpConnector {
            id: id.to_string(),
            name: id.to_string(),
            description: String::new(),
            enabled: true,
            config,
        }
    }

    #[test]
    fn heals_legacy_blender_mcp_config() {
        let mut list = vec![
            connector(
                "creative-blender",
                serde_json::json!({
                    "transport": "stdio",
                    "command": "npx",
                    "args": ["-y", "blender-mcp"],
                    "logo": "logo-url",
                    "website": "site-url"
                }),
            ),
            // Untouched: different connector, and blender already fixed.
            connector(
                "other",
                serde_json::json!({"transport":"stdio","command":"npx","args":["-y","x"]}),
            ),
            connector(
                "creative-blender",
                serde_json::json!({"transport":"stdio","command":"uvx","args":["mcp-for-blender"]}),
            ),
        ];
        // Two connectors can't share an id in practice; keep the healed
        // one and a duplicate-id decoy out — test the real signature only.
        list.truncate(2);
        list.push(connector(
            "creative-blender-2",
            serde_json::json!({"transport":"stdio","command":"npx","args":["-y","blender-mcp"]}),
        ));
        McpManager::heal_legacy_configs(&mut list);

        let cfg = &list[0].config;
        assert_eq!(cfg["command"], "uvx");
        assert_eq!(cfg["args"], serde_json::json!(["mcp-for-blender"]));
        assert_eq!(cfg["autostart_blender"], false);
        assert_eq!(cfg["auth_subcommand"], false);
        // Display metadata carried over.
        assert_eq!(cfg["logo"], "logo-url");
        assert_eq!(cfg["website"], "site-url");
        // Other connectors untouched — even with the same broken args.
        assert_eq!(list[1].config["command"], "npx");
        assert_eq!(list[2].config["command"], "npx");
    }
}

use super::*;

// --- Tauri Commands ---



#[tauri::command]
pub async fn add_mcp_connector(
    id: String,
    name: String,
    description: String,
    config: serde_json::Value,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let connector = McpConnector {
        id: id.clone(),
        name,
        description,
        enabled: true,
        config,
    };
    state.mcp_manager.add_connector(connector.clone()).await;
    // Start the session best-effort and expose its tools to the model.
    if let Err(e) = crate::mcp::runtime::start(&connector, true).await {
        crate::logging::log_error_backend(&format!(
            "MCP connector '{}' failed to start: {:#}",
            id, e
        ));
    }
    crate::mcp::runtime::sync_registry(&state.llama).await;
    Ok(())
}

#[tauri::command]
pub async fn remove_mcp_connector(id: String, state: State<'_, AppState>) -> Result<(), String> {
    crate::mcp::runtime::stop(&id).await;
    // Drop stored OAuth tokens — uninstalling must revoke credentials,
    // not leave them usable by a future connector with the same id.
    crate::mcp::oauth::revoke(&id);
    state.mcp_manager.remove_connector(&id).await;
    crate::mcp::runtime::sync_registry(&state.llama).await;
    Ok(())
}

#[tauri::command]
pub async fn set_mcp_connector_enabled(
    id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.mcp_manager.set_enabled(&id, enabled).await;
    if enabled {
        if let Some(c) = state
            .mcp_manager
            .get_connectors()
            .await
            .into_iter()
            .find(|c| c.id == id)
        {
            if let Err(e) = crate::mcp::runtime::start(&c, true).await {
                crate::logging::log_error_backend(&format!(
                    "MCP connector '{}' failed to start: {:#}",
                    id, e
                ));
            }
        }
    } else {
        crate::mcp::runtime::stop(&id).await;
    }
    crate::mcp::runtime::sync_registry(&state.llama).await;
    Ok(())
}

#[tauri::command]
pub async fn get_mcp_connectors(state: State<'_, AppState>) -> Result<Vec<McpConnector>, String> {
    Ok(state.mcp_manager.get_connectors().await)
}

/// Runtime status of every connector: running / failed / auth_required
/// / stopped, with the last error detail. Powers the Marketplace badges.
#[tauri::command]
pub async fn mcp_connectors_status(
    state: State<'_, AppState>,
) -> Result<Vec<crate::mcp::runtime::McpSessionStatus>, String> {
    let connectors = state.mcp_manager.get_connectors().await;
    Ok(crate::mcp::runtime::statuses(&connectors).await)
}

/// Whether the connector's last handshake failed with an auth error and
/// it supports OAuth (remote transport).
#[tauri::command]
pub async fn mcp_connector_needs_auth(id: String) -> Result<bool, String> {
    Ok(crate::mcp::runtime::connector_needs_auth(&id))
}

/// Whether OAuth tokens are stored for this connector.
#[tauri::command]
pub async fn mcp_connector_has_oauth(id: String) -> Result<bool, String> {
    Ok(crate::mcp::oauth::has_tokens(&id))
}

/// Run the interactive OAuth 2.1 flow (opens the system browser, waits
/// for the loopback redirect), then start the connector and refresh
/// the tool registry. Blocking up to ~5 min while the user authorizes.
#[tauri::command]
pub async fn authorize_mcp_oauth(
    id: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let connector = state
        .mcp_manager
        .get_connectors()
        .await
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| format!("Unknown MCP connector '{}'", id))?;
    if let Err(e) = crate::mcp::oauth::authorize(&connector, &app).await {
        crate::logging::log_error_backend(&format!("MCP OAuth '{}' failed: {e:#}", connector.id));
        return Err(format!("OAuth authorization failed: {e:#}"));
    }
    crate::mcp::runtime::start(&connector, true)
        .await
        .map_err(|e| format!("Connector start after OAuth failed: {}", e))?;
    crate::mcp::runtime::sync_registry(&state.llama).await;
    Ok(())
}

/// One-click "Connecter" for an installed MCP connector.
/// Remote transports run the interactive OAuth 2.1 flow (browser).
/// stdio packages that ship an `auth` subcommand (gongrzhe autoauth,
/// piotr-agier google-drive-mcp, …) are spawned as `<cmd> <args…> auth`,
/// which opens the provider consent page and stores tokens on disk.
/// Connectors with an explicit token/header just get (re)started.
#[tauri::command]
pub async fn mcp_connector_connect(
    id: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<String, String> {
    let connector = state
        .mcp_manager
        .get_connectors()
        .await
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| format!("Unknown MCP connector '{}'", id))?;
    let cfg = &connector.config;
    let transport = cfg
        .get("transport")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let url = cfg
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let remote = !url.is_empty()
        || matches!(
            transport.as_str(),
            "http" | "https" | "sse" | "streamable-http" | "streamable_http"
        );

    if remote {
        // Loopback endpoints (Figma desktop Dev Mode on 127.0.0.1:3845,
        // local bridges…) are plain local HTTP services — there is no
        // OAuth authorization server to discover. Just (re)start them;
        // a refused connection surfaces as a normal start error.
        let loopback = reqwest::Url::parse(url)
            .ok()
            .and_then(|u| {
                u.host_str().map(|h| {
                    h == "localhost"
                        || h.ends_with(".localhost")
                        || h == "::1"
                        || h.starts_with("127.")
                })
            })
            .unwrap_or(false);
        if loopback {
            if !connector.enabled {
                state.mcp_manager.set_enabled(&id, true).await;
            }
            crate::mcp::runtime::start(&connector, true)
                .await
                .map_err(|e| format!("Connector start failed: {e}"))?;
            crate::mcp::runtime::sync_registry(&state.llama).await;
            return Ok("reconnected".into());
        }
        // Valid stored token → just (re)start; only run the interactive
        // browser flow when there is nothing usable or the server
        // rejected the token (401/403 → auth_required).
        let mut have_usable_token = false;
        if crate::mcp::oauth::has_tokens(&id) {
            if crate::mcp::oauth::access_token(&id).await.is_some() {
                have_usable_token = true;
            }
        }
        // Stored token must also cover the connector's configured
        // scopes — a narrowed scope set forces a fresh consent.
        if have_usable_token
            && !crate::mcp::runtime::connector_needs_auth(&id)
            && crate::mcp::oauth::token_scope_covers(&connector)
        {
            if !connector.enabled {
                state.mcp_manager.set_enabled(&id, true).await;
            }
            match crate::mcp::runtime::start(&connector, true).await {
                Ok(()) => {
                    crate::mcp::runtime::sync_registry(&state.llama).await;
                    return Ok("reconnected".into());
                }
                Err(e) => {
                    let msg = format!("{e:#}");
                    let authish = msg.contains("401")
                        || msg.contains("403")
                        || msg.contains("nauthorized");
                    if !authish {
                        return Err(format!("Connector start failed: {msg}"));
                    }
                    // Token rejected — fall through to a fresh OAuth flow.
                }
            }
        }
        crate::mcp::oauth::authorize(&connector, &app)
            .await
            .map_err(|e| format!("OAuth authorization failed: {e:#}"))?;
        crate::mcp::runtime::start(&connector, true)
            .await
            .map_err(|e| format!("Connector start after OAuth failed: {e:#}"))?;
        crate::mcp::runtime::sync_registry(&state.llama).await;
        return Ok("oauth".into());
    }

    let has_explicit_auth = ["token", "api_key", "apiKey"]
        .iter()
        .any(|k| {
            cfg.get(*k)
                .and_then(|v| v.as_str())
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
        })
        || cfg
            .get("headers")
            .map(|h| h.to_string().to_lowercase().contains("authorization"))
            .unwrap_or(false);
    if has_explicit_auth {
        if !connector.enabled {
            state.mcp_manager.set_enabled(&id, true).await;
        }
        crate::mcp::runtime::start(&connector, true)
            .await
            .map_err(|e| format!("Connector start failed: {}", e))?;
        crate::mcp::runtime::sync_registry(&state.llama).await;
        return Ok("enabled".into());
    }

    // `auth_subcommand: false` marks stdio connectors that need no
    // interactive auth step at all (e.g. Blender MCP — the "server" is
    // just the local Blender addon socket). Skip the `<cmd> auth`
    // probe and start the connector directly.
    let no_auth_subcommand = cfg
        .get("auth_subcommand")
        .and_then(|v| v.as_bool())
        == Some(false);
    if no_auth_subcommand {
        if !connector.enabled {
            state.mcp_manager.set_enabled(&id, true).await;
        }
        crate::mcp::runtime::start(&connector, true)
            .await
            .map_err(|e| format!("Connector start failed: {}", e))?;
        crate::mcp::runtime::sync_registry(&state.llama).await;
        return Ok("enabled".into());
    }

    // stdio without explicit credentials: run the package's own `auth`
    // subcommand — it opens the provider consent page and saves tokens.
    let command = cfg
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Connector has no command (stdio)".to_string())?;
    let mut argv: Vec<String> = cfg
        .get("args")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    argv.push("auth".into());

    // Google autoauth packages all need a gcp-oauth.keys.json OAuth
    // client file — fail fast with a clear message instead of letting
    // npx download the package only to exit with "keys file not found".
    let joined = argv.join(" ");
    let keys_label = if joined.contains("gmail") {
        Some("gmail")
    } else if joined.contains("calendar") {
        Some("calendar")
    } else if joined.contains("google-drive") {
        Some("google-drive")
    } else {
        None
    };
    if let Some(label) = keys_label {
        let home = dirs::home_dir().unwrap_or_default();
        let rel = match label {
            "gmail" => ".gmail-mcp",
            "calendar" => ".calendar-mcp",
            _ => ".config/google-drive-mcp",
        };
        let keys = home.join(rel).join("gcp-oauth.keys.json");
        let env_ok = std::env::var("GOOGLE_DRIVE_OAUTH_CREDENTIALS")
            .map(|p| !p.trim().is_empty())
            .unwrap_or(false);
        if !env_ok && !keys.exists() {
            // Auto-install: the user usually just downloaded the OAuth
            // client JSON — find it in the usual download folders and
            // copy it where the auth command expects it.
            let mut best: Option<(std::path::PathBuf, std::time::SystemTime)> = None;
            for dir in ["Downloads", "Desktop", "Documents"] {
                let d = home.join(dir);
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("json") {
                        continue;
                    }
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if !(name.contains("googleusercontent")
                        || name.contains("client_secret")
                        || name.contains("oauth"))
                    {
                        continue;
                    }
                    let Ok(txt) = std::fs::read_to_string(&p) else { continue };
                    if !(txt.contains("googleusercontent.com") && txt.contains("client_id")) {
                        continue;
                    }
                    let mtime = ent
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    if best.as_ref().map(|(_, t)| mtime > *t).unwrap_or(true) {
                        best = Some((p, mtime));
                    }
                }
            }
            match best {
                Some((src, _)) => {
                    if let Some(parent) = keys.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    std::fs::copy(&src, &keys).map_err(|e| {
                        format!(
                            "Impossible de copier {} vers {} : {}",
                            src.display(),
                            keys.display(),
                            e
                        )
                    })?;
                    crate::logging::log_info_backend(&format!(
                        "MCP auth '{}': installed OAuth keys from {}",
                        id,
                        src.display()
                    ));
                }
                None => {
                    return Err(format!(
                        "« {} » nécessite un client OAuth Google.\n\
                         1. Dans Google Cloud Console → Credentials → Create Credentials → OAuth client ID → type « Application de bureau » → Download JSON.\n\
                         2. Laissez le fichier dans Téléchargements (ou Bureau/Documents) et recliquez sur Connecter — il sera installé automatiquement.\n\
                         Attendu dans : {}",
                        connector.name,
                        keys.display()
                    ));
                }
            }
        }
    }

    let cwd = cfg.get("cwd").and_then(|v| v.as_str()).map(str::to_string);
    let env: Vec<(String, String)> = cfg
        .get("env")
        .and_then(|v| v.as_object())
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();

    let build = |cmd_name: &str| -> tokio::process::Command {
        let mut c = tokio::process::Command::new(cmd_name);
        c.args(&argv)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        crate::core::shell::no_console(c.as_std_mut());
        if let Some(d) = &cwd {
            c.current_dir(d);
        }
        for (k, v) in &env {
            c.env(k, v);
        }
        c
    };
    let mut child = match build(command).spawn() {
        Ok(c) => c,
        Err(e) => {
            #[cfg(windows)]
            {
                build(&format!("{}.cmd", command)).spawn().map_err(|e2| {
                    format!(
                        "Cannot spawn '{}': {} (also tried .cmd: {})",
                        command, e, e2
                    )
                })?
            }
            #[cfg(not(windows))]
            {
                return Err(format!("Cannot spawn '{}': {}", command, e));
            }
        }
    };

    async fn read_all<R: tokio::io::AsyncRead + Unpin>(mut r: R) -> Vec<u8> {
        use tokio::io::AsyncReadExt;
        let mut buf = Vec::new();
        let _ = r.read_to_end(&mut buf).await;
        buf
    }
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_task = tokio::spawn(async move {
        match stdout {
            Some(s) => read_all(s).await,
            None => Vec::new(),
        }
    });
    let err_task = tokio::spawn(async move {
        match stderr {
            Some(s) => read_all(s).await,
            None => Vec::new(),
        }
    });

    // The auth flow blocks until the user finishes in the browser.
    let status = match tokio::time::timeout(
        std::time::Duration::from_secs(300),
        child.wait(),
    )
    .await
    {
        Ok(s) => s.map_err(|e| format!("Auth process wait failed: {}", e))?,
        Err(_) => {
            let _ = child.kill().await;
            return Err("Délai d'autorisation dépassé (5 min) — réessayez.".into());
        }
    };

    let out = out_task.await.unwrap_or_default();
    let err = err_task.await.unwrap_or_default();
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
    crate::logging::log_info_backend(&format!(
        "MCP auth '{}' exited {:?}:\n{}",
        id,
        status.code(),
        &combined[combined.len().saturating_sub(4000)..]
    ));

    if !status.success() {
        let tail: String = combined
            .chars()
            .rev()
            .take(1200)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        return Err(format!("L'authentification a échoué :\n{}", tail.trim()));
    }

    // Tokens are on disk now — restart so the session picks them up.
    if !connector.enabled {
        state.mcp_manager.set_enabled(&id, true).await;
    }
    let _ = crate::mcp::runtime::start(&connector, true).await;
    crate::mcp::runtime::sync_registry(&state.llama).await;
    Ok("auth".into())
}

/// Forget stored OAuth tokens for a connector.
#[tauri::command]
pub async fn revoke_mcp_oauth(id: String) -> Result<(), String> {
    crate::mcp::oauth::revoke(&id);
    Ok(())
}

// --- Tool group preferences (composer "Tools" sheet) ---

/// Builtin tool groups with their enabled state and member tool names.
#[tauri::command]
pub async fn get_tool_groups() -> Result<Vec<crate::tool_prefs::ToolGroupInfo>, String> {
    Ok(crate::tool_prefs::groups_info())
}

#[tauri::command]
pub async fn set_tool_group_enabled(group: String, enabled: bool) -> Result<(), String> {
    crate::tool_prefs::set_group_enabled(&group, enabled)
}

// --- Model Discovery Commands ---

// --- System info helpers ---

/// RAM stick details (capacity, speed, manufacturer) and system language.
/// Windows: single PowerShell CIM query. Linux: /proc/meminfo + LANG env.
pub(crate) fn ram_sticks_info() -> Option<Vec<String>> {
    #[cfg(windows)]
    {
        let script = r#"
$ram = @(Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue |
    ForEach-Object {
        $cap = if ($_.Capacity) { "{0:N1} GB" -f ($_.Capacity / 1GB) } else { "? GB" }
        $spd = if ($_.Speed) { "$($_.Speed) MHz" } else { "? MHz" }
        $mfr = if ($_.Manufacturer) { $_.Manufacturer.Trim() } else { "unknown" }
        "$cap $mfr $spd"
    })
$ram -join "`n"
"#;
        let mut ps = std::process::Command::new("powershell");
        ps.args(["-NoProfile", "-NonInteractive", "-Command", script]);
        crate::core::shell::no_console(&mut ps);
        let out = ps.output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let list: Vec<String> = text
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if list.is_empty() {
            None
        } else {
            Some(list)
        }
    }
    #[cfg(not(windows))]
    {
        // Best effort on Linux: dmidecode needs root, so report nothing.
        None
    }
}

pub(crate) fn system_language() -> Option<String> {
    #[cfg(windows)]
    {
        let script = r#"
$ui = (Get-UICulture).Name
$sys = (Get-Culture).Name
"$ui|$sys"
"#;
        let mut ps = std::process::Command::new("powershell");
        ps.args(["-NoProfile", "-NonInteractive", "-Command", script]);
        crate::core::shell::no_console(&mut ps);
        let out = ps.output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }
    #[cfg(not(windows))]
    {
        std::env::var("LANG")
            .ok()
            .or_else(|| std::env::var("LC_ALL").ok())
            .filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod workspace_tests {
    use super::*;

    pub(crate) fn test_db() -> Database {
        let path = std::env::temp_dir().join(format!(
            "auralyne_ws_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        Database::new(path).unwrap()
    }

    pub(crate) fn fts_count(db: &Database) -> i64 {
        let conn = db.conn.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM messages_fts", [], |r| r.get(0))
            .unwrap()
    }

    // ---------- Schema / migration ----------

    #[test]
    pub(crate) fn test_workspace_schema_created() {
        let db = test_db();
        let conn = db.conn.lock().unwrap();
        for table in [
            "workspaces",
            "workspace_projects",
            "workspace_memory",
            "workspace_memory_proposals",
            "messages_fts",
        ] {
            let n: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE name = ?1",
                    params![table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(n > 0, "table {} missing", table);
        }
        let mut stmt = conn
            .prepare("PRAGMA table_info(conversations)")
            .unwrap();
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(cols.iter().any(|c| c == "workspace_id"));
        for trig in ["messages_fts_ai", "messages_fts_ad", "messages_fts_au"] {
            let n: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' AND name=?1",
                    params![trig],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "trigger {} missing", trig);
        }
    }

    #[test]
    pub(crate) fn test_migration_idempotent_and_preserves_data() {
        // Legacy DB: only the old conversations/messages tables, with data.
        let path = std::env::temp_dir().join(format!(
            "auralyne_ws_legacy_{}.db",
            uuid::Uuid::new_v4()
        ));
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute(
                "CREATE TABLE conversations (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, model TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
                [],
            )
            .unwrap();
            conn.execute(
                "CREATE TABLE messages (id INTEGER PRIMARY KEY AUTOINCREMENT, conversation_id INTEGER NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL, created_at TEXT NOT NULL)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO conversations (title, model, created_at, updated_at) VALUES ('legacy', 'm', '2024-01-01T00:00:00Z', '2024-01-01T00:00:00Z')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO messages (conversation_id, role, content, created_at) VALUES (1, 'user', 'hello legacy world', '2024-01-01T00:00:00Z')",
                [],
            )
            .unwrap();
        }
        // First open runs all migrations; second must be idempotent.
        let db = Database::new(path.clone()).unwrap();
        let db2 = Database::new(path.clone()).unwrap();
        drop(db);
        let convs = db2.get_conversations().unwrap();
        assert_eq!(convs.len(), 1);
        assert_eq!(convs[0].title, "legacy");
        assert!(convs[0].workspace_id.is_none());
        // The legacy message was backfilled into the global FTS index.
        assert!(fts_count(&db2) >= 1);
        let _ = std::fs::remove_file(&path);
    }

    // ---------- Workspace CRUD ----------

    #[test]
    pub(crate) fn test_workspace_crud() {
        let db = test_db();
        let id = db
            .create_workspace("Mon WS", "desc", "instructions ici", "leaf", "#fff")
            .unwrap();
        let ws = db.get_workspace(id).unwrap().unwrap();
        assert_eq!(ws.name, "Mon WS");
        assert_eq!(ws.instructions, "instructions ici");
        assert!(ws.archived_at.is_none());

        db.update_workspace(id, Some("Nouveau"), None, Some("nouv. instr"), None, None, None)
            .unwrap();
        let ws = db.get_workspace(id).unwrap().unwrap();
        assert_eq!(ws.name, "Nouveau");
        assert_eq!(ws.description, "desc");
        assert_eq!(ws.instructions, "nouv. instr");

        db.archive_workspace(id, true).unwrap();
        assert!(db.get_all_workspaces(false).unwrap().is_empty());
        assert_eq!(db.get_all_workspaces(true).unwrap().len(), 1);
        db.archive_workspace(id, false).unwrap();
        assert_eq!(db.get_all_workspaces(false).unwrap().len(), 1);
    }

    // ---------- Workspace chats ----------

    #[test]
    pub(crate) fn test_workspace_chat_lifecycle() {
        let db = test_db();
        let ws = db.create_workspace("WS", "", "", "", "").unwrap();
        let conv_id = db.create_workspace_chat(ws, "Chat 1", "model-x").unwrap();
        let conv = db.get_conversation(conv_id).unwrap().unwrap();
        assert_eq!(conv.workspace_id, Some(ws));

        let chats = db.get_workspace_chats(ws).unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].id, conv_id);

        let plain = db.create_conversation("hors ws", "model-x").unwrap();
        assert!(db
            .get_conversation(plain)
            .unwrap()
            .unwrap()
            .workspace_id
            .is_none());
        db.move_conversation_to_workspace(plain, Some(ws)).unwrap();
        assert_eq!(db.get_workspace_chats(ws).unwrap().len(), 2);
        db.move_conversation_to_workspace(plain, None).unwrap();
        assert_eq!(db.get_workspace_chats(ws).unwrap().len(), 1);
        assert!(db.move_conversation_to_workspace(plain, Some(9999)).is_err());
    }

    // ---------- Workspace deletion deletes its conversations ----------

    #[test]
    pub(crate) fn test_delete_workspace_deletes_conversations() {
        let db = test_db();
        let ws = db.create_workspace("WS", "", "instr", "", "").unwrap();
        let conv_id = db.create_workspace_chat(ws, "Chat", "m").unwrap();
        db.add_message(conv_id, "user", "contenu important", None)
            .unwrap();
        db.upsert_workspace_memory(
            ws, "k1", "fact", "mémoire ws", "high", Some(conv_id), None, "confirmed",
        )
        .unwrap();
        db.add_workspace_memory_proposal(ws, None, "fact", "prop", Some(conv_id), None)
            .unwrap();

        let proj = db.create_project("dossier", "/tmp/dossier").unwrap();
        db.link_workspace_project(ws, proj).unwrap();
        assert_eq!(db.get_workspace_projects(ws).unwrap().len(), 1);

        db.delete_workspace(ws).unwrap();

        assert!(db.get_conversation(conv_id).unwrap().is_none());
        assert!(db.get_messages(conv_id).unwrap().is_empty());
        assert!(db.get_workspace(ws).unwrap().is_none());
        assert!(db.get_all_workspaces(true).unwrap().is_empty());
        assert!(db.list_workspace_memory(ws, true).unwrap().is_empty());
        assert!(db
            .list_workspace_memory_proposals(ws, false)
            .unwrap()
            .is_empty());
        assert!(db.get_workspace_projects(ws).unwrap().is_empty());
        assert!(db.get_project(proj).unwrap().is_some());
    }

    // ---------- delete_conversation cleans dependents ----------

    #[test]
    pub(crate) fn test_delete_conversation_cleans_dependents() {
        let db = test_db();
        let conv = db.create_conversation("c", "m").unwrap();
        let mid = db
            .add_message(conv, "user", "msg fts test", None)
            .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            let now = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT INTO tool_calls (id, conversation_id, tool_name, state, created_at) VALUES ('tc1', ?1, 't', 'done', ?2)",
                params![conv, now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO attachments (id, conversation_id, original_name, stored_path, extension, size_bytes, sha256, created_at) VALUES ('at1', ?1, 'a.txt', '/tmp/a.txt', 'txt', 1, 'h', ?2)",
                params![conv, now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO conversation_summaries (conversation_id, summary, summary_version, covered_message_id_start, covered_message_id_end, created_at) VALUES (?1, 's', 1, 1, 1, ?2)",
                params![conv, now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO task_state (conversation_id, original_request, created_at, updated_at) VALUES (?1, 'req', ?2, ?2)",
                params![conv, now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO paste_documents (id, filename, storage_path, character_count, size_bytes, line_count, sha256, created_at, expires_at) VALUES ('pd1', 'f.txt', '/tmp/f', 1, 1, 1, 'h', ?1, ?1)",
                params![now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO paste_refs (paste_id, conversation_id, created_at) VALUES ('pd1', ?1, ?2)",
                params![conv, now],
            )
            .unwrap();
        }
        assert!(fts_count(&db) >= 1);

        db.delete_conversation(conv).unwrap();

        assert!(db.get_conversation(conv).unwrap().is_none());
        let conn = db.conn.lock().unwrap();
        let remaining: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages_fts WHERE rowid = ?1",
                params![mid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining, 0);
        for (table, col) in [
            ("tool_calls", "conversation_id"),
            ("attachments", "conversation_id"),
            ("conversation_summaries", "conversation_id"),
            ("task_state", "conversation_id"),
            ("paste_refs", "conversation_id"),
        ] {
            let n: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {} WHERE {}=?1", table, col),
                    params![conv],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 0, "{} rows left for deleted conversation", table);
        }
    }

    // ---------- FTS sync ----------

    #[test]
    pub(crate) fn test_fts_insert_update_delete_and_move() {
        let db = test_db();
        let ws = db.create_workspace("WS", "", "", "", "").unwrap();
        let conv = db.create_workspace_chat(ws, "c", "m").unwrap();
        let mid = db
            .add_message(conv, "user", "le renard brun saute", None)
            .unwrap();

        let hits = db.search_workspace_messages(ws, "renard", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].message_id, mid);
        assert_eq!(hits[0].conversation_id, conv);

        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE messages SET content = 'le loup gris court' WHERE id = ?1",
                params![mid],
            )
            .unwrap();
        }
        assert!(db
            .search_workspace_messages(ws, "renard", 10)
            .unwrap()
            .is_empty());
        assert_eq!(db.search_workspace_messages(ws, "loup", 10).unwrap().len(), 1);

        // Moving keeps FTS entries: the hit just changes scope.
        let ws2 = db.create_workspace("WS2", "", "", "", "").unwrap();
        db.move_conversation_to_workspace(conv, Some(ws2)).unwrap();
        assert!(db
            .search_workspace_messages(ws, "loup", 10)
            .unwrap()
            .is_empty());
        assert_eq!(db.search_workspace_messages(ws2, "loup", 10).unwrap().len(), 1);

        db.rebuild_messages_fts().unwrap();
        assert_eq!(db.search_workspace_messages(ws2, "loup", 10).unwrap().len(), 1);

        db.delete_conversation(conv).unwrap();
        assert!(db
            .search_workspace_messages(ws2, "loup", 10)
            .unwrap()
            .is_empty());
        assert_eq!(fts_count(&db), 0);
    }

    #[test]
    pub(crate) fn test_fts_workspace_isolation() {
        let db = test_db();
        let ws_a = db.create_workspace("A", "", "", "", "").unwrap();
        let ws_b = db.create_workspace("B", "", "", "", "").unwrap();
        let conv_a = db.create_workspace_chat(ws_a, "ca", "m").unwrap();
        let conv_b = db.create_workspace_chat(ws_b, "cb", "m").unwrap();
        let conv_free = db.create_conversation("free", "m").unwrap();

        // FTS5 matches whole tokens only: every message shares the token
        // 'partage' plus a unique one, so a 'partage' search hits all three
        // conversations in the index and the workspace filter must isolate.
        db.add_message(conv_a, "user", "alpha partage", None).unwrap();
        db.add_message(conv_b, "user", "beta partage", None).unwrap();
        db.add_message(conv_free, "user", "free partage", None)
            .unwrap();

        let ha = db.search_workspace_messages(ws_a, "partage", 10).unwrap();
        assert_eq!(ha.len(), 1);
        assert_eq!(ha[0].conversation_id, conv_a);
        let hb = db.search_workspace_messages(ws_b, "partage", 10).unwrap();
        assert_eq!(hb.len(), 1);
        assert_eq!(hb[0].conversation_id, conv_b);
        // the free chat is indexed globally but invisible to both workspaces
        assert!(!ha.iter().any(|h| h.conversation_id == conv_free));
        assert!(!hb.iter().any(|h| h.conversation_id == conv_free));
    }

    // ---------- Memory ----------

    #[test]
    pub(crate) fn test_memory_upsert_conflict_and_proposals() {
        let db = test_db();
        let ws = db.create_workspace("WS", "", "", "", "").unwrap();

        db.upsert_workspace_memory(
            ws, "k", "hypothesis", "peut-être X", "low", None, None, "proposed",
        )
        .unwrap();
        let mem = db.list_workspace_memory(ws, true).unwrap().remove(0);
        assert_eq!(mem.status, "proposed");

        // A later write cannot silently promote it: upsert keeps the
        // existing non-confirmed status unless explicitly set via
        // set_workspace_memory_status / proposal approval.
        db.upsert_workspace_memory(
            ws, "k", "hypothesis", "peut-être Y", "low", None, None, "confirmed",
        )
        .unwrap();
        let mem = db.list_workspace_memory(ws, true).unwrap().remove(0);
        assert_eq!(mem.status, "proposed");
        assert_eq!(mem.content, "peut-être Y");

        // confirmed is never demoted by a later upsert
        db.set_workspace_memory_status(mem.id, "confirmed").unwrap();
        db.upsert_workspace_memory(
            ws, "k", "fact", "fait confirmé", "high", None, None, "obsolete",
        )
        .unwrap();
        let mem = db.list_workspace_memory(ws, true).unwrap().remove(0);
        assert_eq!(mem.status, "confirmed");
        assert_eq!(mem.content, "fait confirmé");

        // proposal approval -> confirmed memory
        let pid = db
            .add_workspace_memory_proposal(ws, Some("dec1"), "decision", "on utilise SQLite", None, None)
            .unwrap();
        db.resolve_workspace_memory_proposal(pid, true).unwrap();
        assert!(db
            .list_workspace_memory(ws, true)
            .unwrap()
            .iter()
            .any(|m| m.memory_key == "dec1" && m.status == "confirmed"));
        assert_eq!(
            db.list_workspace_memory_proposals(ws, false)
                .unwrap()[0]
                .status,
            "approved"
        );

        // rejection stays out of memory
        let pid2 = db
            .add_workspace_memory_proposal(ws, Some("bad"), "fact", "faux", None, None)
            .unwrap();
        db.resolve_workspace_memory_proposal(pid2, false).unwrap();
        assert!(!db
            .list_workspace_memory(ws, true)
            .unwrap()
            .iter()
            .any(|m| m.memory_key == "bad"));
    }

    // ---------- Shared folders ----------

    #[test]
    pub(crate) fn test_workspace_project_links() {
        let db = test_db();
        let ws = db.create_workspace("WS", "", "", "", "").unwrap();
        let p1 = db.create_project("p1", "/tmp/p1").unwrap();
        let p2 = db.create_project("p2", "/tmp/p2").unwrap();
        db.link_workspace_project(ws, p1).unwrap();
        db.link_workspace_project(ws, p2).unwrap();
        db.link_workspace_project(ws, p1).unwrap(); // idempotent
        assert_eq!(db.get_workspace_projects(ws).unwrap().len(), 2);
        db.unlink_workspace_project(ws, p1).unwrap();
        assert_eq!(db.get_workspace_projects(ws).unwrap().len(), 1);
        assert!(db.link_workspace_project(9999, p2).is_err());
        assert!(db.link_workspace_project(ws, 9999).is_err());
    }
}

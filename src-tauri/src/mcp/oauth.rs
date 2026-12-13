//! OAuth 2.1 for remote MCP connectors — authorization code + PKCE,
//! dynamic client registration and token refresh.
//!
//! Tokens are stored per connector in `mcp_oauth.json` under the app data
//! dir, sealed with AES-256-GCM (`crate::secrets`) — the master key lives
//! in the OS credential store, so only this OS user can decrypt them.
//! Legacy plaintext files are read once and rewritten sealed on the next
//! save. Tokens are NEVER sent to the model: they only become HTTP
//! headers on requests to the MCP server itself.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::core::McpConnector;

// ------------------------------------------------------------------
// Token store
// ------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredTokens {
    access_token: String,
    refresh_token: Option<String>,
    /// unix seconds
    expires_at: Option<i64>,
    token_type: String,
    scope: Option<String>,
    client_id: String,
    client_secret: Option<String>,
    token_endpoint: String,
    /// RFC 8707 resource indicator — echoed on refresh requests.
    #[serde(default)]
    resource: Option<String>,
}

fn store_path() -> PathBuf {
    dirs::data_dir()
        .map(|d| d.join("auralyne").join("mcp_oauth.json"))
        .unwrap_or_else(|| PathBuf::from("mcp_oauth.json"))
}

fn load_store() -> HashMap<String, StoredTokens> {
    let raw = match std::fs::read_to_string(store_path()) {
        Ok(s) => s,
        Err(_) => return HashMap::new(),
    };
    // Sealed envelope (current format) or legacy plaintext JSON.
    let plain = if crate::secrets::is_sealed(raw.trim()) {
        match crate::secrets::open(raw.trim()) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).to_string(),
            Err(e) => {
                crate::logging::log_error_backend(&format!(
                    "[MCP OAUTH] cannot decrypt token store: {e}"
                ));
                return HashMap::new();
            }
        }
    } else {
        raw
    };
    serde_json::from_str(&plain).unwrap_or_default()
}

fn save_store(map: &HashMap<String, StoredTokens>) {
    let path = store_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string_pretty(map) {
        // Seal before writing — tokens must never hit disk in plaintext.
        match crate::secrets::seal(json.as_bytes()) {
            Ok(sealed) => {
                let _ = std::fs::write(path, sealed);
            }
            Err(e) => {
                crate::logging::log_error_backend(&format!(
                    "[MCP OAUTH] secret sealing failed, tokens not persisted: {e}"
                ));
            }
        }
    }
}

static TOKEN_CACHE: OnceLock<Mutex<HashMap<String, StoredTokens>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, StoredTokens>> {
    TOKEN_CACHE.get_or_init(|| {
        let map = load_store();
        // Re-write once at startup: legacy plaintext token files are
        // migrated to the sealed format without waiting for the next
        // token refresh.
        save_store(&map);
        Mutex::new(map)
    })
}

fn get_tokens(connector_id: &str) -> Option<StoredTokens> {
    cache().lock().unwrap().get(connector_id).cloned()
}

fn put_tokens(connector_id: &str, tokens: StoredTokens) {
    let mut map = cache().lock().unwrap();
    map.insert(connector_id.to_string(), tokens);
    save_store(&map);
}

pub fn has_tokens(connector_id: &str) -> bool {
    get_tokens(connector_id).is_some()
}

pub fn revoke(connector_id: &str) {
    let mut map = cache().lock().unwrap();
    if map.remove(connector_id).is_some() {
        save_store(&map);
    }
}

// ------------------------------------------------------------------
// OAuth discovery (RFC 9728 protected-resource + RFC 8414 AS metadata)
// ------------------------------------------------------------------

#[derive(Debug, Default)]
struct OAuthEndpoints {
    authorization_endpoint: String,
    token_endpoint: String,
    registration_endpoint: Option<String>,
    scopes: Vec<String>,
}

fn well_known_url(base: &reqwest::Url, resource: bool) -> String {
    let mut u = base.clone();
    u.set_path(&format!(
        "/.well-known/{}",
        if resource {
            "oauth-protected-resource"
        } else {
            "oauth-authorization-server"
        }
    ));
    u.set_query(None);
    u.to_string()
}

async fn discover(client: &reqwest::Client, mcp_url: &str) -> Result<OAuthEndpoints> {
    let base = reqwest::Url::parse(mcp_url).context("Invalid MCP URL")?;

    // 1. Protected-resource metadata -> authorization server(s).
    // RFC 9728 §3.1 inserts the well-known prefix BEFORE the resource
    // path — Google serves `/.well-known/oauth-protected-resource/mcp/v1`,
    // not the origin-level document. Try path-level first, then origin.
    let mut as_urls: Vec<String> = Vec::new();
    let mut scopes: Vec<String> = Vec::new();
    let mut pr_urls = Vec::new();
    {
        let mut u = base.clone();
        u.set_path(&format!(
            "/.well-known/oauth-protected-resource{}",
            base.path()
        ));
        u.set_query(None);
        pr_urls.push(u.to_string());
    }
    pr_urls.push(well_known_url(&base, true));
    'pr: for pr_url in pr_urls {
        if let Ok(resp) = client.get(&pr_url).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(arr) = v.get("authorization_servers").and_then(|a| a.as_array()) {
                        for s in arr {
                            if let Some(u) = s.as_str() {
                                as_urls.push(u.to_string());
                            }
                        }
                    }
                    if let Some(arr) = v.get("scopes_supported").and_then(|a| a.as_array()) {
                        for s in arr {
                            if let Some(u) = s.as_str() {
                                scopes.push(u.to_string());
                            }
                        }
                    }
                    if !as_urls.is_empty() {
                        break 'pr;
                    }
                }
            }
        }
    }
    // Fallback: the MCP origin itself is the AS.
    if as_urls.is_empty() {
        as_urls.push(base.origin().ascii_serialization());
    }

    // 2. Authorization-server metadata.
    for as_url in as_urls {
        let as_base = match reqwest::Url::parse(&as_url) {
            Ok(u) => u,
            Err(_) => continue,
        };
        // RFC 8414 metadata first; some providers (Google) only publish
        // the OIDC discovery document instead.
        let mut meta_urls = vec![well_known_url(&as_base, false)];
        {
            let mut u = as_base.clone();
            u.set_path("/.well-known/openid-configuration");
            u.set_query(None);
            meta_urls.push(u.to_string());
        }
        let mut meta: Option<Value> = None;
        for meta_url in meta_urls {
            if let Ok(r) = client.get(&meta_url).send().await {
                if r.status().is_success() {
                    if let Ok(v) = r.json::<Value>().await {
                        meta = Some(v);
                        break;
                    }
                }
            }
        }
        let meta = match meta {
            Some(v) => v,
            None => continue,
        };
        let auth_ep = meta
            .get("authorization_endpoint")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let tok_ep = meta
            .get("token_endpoint")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if auth_ep.is_empty() || tok_ep.is_empty() {
            continue;
        }
        return Ok(OAuthEndpoints {
            authorization_endpoint: auth_ep,
            token_endpoint: tok_ep,
            registration_endpoint: meta
                .get("registration_endpoint")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            scopes: scopes.clone(),
        });
    }
    bail!("OAuth: could not discover authorization server for {}", mcp_url)
}

// ------------------------------------------------------------------
// Dynamic client registration (RFC 7591)
// ------------------------------------------------------------------

async fn register_client(
    client: &reqwest::Client,
    reg_endpoint: &str,
    redirect_uri: &str,
) -> Result<(String, Option<String>)> {
    let body = json!({
        "client_name": "Auralyne",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let resp = client
        .post(reg_endpoint)
        .json(&body)
        .send()
        .await
        .context("OAuth dynamic registration failed")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        bail!("OAuth registration {} — {}", status, &text[..text.len().min(200)]);
    }
    let v: Value = resp.json().await.context("OAuth registration: bad JSON")?;
    let client_id = v
        .get("client_id")
        .and_then(|c| c.as_str())
        .ok_or_else(|| anyhow!("OAuth registration: no client_id"))?
        .to_string();
    let client_secret = v
        .get("client_secret")
        .and_then(|c| c.as_str())
        .map(|s| s.to_string());
    Ok((client_id, client_secret))
}

/// Shared OAuth client for Google Workspace MCP endpoints (they support
/// neither RFC 7591 dynamic registration nor Client ID Metadata
/// Documents). One Desktop-app client covers Gmail, Calendar, Drive and
/// the other Workspace MCPs — Google treats the embedded secret as
/// public (PKCE is the real protection), so it is never a confidential
/// credential.
///
/// Resolution order:
///   1. Compile-time `AURALYNE_GOOGLE_CLIENT_ID` / `_SECRET` env vars —
///      injected by CI/release builds, never committed.
///   2. Runtime env vars of the same names — local dev override.
///   3. `data/plugins/google-oauth.json`:
///      `{"client_id": "...", "client_secret": "..."}` — developer machine
///      only (the whole `src-tauri/data/` tree is gitignored).
pub fn shared_oauth_client() -> Option<(String, Option<String>)> {
    let compile_id = option_env!("AURALYNE_GOOGLE_CLIENT_ID");
    let compile_secret = option_env!("AURALYNE_GOOGLE_CLIENT_SECRET");
    if let Some(id) = compile_id.map(str::trim).filter(|s| !s.is_empty()) {
        return Some((
            id.to_string(),
            compile_secret
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        ));
    }
    if let (Ok(id), _) = (
        std::env::var("AURALYNE_GOOGLE_CLIENT_ID"),
        std::env::var("AURALYNE_GOOGLE_CLIENT_SECRET"),
    ) {
        let id = id.trim().to_string();
        if !id.is_empty() {
            let secret = std::env::var("AURALYNE_GOOGLE_CLIENT_SECRET")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            return Some((id, secret));
        }
    }
    let path = crate::plugins::PluginManager::global()
        .root()
        .join("google-oauth.json");
    let txt = std::fs::read_to_string(path).ok()?;
    // The file may be a sealed `enc:v1:` envelope (preferred — the master
    // key lives in the OS credential store) or legacy plaintext JSON.
    let plain = if crate::secrets::is_sealed(txt.trim()) {
        let bytes = crate::secrets::open(txt.trim()).ok()?;
        String::from_utf8(bytes).ok()?
    } else {
        txt
    };
    let v: Value = serde_json::from_str(&plain).ok()?;
    let id = v.get("client_id")?.as_str()?.trim().to_string();
    if id.is_empty() {
        return None;
    }
    let secret = v
        .get("client_secret")
        .and_then(|s| s.as_str())
        .map(str::to_string);
    Some((id, secret))
}

/// True when a Google OAuth client is configured by any source.
pub fn google_oauth_configured() -> bool {
    shared_oauth_client().is_some()
}

/// Startup sanity check: warn loudly (once) when Google Workspace
/// connectors are installed but no shared OAuth client exists — the
/// user would otherwise only discover it at the first Connect click.
pub fn validate_google_oauth_at_startup(connectors: &[McpConnector]) {
    let needs_google = connectors.iter().any(|c| {
        c.config
            .get("url")
            .and_then(|v| v.as_str())
            .map(|u| u.contains("googleapis.com"))
            .unwrap_or(false)
    });
    if needs_google && !google_oauth_configured() {
        crate::logging::log_error_backend(
            "[MCP OAUTH] Google Workspace connectors are installed but no \
             shared OAuth client is configured. Set AURALYNE_GOOGLE_CLIENT_ID \
             / AURALYNE_GOOGLE_CLIENT_SECRET (build or runtime env) or create \
             data/plugins/google-oauth.json — see docs.",
        );
    }
}

/// OAuth scopes declared by the connector catalog entry, if any.
/// `config.scopes` is the required set sent on every authorization —
/// it replaces the server's whole `scopes_supported` list so the user
/// only consents to what the connector actually needs. `config.
/// optional_scopes` stays out of the consent screen unless
/// `config.oauth_optional_scopes` is true — keeps least-privilege while
/// letting a connector opt into extra permissions explicitly (e.g.
/// Gmail `create_filter` needs `gmail.settings.basic`). Connectors
/// without `scopes` keep the discovery behaviour unchanged.
fn configured_scopes(connector: &McpConnector) -> Option<Vec<String>> {
    let arr = connector.config.get("scopes")?.as_array()?;
    let mut out: Vec<String> = arr
        .iter()
        .filter_map(|s| s.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string))
        .collect();
    if out.is_empty() {
        return None;
    }
    if connector
        .config
        .get("oauth_optional_scopes")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        if let Some(opt) = connector.config.get("optional_scopes").and_then(|a| a.as_array()) {
            out.extend(
                opt.iter()
                    .filter_map(|s| s.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)),
            );
        }
    }
    Some(out)
}

/// Whether the stored grant already covers the connector's configured
/// scopes. When the catalog narrows `scopes` after a consent was given,
/// the old token keeps working with the broader grant — this check
/// forces a fresh consent so least-privilege actually applies.
/// Returns true when there is nothing to compare (no configured scopes,
/// or the server never reported granted scopes) to avoid re-auth loops.
pub fn token_scope_covers(connector: &McpConnector) -> bool {
    let Some(t) = get_tokens(&connector.id) else {
        return false;
    };
    let (Some(granted), Some(want)) = (t.scope, configured_scopes(connector)) else {
        return true;
    };
    let granted: std::collections::HashSet<&str> = granted.split_whitespace().collect();
    want.iter().all(|s| granted.contains(s.as_str()))
}

// ------------------------------------------------------------------
// PKCE
// ------------------------------------------------------------------

fn pkce_pair() -> (String, String) {
    // 64 url-safe chars from two uuids + timestamp entropy.
    let raw = format!(
        "{}{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let verifier = URL_SAFE_NO_PAD.encode(Sha256::digest(raw.as_bytes()));
    // RFC 7636: verifier 43-128 chars; our b64 sha256 = 43 chars. Good.
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

// ------------------------------------------------------------------
// Loopback redirect listener (hand-rolled HTTP/1.1, no extra deps)
// ------------------------------------------------------------------

async fn wait_for_callback(
    listener: tokio::net::TcpListener,
    expected_state: &str,
) -> Result<String> {
    let (mut sock, _) = listener.accept().await?;
    let mut buf = vec![0u8; 8192];
    let n = sock.read(&mut buf).await?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let path = req
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("");
    let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut code = None;
    let mut state_ok = false;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = urlencoding::decode(v).unwrap_or_default().to_string();
        match k {
            "code" => code = Some(v),
            "state" => state_ok = v == expected_state,
            _ => {}
        }
    }
    let html = if code.is_some() && state_ok {
        "<html><body><h2>Connecté à Auralyne — vous pouvez fermer cet onglet.</h2></body></html>"
    } else {
        "<html><body><h2>Autorisation refusée ou invalide.</h2></body></html>"
    };
    let resp = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = sock.write_all(resp.as_bytes()).await;
    let _ = sock.shutdown().await;
    match code {
        Some(c) if state_ok => Ok(c),
        _ => bail!("OAuth callback missing code or state mismatch"),
    }
}

// ------------------------------------------------------------------
// Token exchange / refresh
// ------------------------------------------------------------------

async fn token_request(
    client: &reqwest::Client,
    token_endpoint: &str,
    form: &[(&str, &str)],
) -> Result<StoredTokensFields> {
    let resp = client
        .post(token_endpoint)
        .form(form)
        .send()
        .await
        .context("OAuth token request failed")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        bail!("OAuth token endpoint {} — {}", status, &text[..text.len().min(300)]);
    }
    let v: Value = resp.json().await.context("OAuth token: bad JSON")?;
    Ok(StoredTokensFields::from_value(&v))
}

struct StoredTokensFields {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    token_type: String,
    scope: Option<String>,
}

impl StoredTokensFields {
    fn from_value(v: &Value) -> Self {
        Self {
            access_token: v
                .get("access_token")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string(),
            refresh_token: v
                .get("refresh_token")
                .and_then(|t| t.as_str())
                .map(|s| s.to_string()),
            expires_in: v.get("expires_in").and_then(|e| e.as_i64()),
            token_type: v
                .get("token_type")
                .and_then(|t| t.as_str())
                .unwrap_or("Bearer")
                .to_string(),
            scope: v.get("scope").and_then(|s| s.as_str()).map(|s| s.to_string()),
        }
    }
}

// ------------------------------------------------------------------
// Public API
// ------------------------------------------------------------------

/// Run the full interactive OAuth flow for a connector: discovery,
/// (optional) dynamic registration, browser authorization on a loopback
/// redirect, code exchange. Stores tokens for future requests.
/// Opens the system browser — the caller should warn the user first.
/// Best-effort progress event for the UI — the auth flow can block for
/// minutes while the user authorizes in the browser, so the frontend
/// needs live stages instead of a frozen spinner.
fn emit_auth(app: &tauri::AppHandle, connector_id: &str, stage: &str) {
    use tauri::Manager;
    let _ = app.emit_all(
        "mcp:auth",
        json!({ "connector": connector_id, "stage": stage }),
    );
}

pub async fn authorize(connector: &McpConnector, app: &tauri::AppHandle) -> Result<()> {
    let url = connector
        .config
        .get("url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Connector '{}' has no url", connector.id))?
        .to_string();
    // OAuth traffic carries tokens — the MCP endpoint must be HTTPS
    // (loopback dev servers excepted, same rule as the runtime).
    crate::mcp::runtime::ensure_secure_url(&url)?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .context("Cannot build OAuth HTTP client")?;

    let mut endpoints = discover(&client, &url).await?;
    // Catalog-declared scopes win over the server's full
    // `scopes_supported` list — least privilege per connector.
    if let Some(scopes) = configured_scopes(connector) {
        endpoints.scopes = scopes;
    }

    // Loopback listener on an ephemeral port.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .context("Cannot bind OAuth loopback listener")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{}/callback", port);

    // Reuse stored client_id if we already registered for this connector.
    let existing = get_tokens(&connector.id);
    let (client_id, client_secret) = match existing {
        Some(t) => (t.client_id, t.client_secret),
        None => {
            // 1) per-connector credentials shipped in the catalog config
            let cfg_client = connector
                .config
                .get("oauth_client_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|id| {
                    (
                        id.to_string(),
                        connector
                            .config
                            .get("oauth_client_secret")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                    )
                });
            // 2) shared Google OAuth client — googleapis.com MCP
            //    servers have no dynamic registration endpoint.
            let shared = if cfg_client.is_none() && url.contains("googleapis.com") {
                shared_oauth_client()
            } else {
                None
            };
            match cfg_client.or(shared) {
                Some(pair) => pair,
                None => match &endpoints.registration_endpoint {
                    Some(reg) => register_client(&client, reg, &redirect_uri).await?,
                    None => {
                        // Public client without DCR: some providers accept any
                        // client_id — fall back to a fixed one.
                        ("auralyne".to_string(), None)
                    }
                },
            }
        }
    };

    if url.contains("googleapis.com") && client_id == "auralyne" && client_secret.is_none() {
        bail!(
            "Google Workspace MCP requires Auralyne's shared OAuth client, \
             which is not configured on this build. The developer must set \
             AURALYNE_GOOGLE_CLIENT_ID / AURALYNE_GOOGLE_CLIENT_SECRET at \
             build time (or provide data/plugins/google-oauth.json locally) \
             — see the Google Workspace setup documentation."
        );
    }

    // PKCE + state.
    let (verifier, challenge) = pkce_pair();
    let state = uuid::Uuid::new_v4().simple().to_string();

    let mut auth_url = reqwest::Url::parse(&endpoints.authorization_endpoint)
        .context("Invalid authorization_endpoint")?;
    {
        let mut q = auth_url.query_pairs_mut();
        q.append_pair("response_type", "code");
        q.append_pair("client_id", &client_id);
        q.append_pair("redirect_uri", &redirect_uri);
        q.append_pair("code_challenge", &challenge);
        q.append_pair("code_challenge_method", "S256");
        q.append_pair("state", &state);
        q.append_pair("resource", &url); // RFC 8707 resource indicator
        if !endpoints.scopes.is_empty() {
            q.append_pair("scope", &endpoints.scopes.join(" "));
        }
        if url.contains("googleapis.com") {
            // Google only issues a refresh token with offline access +
            // an explicit consent prompt.
            q.append_pair("access_type", "offline");
            q.append_pair("prompt", "consent");
        }
    }

    // Open the system browser via Tauri's shell scope — it uses the
    // `open` crate, which handles cmd/Explorer quoting correctly on
    // Windows, `open` on macOS and `xdg-open` on Linux.
    let auth_url_string = auth_url.to_string();
    emit_auth(app, &connector.id, "browser_opening");
    let app_for_open = app.clone();
    tokio::task::spawn_blocking(move || {
        use tauri::Manager;
        tauri::api::shell::open(&app_for_open.shell_scope(), &auth_url_string, None)
            .map_err(|e| anyhow!("failed to open browser: {e}"))
    })
    .await
    .context("browser open task panicked")??;
    emit_auth(app, &connector.id, "waiting_for_user");

    // Wait for the redirect (5 min max).
    let code = tokio::time::timeout(Duration::from_secs(300), wait_for_callback(listener, &state))
        .await
        .map_err(|_| anyhow!("OAuth authorization timed out"))??;
    emit_auth(app, &connector.id, "exchanging_code");

    // Exchange code for tokens. `resource` (RFC 8707) must be repeated
    // here — strict authorization servers like Canva's reject the
    // exchange without it.
    let mut form: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("client_id", client_id.as_str()),
        ("code_verifier", verifier.as_str()),
        ("resource", url.as_str()),
    ];
    let secret_storage;
    if let Some(sec) = &client_secret {
        secret_storage = sec.clone();
        form.push(("client_secret", secret_storage.as_str()));
    }
    let fields = token_request(&client, &endpoints.token_endpoint, &form).await?;

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    put_tokens(
        &connector.id,
        StoredTokens {
            access_token: fields.access_token,
            refresh_token: fields.refresh_token,
            expires_at: fields.expires_in.map(|e| now + e),
            token_type: fields.token_type,
            scope: fields.scope,
            client_id,
            client_secret,
            token_endpoint: endpoints.token_endpoint,
            resource: Some(url),
        },
    );
    emit_auth(app, &connector.id, "connected");
    Ok(())
}

/// Access token for requests, refreshing when expired. Returns None when
/// the connector has never been authorized.
pub async fn access_token(connector_id: &str) -> Option<String> {
    let mut t = get_tokens(connector_id)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Refresh 60s before expiry.
    let expired = t.expires_at.map(|e| now + 60 >= e).unwrap_or(false);
    if expired {
        if let Some(rt) = t.refresh_token.clone() {
            if let Ok(fields) = refresh(&t, &rt).await {
                t.access_token = fields.access_token;
                if let Some(nr) = fields.refresh_token {
                    t.refresh_token = Some(nr);
                }
                t.expires_at = fields.expires_in.map(|e| now + e);
                t.token_type = fields.token_type;
                t.scope = fields.scope;
                put_tokens(connector_id, t.clone());
            } else {
                return None; // refresh failed -> user must re-authorize
            }
        } else {
            return None;
        }
    }
    Some(t.access_token)
}

async fn refresh(t: &StoredTokens, refresh_token: &str) -> Result<StoredTokensFields> {
    let client = reqwest::Client::new();
    let mut form: Vec<(&str, &str)> = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", t.client_id.as_str()),
    ];
    if let Some(res) = t.resource.as_deref() {
        form.push(("resource", res));
    }
    let secret_storage;
    if let Some(sec) = &t.client_secret {
        secret_storage = sec.clone();
        form.push(("client_secret", secret_storage.as_str()));
    }
    token_request(&client, &t.token_endpoint, &form).await
}

/// Open a URL in the system browser (best effort, never fatal).
/// Kept for callers without an AppHandle; prefer `tauri::api::shell::open`.
#[allow(dead_code)]
fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/c", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

// ------------------------------------------------------------------
// Unit tests
// ------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_pair_is_valid() {
        let (verifier, challenge) = pkce_pair();
        // RFC 7636: verifier 43-128 chars, unreserved [A-Za-z0-9-._~].
        assert!(verifier.len() >= 43 && verifier.len() <= 128);
        assert!(verifier
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)));
        assert_eq!(challenge.len(), 43);
        // Challenge must equal base64url(sha256(verifier)).
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        assert_eq!(challenge, expected);
        // Two calls produce different pairs.
        let (v2, _) = pkce_pair();
        assert_ne!(verifier, v2);
    }

    #[test]
    fn token_fields_parse() {
        let v = json!({
            "access_token": "at",
            "refresh_token": "rt",
            "expires_in": 3600,
            "token_type": "Bearer",
            "scope": "read"
        });
        let f = StoredTokensFields::from_value(&v);
        assert_eq!(f.access_token, "at");
        assert_eq!(f.refresh_token.as_deref(), Some("rt"));
        assert_eq!(f.expires_in, Some(3600));
        assert_eq!(f.token_type, "Bearer");
        assert_eq!(f.scope.as_deref(), Some("read"));
    }

    #[test]
    fn token_fields_defaults() {
        let f = StoredTokensFields::from_value(&json!({"access_token": "x"}));
        assert_eq!(f.token_type, "Bearer");
        assert!(f.refresh_token.is_none());
        assert!(f.expires_in.is_none());
    }

    /// Dev tool — seals a plaintext file into the `enc:v1:` format and
    /// verifies the roundtrip. No-op unless both env vars are set:
    ///   AURALYNE_SEAL_SRC=plain.json AURALYNE_SEAL_DST=out.enc \
    ///     cargo test seal_file_roundtrip
    #[test]
    fn seal_file_roundtrip() {
        let (Ok(src), Ok(dst)) = (
            std::env::var("AURALYNE_SEAL_SRC"),
            std::env::var("AURALYNE_SEAL_DST"),
        ) else {
            return;
        };
        let plain = std::fs::read(&src).expect("seal src unreadable");
        let sealed = crate::secrets::seal(&plain).expect("seal failed");
        assert!(crate::secrets::is_sealed(&sealed));
        let back = crate::secrets::open(&sealed).expect("open failed");
        assert_eq!(back, plain, "sealed roundtrip mismatch");
        std::fs::write(&dst, &sealed).expect("seal dst unwritable");
        eprintln!("sealed {} -> {}", src, dst);
    }

    #[test]
    fn well_known_urls() {
        let base = reqwest::Url::parse("https://mcp.notion.com/mcp").unwrap();
        assert_eq!(
            well_known_url(&base, true),
            "https://mcp.notion.com/.well-known/oauth-protected-resource"
        );
        assert_eq!(
            well_known_url(&base, false),
            "https://mcp.notion.com/.well-known/oauth-authorization-server"
        );
    }
}

//! Live MCP sessions — a minimal but real MCP client.
//!
//! Supported transports (auto-detected from `connector.config`):
//! - `stdio`: spawn `command` + `args`, newline-delimited JSON-RPC 2.0
//!   on stdin/stdout (the MCP stdio transport).
//! - `http` / `streamable-http`: JSON-RPC POST to `url`, responses may be
//!   `application/json` or `text/event-stream`.
//! - `sse`: legacy HTTP+SSE transport — a GET event-stream carries
//!   server→client messages; the client POSTs JSON-RPC to the `endpoint`
//!   event URI for client→server messages.
//!
//! Config shapes accepted (all common conventions):
//! ```json
//! {"transport":"stdio","command":"npx","args":["-y","server-pkg"],"env":{...},"cwd":"..."}
//! {"command":"npx","args":[...]}                       // stdio implied
//! {"transport":"http","url":"https://...","headers":{"Authorization":"..."}}
//! {"transport":"sse","url":"https://...","token":"..."}
//! {"url":"https://..."}                                  // http implied
//! ```

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{oneshot, Mutex as AsyncMutex};

use crate::core::{LlamaClient, McpConnector, ToolDefinition};

use super::blender_bootstrap;
use super::rea_bootstrap;

const PROTOCOL_VERSION: &str = "2024-11-05";
const RPC_TIMEOUT: Duration = Duration::from_secs(30);
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

// ------------------------------------------------------------------
// Public types
// ------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize)]
pub struct McpToolInfo {
    pub name: String,
    /// Name as exposed to the model: `mcp__<conn>__<tool>`.
    pub qualified: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct McpSessionStatus {
    pub connector_id: String,
    /// "running" | "failed" | "auth_required" | "stopped"
    pub state: String,
    pub detail: Option<String>,
    pub server_name: Option<String>,
    pub server_version: Option<String>,
    pub tools: Vec<McpToolInfo>,
    /// Last handshake failed with 401/403 — OAuth authorization can fix it.
    pub needs_auth: bool,
}

// ------------------------------------------------------------------
// Transport internals
// ------------------------------------------------------------------

struct StdioTransport {
    child: AsyncMutex<Child>,
    stdin: AsyncMutex<tokio::process::ChildStdin>,
    /// Shared with the stdout reader task: id -> waiting caller.
    pending: Arc<AsyncMutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    next_id: AtomicU64,
}

struct HttpTransport {
    client: reqwest::Client,
    url: String,
    headers: Vec<(String, String)>,
    session_id: AsyncMutex<Option<String>>,
    /// Negotiated MCP protocol version — sent back as the
    /// `MCP-Protocol-Version` header on every post-initialize request
    /// (required by spec-compliant servers).
    protocol_version: AsyncMutex<Option<String>>,
    /// Connector id — used to attach OAuth bearer tokens when present.
    connector_id: String,
}

/// Legacy HTTP+SSE transport: a long-lived GET event-stream carries
/// server→client JSON-RPC messages; client→server messages are POSTed to
/// the URI announced by the server's `endpoint` event.
struct SseTransport {
    client: reqwest::Client,
    url: String,
    headers: Vec<(String, String)>,
    /// Connector id — used to attach OAuth bearer tokens when present.
    connector_id: String,
    /// POST URI learned from the `endpoint` SSE event (may be relative).
    endpoint: AsyncMutex<Option<String>>,
    endpoint_notify: tokio::sync::Notify,
    pending: Arc<AsyncMutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    next_id: AtomicU64,
    closed: AtomicBool,
    shutdown: tokio::sync::Notify,
}

enum Transport {
    Stdio(StdioTransport),
    Http(HttpTransport),
    Sse(Arc<SseTransport>),
}

struct Session {
    connector: McpConnector,
    transport: Transport,
    /// Mutated by `refresh_session_tools` when a connector advertises
    /// tools lazily (e.g. REA hot/cold: discover_tools loads entries
    /// server-side and tools/list grows after the initial handshake).
    tools: AsyncMutex<Vec<McpToolInfo>>,
    server_name: Option<String>,
    server_version: Option<String>,
    error: Option<String>,
}

// ------------------------------------------------------------------
// Runtime singleton
// ------------------------------------------------------------------

pub struct McpRuntime {
    sessions: AsyncMutex<HashMap<String, Arc<Session>>>,
    /// sanitized connector id -> real connector id (for maybe_execute).
    name_map: Mutex<HashMap<String, String>>,
}

static RUNTIME: OnceLock<McpRuntime> = OnceLock::new();

pub fn global() -> &'static McpRuntime {
    RUNTIME.get_or_init(|| McpRuntime {
        sessions: AsyncMutex::new(HashMap::new()),
        name_map: Mutex::new(HashMap::new()),
    })
}

/// Live connector list shared by `McpManager` so the model-facing
/// meta-tools (search_mcp / describe_mcp / call_mcp_tool) can enumerate
/// installed connectors without access to AppState.
static CONNECTOR_SOURCE: OnceLock<Arc<AsyncMutex<Vec<McpConnector>>>> = OnceLock::new();

pub fn set_connector_source(source: Arc<AsyncMutex<Vec<McpConnector>>>) {
    let _ = CONNECTOR_SOURCE.set(source);
}

/// Installed connectors from the shared source; falls back to the
/// connectors of running sessions when the source was never registered.
pub async fn installed_connectors() -> Vec<McpConnector> {
    if let Some(src) = CONNECTOR_SOURCE.get() {
        return src.lock().await.clone();
    }
    global()
        .sessions
        .lock()
        .await
        .values()
        .map(|s| s.connector.clone())
        .collect()
}

// ------------------------------------------------------------------
// Connector-id sanitizing (model-facing namespace)
// ------------------------------------------------------------------

/// `core/my server` -> `core_my_server`. Returns None if the result is
/// empty (connector id unusable for tool names).
fn sanitize_conn(id: &str) -> Option<String> {
    let s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Qualified tool name: `mcp__<sanitized-conn>__<tool>`.
pub fn qualify(conn_san: &str, tool: &str) -> String {
    format!("mcp__{}__{}", conn_san, tool)
}

/// Reverse of `qualify` — returns (sanitized_conn, tool_name).
fn unqualify(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("mcp__")?;
    let (conn, tool) = rest.split_once("__")?;
    if conn.is_empty() || tool.is_empty() {
        return None;
    }
    Some((conn, tool))
}

/// Model-facing qualified name for a connector id + tool name.
pub fn qualified_name(connector_id: &str, tool: &str) -> String {
    match sanitize_conn(connector_id) {
        Some(san) => qualify(&san, tool),
        None => format!("mcp__{}__{}", connector_id, tool),
    }
}

// ------------------------------------------------------------------
// Config parsing
// ------------------------------------------------------------------

#[derive(Debug)]
enum ConnKind {
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
        cwd: Option<String>,
    },
    Http {
        url: String,
        headers: Vec<(String, String)>,
    },
    Sse {
        url: String,
        headers: Vec<(String, String)>,
    },
}

fn str_vec(v: Option<&Value>) -> Vec<String> {
    v.and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_config(connector: &McpConnector) -> Result<ConnKind> {
    let cfg = &connector.config;
    let transport = cfg
        .get("transport")
        .or_else(|| cfg.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();

    if transport == "sse" {
        let (url, headers) = parse_http_parts(connector)?;
        return Ok(ConnKind::Sse { url, headers });
    }

    let is_http = transport == "http"
        || transport == "streamable-http"
        || transport == "streamable_http"
        || (transport.is_empty() && cfg.get("url").is_some());

    if is_http {
        let (url, headers) = parse_http_parts(connector)?;
        return Ok(ConnKind::Http { url, headers });
    }

    let command = cfg
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            anyhow!(
                "MCP connector '{}' needs 'command' (stdio) or 'url' (http) in config",
                connector.id
            )
        })?
        .to_string();
    let args = str_vec(cfg.get("args"));
    let env = cfg
        .get("env")
        .and_then(|v| v.as_object())
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let cwd = cfg.get("cwd").and_then(|v| v.as_str()).map(|s| s.to_string());
    Ok(ConnKind::Stdio {
        command,
        args,
        env,
        cwd,
    })
}

/// Remote MCP endpoints must use HTTPS — credentials and tool payloads
/// travel over this channel. Plain HTTP is only tolerated for loopback
/// development servers (e.g. the Figma desktop app on 127.0.0.1).
pub fn ensure_secure_url(raw: &str) -> Result<()> {
    let url = reqwest::Url::parse(raw).context("Invalid MCP URL")?;
    match url.scheme() {
        "https" => Ok(()),
        "http" => {
            let host = url.host_str().unwrap_or("");
            let loopback = host == "localhost"
                || host.ends_with(".localhost")
                || host == "::1"
                || host.starts_with("127.");
            if loopback {
                Ok(())
            } else {
                bail!(
                    "MCP endpoint must use HTTPS — refusing plaintext HTTP to '{}'",
                    host
                )
            }
        }
        other => bail!("MCP endpoint must use HTTPS — unsupported scheme '{}'", other),
    }
}

/// Shared URL + headers extraction for HTTP-based transports (streamable
/// HTTP and legacy SSE). Accepts `headers` object, `token` (Bearer
/// shorthand) and `api_key`/`apiKey` aliases.
fn parse_http_parts(connector: &McpConnector) -> Result<(String, Vec<(String, String)>)> {
    let cfg = &connector.config;
    let url = cfg
        .get("url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("MCP connector '{}' has no 'url'", connector.id))?
        .to_string();
    ensure_secure_url(&url)?;
    let mut headers = Vec::new();
    if let Some(h) = cfg.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in h {
            if let Some(s) = v.as_str() {
                headers.push((k.clone(), s.to_string()));
            }
        }
    }
    // Bearer shorthand: {"token": "..."} or {"api_key": "..."} ->
    // Authorization: Bearer (unless an explicit Authorization header exists).
    let token = cfg
        .get("token")
        .or_else(|| cfg.get("api_key"))
        .or_else(|| cfg.get("apiKey"))
        .and_then(|v| v.as_str());
    if let Some(tok) = token {
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization")) {
            headers.push(("Authorization".into(), format!("Bearer {}", tok)));
        }
    }
    Ok((url, headers))
}

// ------------------------------------------------------------------
// JSON-RPC helpers
// ------------------------------------------------------------------

async fn rpc_call(transport: &Transport, method: &str, params: Value, timeout: Duration) -> Result<Value> {
    match transport {
        Transport::Stdio(t) => rpc_stdio(t, method, params, timeout).await,
        Transport::Http(t) => rpc_http(t, method, params, timeout).await,
        Transport::Sse(t) => rpc_sse(t, method, params, timeout).await,
    }
}

async fn rpc_notify(transport: &Transport, method: &str, params: Value) -> Result<()> {
    match transport {
        Transport::Stdio(t) => {
            let line = serde_json::to_string(&json!({
                "jsonrpc": "2.0", "method": method, "params": params,
            }))?;
            let mut stdin = t.stdin.lock().await;
            stdin
                .write_all(format!("{}\n", line).as_bytes())
                .await
                .context("Cannot write to MCP server stdin")?;
            stdin.flush().await.ok();
            Ok(())
        }
        Transport::Sse(t) => {
            let body = json!({"jsonrpc":"2.0","method":method,"params":params});
            sse_post(t, &body).await
        }
        Transport::Http(t) => {
            // Notifications over Streamable HTTP: POST without expecting
            // a JSON-RPC response body (202 Accepted typical).
            let body = json!({"jsonrpc":"2.0","method":method,"params":params});
            let mut req = t
                .client
                .post(&t.url)
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .json(&body);
            for (k, v) in &t.headers {
                req = req.header(k.as_str(), v.as_str());
            }
            // Same OAuth bearer logic as rpc_http — the notification
            // endpoint is auth-protected too (Canva 401s otherwise).
            if !has_authorization_header(&t.headers) {
                if let Some(tok) = crate::mcp::oauth::access_token(&t.connector_id).await {
                    req = req.header("authorization", format!("Bearer {}", tok));
                }
            }
            if let Some(sid) = t.session_id.lock().await.clone() {
                req = req.header("mcp-session-id", sid);
            }
            if let Some(pv) = t.protocol_version.lock().await.clone() {
                req = req.header("mcp-protocol-version", pv);
            }
            let resp = req.send().await.context("MCP HTTP notification failed")?;
            if !resp.status().is_success() {
                bail!("MCP HTTP notification returned {}", resp.status());
            }
            Ok(())
        }
    }
}

async fn rpc_stdio(
    t: &StdioTransport,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value> {
    let id = t.next_id.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    t.pending.lock().await.insert(id, tx);

    let line = serde_json::to_string(&json!({
        "jsonrpc": "2.0", "id": id, "method": method, "params": params,
    }))?;
    {
        let mut stdin = t.stdin.lock().await;
        stdin
            .write_all(format!("{}\n", line).as_bytes())
            .await
            .context("Cannot write to MCP server stdin")?;
        stdin.flush().await.ok();
    }

    let result = tokio::time::timeout(timeout, rx).await;
    t.pending.lock().await.remove(&id);
    match result {
        Ok(Ok(inner)) => inner,
        Ok(Err(_)) => bail!("MCP server closed the connection"),
        Err(_) => bail!("MCP request '{}' timed out after {:?}", method, timeout),
    }
}

/// Extract the JSON-RPC payload from an HTTP response that may be plain
/// JSON or an SSE stream (`data: {...}` lines).
async fn parse_http_response(resp: reqwest::Response) -> Result<Value> {
    let ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    if ctype.contains("text/event-stream") {
        let mut stream = resp.bytes_stream();
        use futures_util::StreamExt;
        let mut buf = String::new();
        // SSE events are separated by blank lines; collect `data:` payloads.
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.context("MCP SSE read failed")?;
            buf.push_str(&String::from_utf8_lossy(&chunk));
            // Try to parse complete events as they arrive.
            while let Some(pos) = buf.find("\n\n") {
                let event = buf[..pos].to_string();
                buf = buf[pos + 2..].to_string();
                for line in event.lines() {
                    if let Some(data) = line.strip_prefix("data:") {
                        let data = data.trim();
                        if data == "[DONE]" {
                            continue;
                        }
                        if let Ok(v) = serde_json::from_str::<Value>(data) {
                            if v.get("id").is_some() || v.get("result").is_some() || v.get("error").is_some() {
                                return Ok(v);
                            }
                        }
                    }
                }
            }
            if buf.len() > 8 * 1024 * 1024 {
                bail!("MCP SSE stream exceeded 8 MiB without a response");
            }
        }
        bail!("MCP SSE stream ended without a JSON-RPC response");
    }

    // Bound the body: a remote MCP endpoint could otherwise stream an
    // unbounded response into memory. 64 MiB is far beyond any legitimate
    // tools/list or tools/call payload.
    let text = crate::web::read_body_capped(resp, 64 * 1024 * 1024)
        .await
        .context("MCP HTTP body read failed")?;
    let v: Value = serde_json::from_str(&text).context("MCP HTTP response is not JSON")?;
    Ok(v)
}

async fn rpc_http(
    t: &HttpTransport,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value> {
    let id = 1u64; // HTTP is request/response — id correlation not needed.
    let body = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
    let mut req = t
        .client
        .post(&t.url)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .json(&body);
    for (k, v) in &t.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    // OAuth: attach a stored/refreshable bearer token unless the user
    // configured an explicit Authorization header.
    if !has_authorization_header(&t.headers) {
        if let Some(tok) = crate::mcp::oauth::access_token(&t.connector_id).await {
            req = req.header("authorization", format!("Bearer {}", tok));
        }
    }
    if let Some(sid) = t.session_id.lock().await.clone() {
        req = req.header("mcp-session-id", sid);
    }
    if let Some(pv) = t.protocol_version.lock().await.clone() {
        req = req.header("mcp-protocol-version", pv);
    }

    let fut = async {
        let resp = req.send().await.context("MCP HTTP request failed")?;
        // Capture session id from initialize (and any response).
        if let Some(sid) = resp
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
        {
            *t.session_id.lock().await = Some(sid.to_string());
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let text = crate::web::read_body_capped(resp, 256 * 1024)
                .await
                .unwrap_or_default();
            // Some providers are known to answer non-2xx statuses
            // (403/400) while still carrying a valid JSON-RPC payload in
            // the body — e.g. tools/list comes back as 403 + result. Try
            // to parse it before declaring a transport failure; a real
            // auth/transport error has no `result`/`error` member and
            // still bails below.
            if let Ok(msg) = serde_json::from_str::<Value>(&text) {
                if msg.get("result").is_some() || msg.get("error").is_some() {
                    if let Some(err) = msg.get("error") {
                        bail!(
                            "MCP error {}: {}",
                            err.get("code").and_then(|c| c.as_i64()).unwrap_or(-1),
                            err.get("message").and_then(|m| m.as_str()).unwrap_or("?")
                        );
                    }
                    return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
                }
            }
            bail!("MCP HTTP {} — {}", status, &text[..text.len().min(300)]);
        }
        let msg = parse_http_response(resp).await?;
        // Normalize to the JSON-RPC `result` payload (same contract as
        // the stdio path, where the reader already unwraps it).
        if let Some(err) = msg.get("error") {
            bail!(
                "MCP error {}: {}",
                err.get("code").and_then(|c| c.as_i64()).unwrap_or(-1),
                err.get("message").and_then(|m| m.as_str()).unwrap_or("?")
            );
        }
        Ok(msg.get("result").cloned().unwrap_or(Value::Null))
    };
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| anyhow!("MCP request '{}' timed out", method))?
}

// ------------------------------------------------------------------
// Legacy HTTP+SSE transport
// ------------------------------------------------------------------

impl SseTransport {
    fn new(
        client: reqwest::Client,
        url: String,
        headers: Vec<(String, String)>,
        connector_id: String,
    ) -> Self {
        Self {
            client,
            url,
            headers,
            connector_id,
            endpoint: AsyncMutex::new(None),
            endpoint_notify: tokio::sync::Notify::new(),
            pending: Arc::new(AsyncMutex::new(HashMap::new())),
            next_id: AtomicU64::new(1),
            closed: AtomicBool::new(false),
            shutdown: tokio::sync::Notify::new(),
        }
    }

    async fn authed(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let mut req = req;
        for (k, v) in &self.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        if !has_authorization_header(&self.headers) {
            if let Some(tok) = crate::mcp::oauth::access_token(&self.connector_id).await {
                req = req.header("authorization", format!("Bearer {}", tok));
            }
        }
        req
    }

    /// Open the GET event-stream in a background task; reconnects until
    /// `shutdown` is signalled.
    fn spawn_listener(self: &Arc<Self>) {
        let t = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                if t.closed.load(Ordering::Relaxed) {
                    return;
                }
                let _ = t.stream_once().await;
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {},
                    _ = t.shutdown.notified() => return,
                }
            }
        });
    }

    fn shutdown(&self) {
        self.closed.store(true, Ordering::Relaxed);
        // notify_one stores a permit, so the signal is not lost if the
        // listener is between select! polls (unlike notify_waiters).
        self.shutdown.notify_one();
    }

    /// Wait until the server has announced its message `endpoint`.
    async fn wait_endpoint(&self, dur: Duration) -> Result<()> {
        let start = std::time::Instant::now();
        loop {
            if self.endpoint.lock().await.is_some() {
                return Ok(());
            }
            if start.elapsed() >= dur {
                bail!("MCP SSE server did not announce an endpoint within {:?}", dur);
            }
            tokio::select! {
                _ = self.endpoint_notify.notified() => {},
                _ = tokio::time::sleep(Duration::from_millis(100)) => {},
            }
        }
    }

    /// One GET event-stream session. Returns when the server closes the
    /// stream or on shutdown — the caller decides whether to reconnect.
    async fn stream_once(&self) -> Result<()> {
        use futures_util::StreamExt;
        let req = self
            .authed(self.client.get(&self.url).header("accept", "text/event-stream"))
            .await;
        let resp = req.send().await.context("MCP SSE connect failed")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = crate::web::read_body_capped(resp, 256 * 1024)
                .await
                .unwrap_or_default();
            bail!("MCP SSE {} — {}", status, &text[..text.len().min(300)]);
        }
        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        loop {
            tokio::select! {
                chunk = stream.next() => {
                    match chunk {
                        Some(Ok(bytes)) => {
                            buf.push_str(&String::from_utf8_lossy(&bytes));
                            self.drain_events(&mut buf).await;
                            if buf.len() > 8 * 1024 * 1024 {
                                // No event boundary in 8 MiB — drop the buffer
                                // rather than grow without bound.
                                buf.clear();
                            }
                        }
                        Some(Err(e)) => bail!("MCP SSE stream error: {}", e),
                        None => return Ok(()),
                    }
                }
                _ = self.shutdown.notified() => return Ok(()),
            }
        }
    }

    /// Parse every complete SSE event (blank-line separated) in `buf`,
    /// dispatch `endpoint` and JSON-RPC `message` events.
    async fn drain_events(&self, buf: &mut String) {
        // SSE allows \r\n line endings; normalize once per drain.
        if buf.contains('\r') {
            *buf = buf.replace("\r\n", "\n");
        }
        // Offset scan + single drain: draining per event memmoved the whole
        // remaining buffer for every SSE event.
        let mut start = 0usize;
        while let Some(pos) = buf[start..].find("\n\n") {
            let abs = start + pos;
            let block: String = buf[start..abs].to_string();
            self.handle_event(&block).await;
            start = abs + 2;
        }
        buf.drain(..start);
    }

    async fn handle_event(&self, block: &str) {
        let mut event_type = String::new();
        let mut data = String::new();
        for line in block.lines() {
            if line.is_empty() || line.starts_with(':') {
                continue; // keepalive comment
            }
            if let Some(v) = line.strip_prefix("event:") {
                event_type = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("data:") {
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(v.trim_start());
            }
        }
        if data.is_empty() {
            return;
        }
        if event_type == "endpoint" {
            let uri = data.trim();
            // The endpoint may be relative to the SSE URL.
            let resolved = reqwest::Url::parse(&self.url)
                .ok()
                .and_then(|base| base.join(uri).ok())
                .map(|u| u.to_string())
                .unwrap_or_else(|| uri.to_string());
            *self.endpoint.lock().await = Some(resolved);
            self.endpoint_notify.notify_waiters();
            return;
        }
        if event_type != "message" && !data.trim_start().starts_with('{') {
            return;
        }
        let Ok(msg) = serde_json::from_str::<Value>(data.trim()) else {
            return;
        };
        // Responses carry an id; server-initiated notifications do not.
        let Some(id) = msg.get("id").and_then(|v| v.as_u64()) else {
            return;
        };
        if let Some(tx) = self.pending.lock().await.remove(&id) {
            let _ = tx.send(Ok(msg));
        }
    }
}

/// POST a JSON-RPC message to the SSE `endpoint` URI.
async fn sse_post(t: &Arc<SseTransport>, body: &Value) -> Result<()> {
    let endpoint = t
        .endpoint
        .lock()
        .await
        .clone()
        .ok_or_else(|| anyhow!("MCP SSE: server has not announced an endpoint yet"))?;
    let req = t
        .authed(
            t.client
                .post(&endpoint)
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .json(body),
        )
        .await;
    let resp = req.send().await.context("MCP SSE POST failed")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = crate::web::read_body_capped(resp, 256 * 1024)
            .await
            .unwrap_or_default();
        bail!("MCP SSE POST {} — {}", status, &text[..text.len().min(300)]);
    }
    Ok(())
}

async fn rpc_sse(
    t: &Arc<SseTransport>,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value> {
    let id = t.next_id.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    t.pending.lock().await.insert(id, tx);

    let body = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
    if let Err(e) = sse_post(t, &body).await {
        t.pending.lock().await.remove(&id);
        return Err(e);
    }

    let msg = match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(inner)) => inner?,
        Ok(Err(_)) => bail!("MCP SSE connection closed"),
        Err(_) => bail!("MCP request '{}' timed out after {:?}", method, timeout),
    };
    t.pending.lock().await.remove(&id);
    if let Some(err) = msg.get("error") {
        bail!(
            "MCP error {}: {}",
            err.get("code").and_then(|c| c.as_i64()).unwrap_or(-1),
            err.get("message").and_then(|m| m.as_str()).unwrap_or("?")
        );
    }
    Ok(msg.get("result").cloned().unwrap_or(Value::Null))
}

// ------------------------------------------------------------------
// Session lifecycle
// ------------------------------------------------------------------

/// True when the header list already contains an Authorization header
/// (case-insensitive) — explicit user config wins over OAuth tokens.
fn has_authorization_header(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("authorization"))
}

/// Connectors whose last handshake failed with an auth error (401/403).
/// Surfaced to the UI so it can offer an "Autoriser" (OAuth) button.
static AUTH_REQUIRED: OnceLock<AsyncMutex<HashSet<String>>> = OnceLock::new();

fn auth_required_set() -> &'static AsyncMutex<HashSet<String>> {
    AUTH_REQUIRED.get_or_init(|| AsyncMutex::new(HashSet::new()))
}

fn mark_auth_required(connector_id: &str) {
    if let Ok(mut set) = auth_required_set().try_lock() {
        set.insert(connector_id.to_string());
    }
}

pub fn connector_needs_auth(connector_id: &str) -> bool {
    auth_required_set()
        .try_lock()
        .map(|set| set.contains(connector_id))
        .unwrap_or(false)
}

/// Connectors whose start failed — surfaced to the UI so a broken
/// connector does not look "installed but dead" silently.
static CONNECTOR_ERRORS: OnceLock<AsyncMutex<HashMap<String, String>>> = OnceLock::new();

fn connector_errors() -> &'static AsyncMutex<HashMap<String, String>> {
    CONNECTOR_ERRORS.get_or_init(|| AsyncMutex::new(HashMap::new()))
}

/// Forget the recorded start error (connector removed or disabled).
pub async fn clear_connector_error(connector_id: &str) {
    connector_errors().lock().await.remove(connector_id);
}

fn is_auth_error(e: &anyhow::Error) -> bool {
    let s = e.to_string();
    s.contains("401") || s.contains("403") || s.contains("Unauthorized")
}

/// Start (or restart) a connector. Idempotent: a running session is
/// kept; `restart=true` forces a fresh process/connection. Records the
/// outcome so the UI can show real per-connector status.
pub async fn start(connector: &McpConnector, restart: bool) -> Result<()> {
    let result = start_inner(connector, restart).await;
    match &result {
        Ok(()) => {
            connector_errors().lock().await.remove(&connector.id);
        }
        Err(e) => {
            connector_errors()
                .lock()
                .await
                .insert(connector.id.clone(), format!("{e:#}"));
        }
    }
    result
}

async fn start_inner(connector: &McpConnector, restart: bool) -> Result<()> {
    let sessions = &global().sessions;
    if !restart {
        if let Some(s) = sessions.lock().await.get(&connector.id) {
            if s.error.is_none() {
                return Ok(());
            }
        }
    }
    stop(&connector.id).await;

    let mut kind = parse_config(connector)?;
    // Blender-bridge connectors need the addon server up before the MCP
    // handshake — provision uv/Blender automatically (no Python needed).
    if let ConnKind::Stdio {
        ref mut command,
        ref mut args,
        ref mut env,
        ..
    } = kind
    {
        if blender_bootstrap::wants_blender(connector) {
            // Resolve the uvx binary only — Blender itself is provisioned
            // lazily on the first tool call (execute_mcp_call), so the app
            // does not spawn Blender at startup.
            match blender_bootstrap::resolve_server_binary().await {
                Ok(uvx) => {
                    // Spawn via the resolved absolute path: the app's
                    // PATH may not contain a user-installed uvx.
                    *command = uvx.to_string_lossy().into_owned();
                }
                Err(e) => {
                    return Err(e)
                        .with_context(|| format!("Blender bootstrap failed for '{}'", connector.id));
                }
            }
        }
        // REA connector: the pack ships a "rea-runtime" marker; the real
        // spawn is `<provisioned node> <pkg>/scripts/rea.mjs mcp`. The
        // runtime (Node + rea-agents + deps, ~400 MB first time) is
        // provisioned by a background task — start fails fast here and
        // the task restarts this connector once ready.
        if rea_bootstrap::wants_rea(connector) {
            match rea_bootstrap::resolve_launch().await {
                Ok(launch) => {
                    *command = launch.command;
                    *args = launch.args;
                    // Bootstrap env (hot/cold catalog, Ghidra/JDK wiring)
                    // fills gaps only — connector config env wins.
                    for (k, v) in launch.env {
                        if !env.iter().any(|(ek, _)| ek == &k) {
                            env.push((k, v));
                        }
                    }
                    // Analysis backends (JDK+Ghidra) provision separately —
                    // kick when missing so deep binary tools get enabled
                    // without blocking this start.
                    if !rea_bootstrap::backends_ready() {
                        rea_bootstrap::kick_backends(connector);
                    }
                }
                Err(e) => {
                    rea_bootstrap::kick_provisioning(connector);
                    return Err(e).with_context(|| {
                        format!("REA bootstrap failed for '{}'", connector.id)
                    });
                }
            }
        }
    }
    let is_remote_kind = !matches!(kind, ConnKind::Stdio { .. });
    let transport = match kind {
        ConnKind::Stdio {
            command,
            args,
            env,
            cwd,
        } => Transport::Stdio(spawn_stdio(command, args, env, cwd).await?),
        ConnKind::Http { url, headers } => {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(150))
                .build()
                .context("Cannot build HTTP client")?;
            Transport::Http(HttpTransport {
                client,
                url,
                headers,
                session_id: AsyncMutex::new(None),
                protocol_version: AsyncMutex::new(None),
                connector_id: connector.id.clone(),
            })
        }
        ConnKind::Sse { url, headers } => {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(150))
                .build()
                .context("Cannot build HTTP client")?;
            let t = Arc::new(SseTransport::new(
                client,
                url,
                headers,
                connector.id.clone(),
            ));
            t.spawn_listener();
            // The server announces its POST endpoint via the SSE stream;
            // initialize cannot be sent before it arrives.
            t.wait_endpoint(Duration::from_secs(30))
                .await
                .context("MCP SSE endpoint handshake failed")?;
            Transport::Sse(t)
        }
    };

    // MCP handshake: initialize -> notifications/initialized -> tools/list.
    let init_params = json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": {"name": "auralyne", "version": env!("CARGO_PKG_VERSION")},
    });
    let init = match rpc_call(&transport, "initialize", init_params, RPC_TIMEOUT).await {
        Ok(v) => v,
        Err(e) => {
            if is_auth_error(&e) && is_remote_kind {
                mark_auth_required(&connector.id);
            }
            return Err(e).with_context(|| format!("MCP initialize failed for '{}'", connector.id));
        }
    };

    let server_info = init.get("serverInfo").cloned().unwrap_or(Value::Null);
    let server_name = server_info.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let server_version = server_info
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let negotiated = init
        .get("protocolVersion")
        .and_then(|v| v.as_str())
        .unwrap_or(PROTOCOL_VERSION)
        .to_string();
    // Echo the negotiated version on subsequent requests — the MCP spec
    // requires the `MCP-Protocol-Version` header after initialize.
    if let Transport::Http(t) = &transport {
        *t.protocol_version.lock().await = Some(negotiated.clone());
    }

    rpc_notify(&transport, "notifications/initialized", json!({})).await?;

    // Remote MCP servers can transiently fail
    // tools/list while warming up — retry briefly before giving up.
    let mut tools_resp = None;
    for attempt in 1..=3 {
        if attempt > 1 {
            tokio::time::sleep(Duration::from_millis(500 * attempt as u64)).await;
        }
        match rpc_call(&transport, "tools/list", json!({}), RPC_TIMEOUT).await {
            Ok(v) => {
                tools_resp = Some(v);
                break;
            }
            Err(e) => {
                crate::logging::log_info_backend(&format!(
                    "MCP connector '{}': tools/list attempt {}/3 failed: {:#}",
                    connector.id, attempt, e
                ));
                if attempt == 3 {
                    return Err(e).context("MCP tools/list failed");
                }
            }
        }
    }
    let tools = parse_tools_list(&tools_resp.unwrap(), connector);

    let session = Arc::new(Session {
        connector: connector.clone(),
        transport,
        tools: AsyncMutex::new(tools),
        server_name,
        server_version,
        error: None,
    });
    sessions.lock().await.insert(connector.id.clone(), session);
    auth_required_set().lock().await.remove(&connector.id);

    // Record sanitized->real mapping for maybe_execute.
    if let Some(san) = sanitize_conn(&connector.id) {
        global()
            .name_map
            .lock()
            .unwrap()
            .insert(san, connector.id.clone());
    }
    Ok(())
}

/// Stdio spawn + reader task (kept separate so the pending map can be
/// shared with the reader via Arc).
async fn spawn_stdio(
    command: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    cwd: Option<String>,
) -> Result<StdioTransport> {
    let build = |cmd_name: &str| -> Command {
        let mut c = Command::new(cmd_name);
        c.args(&args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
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

    let mut child = match build(&command).spawn() {
        Ok(c) => c,
        Err(e) => {
            #[cfg(windows)]
            {
                build(&format!("{}.cmd", command)).spawn().with_context(|| {
                    format!("Cannot spawn MCP server '{}': {} (also tried .cmd)", command, e)
                })?
            }
            #[cfg(not(windows))]
            {
                return Err(e).with_context(|| format!("Cannot spawn MCP server '{}'", command));
            }
        }
    };

    let stdin = child.stdin.take().ok_or_else(|| anyhow!("no stdin"))?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;

    let pending: Arc<AsyncMutex<HashMap<u64, oneshot::Sender<Result<Value>>>>> =
        Arc::new(AsyncMutex::new(HashMap::new()));

    // Reader task: parse newline-delimited JSON-RPC responses.
    {
        let pending = pending.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                    continue; // non-JSON noise on stdout — ignore
                };
                let Some(id) = msg.get("id").and_then(|v| v.as_u64()) else {
                    continue; // notification — nothing waits on it
                };
                let result = if let Some(err) = msg.get("error") {
                    Err(anyhow!(
                        "MCP error {}: {}",
                        err.get("code").and_then(|c| c.as_i64()).unwrap_or(-1),
                        err.get("message").and_then(|m| m.as_str()).unwrap_or("?")
                    ))
                } else {
                    Ok(msg.get("result").cloned().unwrap_or(Value::Null))
                };
                if let Some(tx) = pending.lock().await.remove(&id) {
                    let _ = tx.send(result);
                }
            }
            // EOF: fail every pending request.
            let mut map = pending.lock().await;
            for (_, tx) in map.drain() {
                let _ = tx.send(Err(anyhow!("MCP server closed stdout")));
            }
        });
    }

    Ok(StdioTransport {
        child: AsyncMutex::new(child),
        stdin: AsyncMutex::new(stdin),
        pending,
        next_id: AtomicU64::new(1),
    })
}

fn parse_tools_list(resp: &Value, connector: &McpConnector) -> Vec<McpToolInfo> {
    let Some(san) = sanitize_conn(&connector.id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = resp.get("tools").and_then(|t| t.as_array()) {
        for t in arr {
            let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            out.push(McpToolInfo {
                qualified: qualify(&san, name),
                name: name.to_string(),
                description: t
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                input_schema: t
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({"type":"object","properties":{}})),
            });
        }
    }
    out
}

/// Stop a session (kills the child process for stdio).
pub async fn stop(connector_id: &str) {
    if let Some(s) = global().sessions.lock().await.remove(connector_id) {
        match &s.transport {
            Transport::Stdio(t) => {
                let mut child = t.child.lock().await;
                let _ = child.kill().await;
            }
            Transport::Sse(t) => t.shutdown(),
            Transport::Http(_) => {}
        }
    }
    // Drop the reverse mapping entries pointing at this connector.
    let real = connector_id.to_string();
    global()
        .name_map
        .lock()
        .unwrap()
        .retain(|_, v| *v != real);
    clear_connector_error(connector_id).await;
    if let Ok(mut s) = auth_required_set().try_lock() {
        s.remove(connector_id);
    }
}

/// Stop every running session — used by factory reset so no MCP child
/// process (stdio servers, SSE listeners) outlives the wiped state.
pub async fn stop_all() {
    let ids: Vec<String> = global()
        .sessions
        .lock()
        .await
        .keys()
        .cloned()
        .collect();
    for id in ids {
        stop(&id).await;
    }
}

/// Remote connectors without credentials rely on OAuth — but a
/// "running" session only proves the handshake worked: some endpoints
/// list tools anonymously, so the session looks healthy
/// while every real call would 401. Report them as needing
/// authorization until a usable token exists.
async fn auth_pending(connector: &McpConnector) -> bool {
    let cfg = &connector.config;
    let transport = cfg
        .get("transport")
        .or_else(|| cfg.get("type"))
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
    if !remote {
        return false;
    }
    // Explicit credentials in config count as authenticated.
    let has_cred = ["token", "api_key", "apiKey"].iter().any(|k| {
        cfg.get(*k)
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
    }) || cfg
        .get("headers")
        .and_then(|v| v.as_object())
        .map(|o| o.keys().any(|k| k.eq_ignore_ascii_case("authorization")))
        .unwrap_or(false);
    if has_cred {
        return false;
    }
    // Loopback endpoints are local services — no OAuth expected.
    if let Ok(u) = reqwest::Url::parse(url) {
        if let Some(h) = u.host_str() {
            if h == "localhost"
                || h.ends_with(".localhost")
                || h == "::1"
                || h.starts_with("127.")
            {
                return false;
            }
        }
    }
    // A stored grant that covers the configured scopes = authenticated.
    if crate::mcp::oauth::has_tokens(&connector.id)
        && crate::mcp::oauth::access_token(&connector.id).await.is_some()
        && crate::mcp::oauth::token_scope_covers(connector)
    {
        return false;
    }
    true
}

/// Status of every known connector: running sessions + stopped ones
/// that have no session yet.
pub async fn statuses(connectors: &[McpConnector]) -> Vec<McpSessionStatus> {
    let sessions = global().sessions.lock().await;
    let errors = connector_errors().lock().await;
    let auth_needed: HashSet<String> = auth_required_set()
        .try_lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let mut pending = HashSet::new();
    for c in connectors {
        if auth_pending(c).await {
            pending.insert(c.id.clone());
        }
    }
    let mut out = Vec::with_capacity(connectors.len());
    for c in connectors {
        let needs_auth = auth_needed.contains(&c.id) || pending.contains(&c.id);
        match sessions.get(&c.id) {
            Some(s) => out.push(McpSessionStatus {
                connector_id: c.id.clone(),
                state: if s.error.is_none() { "running" } else { "failed" }.into(),
                detail: s.error.clone().or_else(|| errors.get(&c.id).cloned()),
                server_name: s.server_name.clone(),
                server_version: s.server_version.clone(),
                tools: s.tools.lock().await.clone(),
                needs_auth,
            }),
            None => {
                let err = errors.get(&c.id).cloned();
                out.push(McpSessionStatus {
                    connector_id: c.id.clone(),
                    state: if needs_auth {
                        "auth_required"
                    } else if err.is_some() {
                        "failed"
                    } else {
                        "stopped"
                    }
                    .into(),
                    detail: err,
                    server_name: None,
                    server_version: None,
                    tools: Vec::new(),
                    needs_auth,
                })
            }
        }
    }
    out
}

/// Tools of a running session (empty when stopped).
pub async fn session_tools(connector_id: &str) -> Vec<McpToolInfo> {
    let session = global()
        .sessions
        .lock()
        .await
        .get(connector_id)
        .cloned();
    match session {
        Some(s) => s.tools.lock().await.clone(),
        None => Vec::new(),
    }
}

/// Re-fetch `tools/list` for a running session and swap the cached tool
/// set. Connectors with lazy catalogs (REA hot/cold: `discover_tools`
/// loads entries server-side, then emits `tools/list_changed`) grow
/// their advertised list after the handshake — we refresh on demand
/// instead of subscribing to the notification.
pub async fn refresh_session_tools(connector_id: &str) -> Result<usize> {
    let session = {
        let sessions = global().sessions.lock().await;
        sessions
            .get(connector_id)
            .cloned()
            .ok_or_else(|| anyhow!("MCP connector '{}' is not running", connector_id))?
    };
    let resp = rpc_call(&session.transport, "tools/list", json!({}), RPC_TIMEOUT)
        .await
        .context("MCP tools/list refresh failed")?;
    let tools = parse_tools_list(&resp, &session.connector);
    let n = tools.len();
    *session.tools.lock().await = tools;
    Ok(n)
}

/// Call a tool on a running session. Returns the text content.
pub async fn call_tool(connector_id: &str, tool: &str, args: &Value) -> Result<String> {
    let session = {
        let sessions = global().sessions.lock().await;
        sessions
            .get(connector_id)
            .cloned()
            .ok_or_else(|| anyhow!("MCP connector '{}' is not running", connector_id))?
    };
    let resp = rpc_call(
        &session.transport,
        "tools/call",
        json!({"name": tool, "arguments": args}),
        CALL_TIMEOUT,
    )
    .await
    .with_context(|| format!("MCP tools/call '{}' failed", tool))?;

    // `resp` IS the JSON-RPC result payload already.
    if resp.get("isError").and_then(|v| v.as_bool()).unwrap_or(false) {
        // Echo the exact arguments sent: small models corrupt values when
        // copying them into JSON (e.g. "a@gmail://com") and then hallucinate
        // a *different* corrupted value when describing the failure. Giving
        // them ground truth lets them self-correct on the next iteration.
        let mut sent = serde_json::to_string(args).unwrap_or_else(|_| "?".into());
        if sent.len() > 600 {
            let mut end = 600;
            while !sent.is_char_boundary(end) {
                end -= 1;
            }
            sent.truncate(end);
            sent.push('…');
        }
        let mut err_detail = extract_text(&resp).unwrap_or_else(|| "?".into());
        if err_detail.len() > 8 * 1024 {
            let mut end = 8 * 1024;
            while !err_detail.is_char_boundary(end) {
                end -= 1;
            }
            err_detail.truncate(end);
            err_detail.push('…');
        }
        bail!(
            "MCP tool reported error: {} | Arguments you sent: {} — these are the EXACT values from your call; compare them character-by-character with the user's message and retry with the exact user-provided values.",
            err_detail,
            sent
        );
    }
    let mut text = extract_text(&resp).unwrap_or_else(|| {
        serde_json::to_string(&resp).unwrap_or_else(|_| "null".into())
    });
    // Tool results feed the model's context (which is orders of magnitude
    // smaller than any sane MCP payload) — cap the materialized string so
    // a runaway server cannot flood memory before truncate_tool_result runs.
    const MAX_TOOL_TEXT: usize = 2 * 1024 * 1024;
    if text.len() > MAX_TOOL_TEXT {
        let mut end = MAX_TOOL_TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n[… MCP tool result truncated at 2 MiB …]");
    }
    Ok(text)
}

/// Concatenate `content[].text` items of a tools/call result.
fn extract_text(result: &Value) -> Option<String> {
    let content = result.get("content")?.as_array()?;
    let mut parts = Vec::new();
    for item in content {
        if item.get("type").and_then(|t| t.as_str()) == Some("text") {
            if let Some(t) = item.get("text").and_then(|t| t.as_str()) {
                parts.push(t.to_string());
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n"))
    }
}

/// ToolExecutor hook: `mcp__<conn>__<tool>` -> tools/call.
/// Returns None when `tool_name` is not an MCP-qualified name.
/// Tool-name verbs that mutate external state — these always require an
/// explicit user approval through the shared approval flow (spec §8).
const SENSITIVE_MCP_VERBS: &[&str] = &[
    "create", "delete", "remove", "send", "post", "publish", "merge",
    "resolve", "close", "assign", "invite", "deploy", "execute", "run",
    "update", "edit", "write", "set", "drop", "truncate", "push", "move",
    "archive", "reply", "comment", "react", "star", "unstar", "approve",
    "reject", "cancel", "disable", "enable", "install", "upload",
];

fn is_sensitive_mcp_tool(tool: &str) -> bool {
    let lower = tool.to_lowercase();
    // Match the leading verb of the tool name (e.g. "create_issue",
    // "delete-repo", "issues.create" all reduce to their first segment).
    let head = lower
        .split(|c: char| c == '_' || c == '-' || c == '.' || c == ' ')
        .next()
        .unwrap_or("");
    if SENSITIVE_MCP_VERBS.contains(&head) {
        return true;
    }
    // Namespaced tools like "issues.create" / "repo.delete_issue": the
    // verb is the LAST dot-separated segment.
    if let Some(last) = tool.rsplit('.').next() {
        if last != tool {
            let l = last.to_lowercase();
            let lhead = l
                .split(|c: char| c == '_' || c == '-' || c == ' ')
                .next()
                .unwrap_or("");
            if SENSITIVE_MCP_VERBS.contains(&lhead) {
                return true;
            }
        }
    }
    // camelCase / PascalCase names like "createIssue" — verb prefix
    // followed by an uppercase letter in the ORIGINAL name.
    SENSITIVE_MCP_VERBS.iter().any(|v| {
        tool.len() > v.len()
            && tool[..v.len()].eq_ignore_ascii_case(v)
            && tool[v.len()..]
                .chars()
                .next()
                .map(|c| c.is_uppercase())
                .unwrap_or(false)
    })
}

pub async fn maybe_execute(tool_name: &str, args: &Value, conv_id: i64) -> Option<Result<String>> {
    let (san, tool) = unqualify(tool_name)?;
    let conn_id = {
        let map = global().name_map.lock().unwrap();
        map.get(san).cloned()
    }?;
    Some(execute_mcp_call(&conn_id, tool, tool_name, args, conv_id).await)
}

/// Shared approval gate + dispatch for MCP tool calls, used both by
/// direct `mcp__<conn>__<tool>` calls and by the `call_mcp_tool`
/// meta-tool. `display_name` is the qualified name shown to the user
/// in approval prompts.
pub async fn execute_mcp_call(
    connector_id: &str,
    tool: &str,
    display_name: &str,
    args: &Value,
    conv_id: i64,
) -> Result<String> {
    // Disabled connectors are unreachable even if a stale session lingers
    // (stop() normally removes it, but a failed stop must not leave a
    // callable surface behind).
    let connector = installed_connectors()
        .await
        .into_iter()
        .find(|c| c.id == connector_id);
    if let Some(conn) = &connector {
        if !conn.enabled {
            bail!("MCP connector '{}' is disabled", connector_id);
        }
    }
    // Blender-bridge connectors launch Blender lazily HERE — on the first
    // actual tool call — never at app startup. The probe is a single TCP
    // check when the addon is already up, so steady-state calls are cheap.
    if let Some(conn) = &connector {
        if blender_bootstrap::wants_blender(conn) {
            if let Err(e) = blender_bootstrap::ensure_blender_ready(conn).await {
                bail!("Blender is not ready for '{}': {e:#}", connector_id);
            }
        }
    }
    // Sensitive-operation gate: mutating verbs go through the same
    // approval UI as file mutations and shell commands. Bypass mode
    // auto-allows, like authorize_file_tool / authorize_command.
    let bypass = crate::permissions::PermissionStore::global()
        .get_mode()
        == crate::permissions::PermissionMode::Bypass;
    if is_sensitive_mcp_tool(tool) && !bypass {
        let preview = serde_json::to_string_pretty(args)
            .unwrap_or_else(|_| "{}".to_string());
        let preview = if preview.len() > 2000 {
            format!("{}…", &preview[..2000])
        } else {
            preview
        };
        let answer = crate::permissions::request_approval(
            crate::permissions::ApprovalRequest {
                request_id: uuid::Uuid::new_v4().simple().to_string(),
                command: display_name.to_string(),
                explanation: format!(
                    "L'outil MCP « {} » exécute une opération potentiellement sensible (création, suppression, envoi, résolution…).",
                    tool
                ),
                risk: "sensitive".to_string(),
                categories: vec!["mcp".to_string()],
                segments: vec![],
                conversation_id: conv_id,
                project_id: None,
                has_workspace: false,
                compound: false,
                preview: Some(preview),
            },
            Duration::from_secs(300),
        )
        .await;
        match answer {
            Some(a) if a.approved => {}
            _ => {
                return Err(anyhow!(
                    "MCP tool '{}' was not approved by the user",
                    display_name
                ))
            }
        }
    }
    validate_recipient_args(connector_id, args)?;
    call_tool(connector_id, tool, args).await
}

/// Best-effort validation of recipient fields (`to`, `cc`, `bcc`, …) before
/// dispatching to a mail-ish connector. Small models sometimes corrupt
/// addresses when copying them into JSON arguments (e.g. "a@gmail://com");
/// the remote server then rejects the call with a generic message and the
/// model hallucinates a *different* corrupted value in its reply. Echoing
/// the exact invalid values back gives the model ground truth to
/// self-correct on the next iteration.
fn validate_recipient_args(connector_id: &str, args: &Value) -> Result<()> {
    let cid = connector_id.to_lowercase();
    let mailish = ["mail", "outlook", "gmail", "smtp", "imap", "yahoo", "proton"]
        .iter()
        .any(|k| cid.contains(k));
    if !mailish {
        return Ok(());
    }
    let mut bad: Vec<String> = Vec::new();
    for key in ["to", "cc", "bcc", "recipients", "recipient", "emails"] {
        let Some(v) = args.get(key) else { continue };
        let values: Vec<&str> = match v {
            Value::String(s) => vec![s.as_str()],
            Value::Array(arr) => arr.iter().filter_map(|x| x.as_str()).collect(),
            _ => continue,
        };
        for val in values {
            let t = val.trim();
            // Only check values that were clearly meant to be email
            // addresses — a plain display name without '@' is left alone,
            // and "Name <a@b.com>" display form is left to the server.
            if !t.contains('@') || (t.contains('<') && t.contains('>')) {
                continue;
            }
            if !is_plausible_email(t) {
                bad.push(format!("{:?} (field '{}')", t, key));
            }
        }
    }
    if bad.is_empty() {
        return Ok(());
    }
    Err(anyhow!(
        "Invalid email address(es) in arguments: {}. These are the EXACT values you sent — they do NOT match what the user wrote. Re-read the user's message and copy the address character-by-character (no spaces, no extra characters like '/' or '\"'), then retry the tool call.",
        bad.join(", ")
    ))
}

fn is_plausible_email(s: &str) -> bool {
    if s.is_empty()
        || s.chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | '\\' | '"' | '\'' | '<' | '>'))
    {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && !domain.contains('@') && domain.contains('.')
}

/// All model-facing tool definitions from running sessions.
pub async fn tool_definitions() -> Vec<ToolDefinition> {
    let sessions = global().sessions.lock().await;
    let mut defs = Vec::new();
    for s in sessions.values() {
        let tools = s.tools.lock().await;
        for t in tools.iter() {
            let description = if t.description.is_empty() {
                format!("MCP tool '{}' from {}", t.name, s.connector.name)
            } else {
                format!("[{}] {}", s.connector.name, t.description)
            };
            defs.push(ToolDefinition {
                name: t.qualified.clone(),
                description,
                parameters: t.input_schema.clone(),
            });
        }
    }
    defs
}

static MCP_REGISTERED: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();

fn mcp_registered() -> &'static Mutex<std::collections::HashSet<String>> {
    MCP_REGISTERED.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

/// Register/unregister MCP tools on the model-facing registry — same
/// pattern as `plugins::tools::sync_registry`.
pub async fn sync_registry(llama: &Arc<tokio::sync::Mutex<LlamaClient>>) {
    // Compute defs BEFORE taking the std-mutex guard — holding a
    // std MutexGuard across .await makes the future !Send (Tauri
    // commands require Send futures).
    let defs = tool_definitions().await;
    {
        let sessions = global().sessions.lock().await;
        let mut per_session = Vec::new();
        for s in sessions.values() {
            let n = s.tools.lock().await.len();
            per_session.push(format!("{}={}tools", s.connector.id, n));
        }
        println!(
            "[MCP] sync_registry: {} sessions, {} tool defs | {}",
            sessions.len(),
            defs.len(),
            per_session.join(", ")
        );
    }
    let stale: Vec<String> = mcp_registered().lock().unwrap().drain().collect();
    let client = llama.lock().await;
    for name in &stale {
        client.remove_tool(name);
    }
    let existing: std::collections::HashSet<String> = client
        .get_tools()
        .iter()
        .map(|t| t.name.clone())
        .collect();
    {
        let mut reg = mcp_registered().lock().unwrap();
        for def in defs {
            if existing.contains(&def.name) {
                println!("[MCP] Skipping tool '{}': name already registered", def.name);
                continue;
            }
            client.register_tool(def.clone());
            reg.insert(def.name.clone());
        }
    }
}

/// Start every enabled connector, then sync the model-facing tool
/// registry. Called once at app startup. Failures are logged, never
/// fatal — a broken MCP server must not block the app.
pub async fn start_all_and_sync(
    connectors: Vec<McpConnector>,
    llama: &Arc<tokio::sync::Mutex<LlamaClient>>,
) {
    let enabled: Vec<McpConnector> = connectors.into_iter().filter(|c| c.enabled).collect();
    // Start connectors concurrently: sequential starts made boot take
    // ~15s with several remote MCP servers, since each initialize +
    // list_tools has its own network timeout. A per-connector cap keeps
    // one hung server from stalling the whole batch.
    const CONNECTOR_TIMEOUT: Duration = Duration::from_secs(60);
    let results = futures_util::future::join_all(enabled.iter().map(|c| async move {
        let id = c.id.clone();
        let result = match tokio::time::timeout(CONNECTOR_TIMEOUT, start(c, false)).await {
            Ok(r) => r,
            Err(_) => Err(anyhow!("connector start timed out after {}s", CONNECTOR_TIMEOUT.as_secs())),
        };
        (id, result)
    }))
    .await;
    for (id, result) in results {
        if let Err(e) = result {
            crate::logging::log_error_backend(&format!(
                "MCP connector '{}' failed to start: {:#}",
                id, e
            ));
        }
    }
    sync_registry(llama).await;
}

// ------------------------------------------------------------------
// Unit tests
// ------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_conn_replaces_invalid_chars() {
        assert_eq!(sanitize_conn("my conn!").as_deref(), Some("my_conn"));
        assert_eq!(sanitize_conn("github").as_deref(), Some("github"));
        assert_eq!(sanitize_conn("___").as_deref(), None);
        assert_eq!(sanitize_conn("").as_deref(), None);
    }

    #[test]
    fn qualify_unqualify_roundtrip() {
        let q = qualify("github", "create_issue");
        assert_eq!(q, "mcp__github__create_issue");
        assert_eq!(unqualify(&q), Some(("github", "create_issue")));
        assert_eq!(unqualify("filesystem_read"), None);
        assert_eq!(unqualify("mcp__onlyconn"), None);
    }

    #[test]
    fn sensitive_verbs_detected() {
        for t in [
            "create_issue",
            "delete_repo",
            "send_message",
            "resolve_issue",
            "createIssue",
            "issues.create",
            "update_task",
            "post_comment",
        ] {
            assert!(is_sensitive_mcp_tool(t), "expected sensitive: {}", t);
        }
    }

    #[test]
    fn read_only_verbs_not_sensitive() {
        for t in [
            "search_repositories",
            "get_issue",
            "list_commits",
            "browser_snapshot",
            "browser_click",
            "query_documentation",
            "settings_get", // "settings" is not the verb "set"
        ] {
            assert!(!is_sensitive_mcp_tool(t), "expected read-only: {}", t);
        }
    }

    #[test]
    fn has_authorization_header_case_insensitive() {
        assert!(has_authorization_header(&[(
            "Authorization".to_string(),
            "Bearer x".to_string()
        )]));
        assert!(has_authorization_header(&[(
            "AUTHORIZATION".to_string(),
            "x".to_string()
        )]));
        assert!(!has_authorization_header(&[(
            "x-api-key".to_string(),
            "k".to_string()
        )]));
        assert!(!has_authorization_header(&[]));
    }

    #[test]
    fn sse_event_parsing() {
        // Pure parsing of the SSE wire format used by drain_events:
        // blank-line separated blocks, `event:`/`data:` fields, comments.
        let block = "event: endpoint\ndata: /messages?session=abc\n\n";
        let mut event_type = String::new();
        let mut data = String::new();
        for line in block.lines() {
            if line.is_empty() || line.starts_with(':') {
                continue;
            }
            if let Some(v) = line.strip_prefix("event:") {
                event_type = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("data:") {
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(v.trim_start());
            }
        }
        assert_eq!(event_type, "endpoint");
        assert_eq!(data, "/messages?session=abc");
    }
}

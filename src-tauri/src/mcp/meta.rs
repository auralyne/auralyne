//! Model-facing MCP discovery tools: `search_mcp`, `describe_mcp` and
//! `call_mcp_tool`.
//!
//! Instead of injecting every `mcp__*` tool schema into each request
//! (thousands of prompt tokens per connector), the model discovers
//! connectors on demand, inspects their tool list, then calls tools
//! through the generic executor — which keeps the sensitive-operation
//! approval gate.

use std::collections::{HashMap, HashSet};

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::core::McpConnector;
use crate::mcp::runtime;

/// FR/EN synonym groups expanded before matching so "mail", "courriel"
/// or "email" all reach mail connectors, "cloud" reaches storage…
const SYNONYMS: &[(&str, &[&str])] = &[
    ("mail", &["mail", "gmail", "outlook", "email", "courriel", "messagerie"]),
    ("email", &["mail", "gmail", "outlook", "email", "courriel"]),
    ("courriel", &["mail", "gmail", "outlook", "email", "courriel"]),
    ("cloud", &["cloud", "drive", "dropbox", "onedrive", "stockage", "storage"]),
    ("fichier", &["file", "files", "drive", "dropbox", "onedrive", "document", "fichier"]),
    ("files", &["file", "files", "drive", "dropbox", "onedrive", "document"]),
    ("file", &["file", "files", "drive", "dropbox", "onedrive", "document"]),
    ("agenda", &["agenda", "calendar", "calendrier", "event", "evenement", "rdv"]),
    ("calendrier", &["agenda", "calendar", "calendrier", "event", "evenement"]),
    ("calendar", &["agenda", "calendar", "calendrier", "event", "evenement"]),
    ("message", &["message", "discord", "chat", "sms", "messaging"]),
    ("discord", &["discord", "message", "chat", "serveur"]),
    ("github", &["github", "git", "code", "repo", "developpe"]),
    ("git", &["github", "git", "code", "repo", "developpe"]),
    ("code", &["github", "git", "code", "docker", "postgres", "sqlite", "arduino", "figma", "developpe"]),
    ("dev", &["github", "git", "code", "docker", "postgres", "sqlite", "arduino", "figma", "developpe"]),
    ("developpe", &["github", "git", "code", "docker", "postgres", "sqlite", "arduino", "figma", "developpe"]),
    ("developpement", &["github", "git", "code", "docker", "postgres", "sqlite", "arduino", "figma", "developpe"]),
    ("base", &["postgres", "sqlite", "sql", "database", "donnees"]),
    ("sql", &["postgres", "sqlite", "sql", "database", "donnees"]),
    ("données", &["postgres", "sqlite", "sql", "database", "donnees"]),
    ("donnees", &["postgres", "sqlite", "sql", "database", "donnees"]),
    ("photo", &["photo", "image", "drive", "canva", "design"]),
    ("design", &["canva", "figma", "creative", "blender", "design"]),
    ("sante", &["health", "sommeil", "santé", "coeur", "heart"]),
    ("santé", &["health", "sommeil", "santé", "coeur", "heart"]),
    ("health", &["health", "sommeil", "santé", "coeur", "heart"]),
    ("note", &["obsidian", "notion", "note", "documentation"]),
    ("notes", &["obsidian", "notion", "note", "documentation"]),
    ("productiv", &["notion", "obsidian", "todo", "task", "google"]),
    ("google", &["gmail", "calendar", "gdrive", "drive", "google"]),
];

fn query_terms(query: &str) -> Vec<String> {
    let base: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(|s| s.to_string())
        .collect();
    let mut out = base.clone();
    for term in &base {
        for (key, group) in SYNONYMS {
            // A term "mailing" still reaches the "mail" group.
            if term == key || (term.len() >= 4 && term.contains(key)) || (key.len() >= 4 && key.contains(term.as_str())) {
                for s in *group {
                    if !out.iter().any(|t| t == s) {
                        out.push(s.to_string());
                    }
                }
            }
        }
    }
    out
}

struct Candidate {
    id: String,
    name: String,
    description: String,
    /// "connecté" | "installé" | "non installé" | "auth requis" | "erreur" | "désactivé"
    status: &'static str,
    tools_count: Option<usize>,
}

fn status_label(
    installed: bool,
    enabled: bool,
    state: Option<&str>,
    needs_auth: bool,
) -> &'static str {
    if !installed {
        return "non installé";
    }
    if !enabled {
        return "désactivé";
    }
    if needs_auth {
        return "auth requis";
    }
    match state {
        Some("running") => "connecté",
        Some("failed") => "erreur",
        _ => "installé",
    }
}

/// True when the connector talks to a remote server over http/sse —
/// it needs internet. Stdio connectors spawn a local process (REA,
/// Blender…) and loopback http endpoints (Figma desktop, local
/// servers on 127.0.0.1) stay usable offline.
fn connector_is_remote(c: &McpConnector) -> bool {
    let cfg = &c.config;
    let transport = cfg
        .get("transport")
        .or_else(|| cfg.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let remote_transport = matches!(
        transport.as_str(),
        "http" | "https" | "sse" | "streamable-http" | "streamable_http"
    );
    let has_url = cfg.get("url").is_some();
    if !remote_transport && !(transport.is_empty() && has_url) {
        return false;
    }
    // A url on a loopback host is a local server, not the internet.
    if let Some(url) = cfg.get("url").and_then(|v| v.as_str()) {
        if let Ok(u) = reqwest::Url::parse(url) {
            let host = u.host_str().unwrap_or("");
            if host == "localhost"
                || host.ends_with(".localhost")
                || host == "::1"
                || host.starts_with("127.")
            {
                return false;
            }
        }
    }
    true
}

/// Remote connectors are hidden while the device is offline — the model
/// must not discover or call services that cannot answer.
fn visible_offline(c: &McpConnector) -> bool {
    crate::net::is_online() || !connector_is_remote(c)
}

/// Resolve succeeded but the connector needs internet while the device
/// is offline: fail with an actionable message instead of a network
/// timeout the model cannot interpret.
fn guard_online(c: McpConnector) -> Result<McpConnector> {
    if !visible_offline(&c) {
        bail!(
            "MCP connector '{}' is a remote (internet) service and this device is currently OFFLINE. Local connectors still work — try search_mcp for stdio connectors like REA or Blender.",
            c.id
        );
    }
    Ok(c)
}

async fn candidates() -> Vec<Candidate> {
    let connectors = runtime::installed_connectors().await;
    let statuses = runtime::statuses(&connectors).await;
    let by_id: HashMap<String, &runtime::McpSessionStatus> =
        statuses.iter().map(|s| (s.connector_id.clone(), s)).collect();

    let mut out: Vec<Candidate> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for c in &connectors {
        seen.insert(c.id.clone());
        if !visible_offline(c) {
            continue;
        }
        let st = by_id.get(&c.id);
        out.push(Candidate {
            id: c.id.clone(),
            name: if c.name.is_empty() { c.id.clone() } else { c.name.clone() },
            description: c.description.clone(),
            status: status_label(
                true,
                c.enabled,
                st.map(|s| s.state.as_str()),
                st.map(|s| s.needs_auth).unwrap_or(false),
            ),
            tools_count: st.map(|s| s.tools.len()),
        });
    }

    // Catalog entries not installed yet — the model can tell the user
    // what exists and what to install from Extensions.
    for (id, name, description) in crate::plugins::catalog::local_mcp_entries() {
        if seen.contains(&id) {
            continue;
        }
        seen.insert(id.clone());
        out.push(Candidate {
            id,
            name,
            description,
            status: "non installé",
            tools_count: None,
        });
    }
    out
}

fn relevance(candidate: &Candidate, query: &str, terms: &[String]) -> u32 {
    let q = query.trim().to_lowercase();
    let id = candidate.id.to_lowercase();
    let name = candidate.name.to_lowercase();
    if id == q {
        return 100;
    }
    if name == q {
        return 95;
    }
    if !q.is_empty() && (id.contains(&q) || name.contains(&q)) {
        return 85;
    }
    if terms.is_empty() {
        return 0;
    }
    let hay = format!(
        "{} {} {} {}",
        candidate.id, candidate.name, candidate.description, candidate.status
    )
    .to_lowercase();
    let hits = terms.iter().filter(|t| hay.contains(t.as_str())).count();
    if hits == 0 {
        return 0;
    }
    // Coverage ratio: all terms -> ~78, partial -> proportionally less.
    let base = 40 + (38.0 * hits as f64 / terms.len() as f64) as u32;
    // Prefer connectors that are actually usable right now.
    let bonus = match candidate.status {
        "connecté" => 6,
        "installé" => 3,
        _ => 0,
    };
    (base + bonus).min(84)
}

fn match_label(score: u32) -> &'static str {
    match score {
        90.. => "exact",
        75.. => "fort",
        50.. => "moyen",
        25.. => "faible",
        _ => "aucun",
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

/// `search_mcp` — list or search MCP connectors with relevance scoring.
pub async fn search(query: Option<&str>, limit: Option<usize>) -> Value {
    let query = query.unwrap_or("").trim();
    let list_all = query.is_empty() || query.eq_ignore_ascii_case("all") || query == "*";
    let terms = if list_all { Vec::new() } else { query_terms(query) };
    let cap = limit.unwrap_or(10).clamp(1, 25);

    let mut scored: Vec<(u32, Candidate)> = candidates()
        .await
        .into_iter()
        .map(|c| {
            let score = if list_all { 0 } else { relevance(&c, query, &terms) };
            (score, c)
        })
        .filter(|(score, _)| list_all || *score > 0)
        .collect();

    // Sort: relevance desc, then usable-first, then name.
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| status_rank(&b.1.status).cmp(&status_rank(&a.1.status)))
            .then_with(|| a.1.name.cmp(&b.1.name))
    });

    let total = scored.len();
    let results: Vec<Value> = scored
        .iter()
        .take(cap)
        .map(|(score, c)| {
            json!({
                "id": c.id,
                "name": c.name,
                "description": truncate(&c.description, 160),
                "status": c.status,
                "tools": c.tools_count,
                "relevance": if list_all { Value::Null } else { json!(score) },
                "match": if list_all { Value::Null } else { json!(match_label(*score)) },
            })
        })
        .collect();

    let mut out = json!({
        "query": query,
        "mode": if list_all { "all" } else { "search" },
        "count": results.len(),
        "total_matches": total,
        "results": results,
    });

    if !list_all && !scored.is_empty() {
        let best = scored[0].0;
        if best < 75 {
            // Margin of error: surface the runner-ups so the model can
            // pick the right connector instead of silently missing it.
            let alternatives: Vec<Value> = scored
                .iter()
                .skip(1)
                .take(3)
                .map(|(s, c)| json!({"id": c.id, "name": c.name, "relevance": s, "match": match_label(*s)}))
                .collect();
            out["note"] = json!(format!(
                "Aucun résultat à haute confiance (meilleur score: {}/100, '{}'). Alternatives possibles: {}. Vérifie le nom exact ou reformule (ex: 'mail', 'cloud', 'agenda').",
                best,
                scored[0].1.name,
                alternatives
                    .iter()
                    .map(|a| format!("{} ({})", a["name"].as_str().unwrap_or(""), a["id"].as_str().unwrap_or("")))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        } else {
            out["note"] = json!(format!(
                "Meilleur résultat: '{}' (id='{}', score {}/100). Utilise describe_mcp pour voir ses outils, puis call_mcp_tool pour les exécuter.",
                scored[0].1.name, scored[0].1.id, best
            ));
        }
    } else if list_all {
        out["note"] = json!("Tous les connecteurs MCP connus. 'status=non installé' = disponible dans le catalogue, à installer depuis Extensions. Utilise describe_mcp puis call_mcp_tool.");
    }
    out
}

fn status_rank(status: &str) -> u8 {
    match status {
        "connecté" => 0,
        "installé" => 1,
        "auth requis" => 2,
        "erreur" => 3,
        "désactivé" => 4,
        _ => 5,
    }
}

/// Resolve a connector by id or name (exact, then prefix, then unique
/// substring). Returns an error listing candidates when ambiguous.
async fn resolve_connector(query: &str) -> Result<McpConnector> {
    let connectors = runtime::installed_connectors().await;
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        bail!("Missing connector id or name");
    }
    let find = |pred: &dyn Fn(&McpConnector) -> bool| -> Option<McpConnector> {
        let mut it = connectors.iter().filter(|c| pred(c));
        match (it.next(), it.next()) {
            (Some(c), None) => Some(c.clone()),
            _ => None,
        }
    };
    if let Some(c) = find(&|c| c.id.to_lowercase() == q) {
        return guard_online(c);
    }
    if let Some(c) = find(&|c| c.name.to_lowercase() == q) {
        return guard_online(c);
    }
    if let Some(c) = find(&|c| c.id.to_lowercase().starts_with(&q) || c.name.to_lowercase().starts_with(&q)) {
        return guard_online(c);
    }
    if let Some(c) = find(&|c| c.id.to_lowercase().contains(&q) || c.name.to_lowercase().contains(&q)) {
        return guard_online(c);
    }
    let names: Vec<String> = connectors
        .iter()
        .map(|c| format!("{} ({})", c.name, c.id))
        .collect();
    bail!(
        "No MCP connector matching '{}'. Installed connectors: {}",
        query,
        if names.is_empty() { "none".to_string() } else { names.join(", ") }
    )
}

/// Strip `description`/`$schema`/`title` fields recursively — tool
/// input schemas from remote MCPs are verbose; the model needs the
/// structure (types, required, properties), not the prose.
fn compact_schema(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, val) in map {
                if matches!(k.as_str(), "description" | "$schema" | "title") {
                    continue;
                }
                out.insert(k.clone(), compact_schema(val));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(compact_schema).collect()),
        other => other.clone(),
    }
}

/// One-level schema: `{type, required, properties:{name:{type,enum?,items?}}}`.
/// Keeps calls formable for the vast majority of tools while dropping
/// nested objects, $defs and prose — the fallback before dropping
/// parameters entirely.
fn lite_schema(v: &Value) -> Value {
    let prop = |pv: &Value| -> Value {
        let mut o = serde_json::Map::new();
        if let Some(t) = pv.get("type") {
            o.insert("type".into(), t.clone());
        }
        if let Some(items) = pv.get("items") {
            if let Some(it) = items.get("type") {
                o.insert("items".into(), json!({"type": it}));
            }
        }
        if let Some(e) = pv.get("enum").and_then(|e| e.as_array()) {
            if e.len() <= 12 {
                o.insert("enum".into(), Value::Array(e.clone()));
            }
        }
        if o.is_empty() {
            json!({"type": "object"})
        } else {
            Value::Object(o)
        }
    };
    match v {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            if let Some(t) = map.get("type") {
                out.insert("type".into(), t.clone());
            }
            if let Some(r) = map.get("required") {
                out.insert("required".into(), r.clone());
            }
            if let Some(props) = map.get("properties").and_then(|p| p.as_object()) {
                let mut p = serde_json::Map::new();
                for (k, pv) in props {
                    p.insert(k.clone(), prop(pv));
                }
                out.insert("properties".into(), Value::Object(p));
            }
            Value::Object(out)
        }
        _ => json!({"type": "object"}),
    }
}

fn connector_status_json(conn: &McpConnector, st: Option<&runtime::McpSessionStatus>) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("id".into(), json!(conn.id));
    obj.insert(
        "name".into(),
        json!(if conn.name.is_empty() { conn.id.clone() } else { conn.name.clone() }),
    );
    obj.insert("description".into(), json!(conn.description));
    obj.insert("enabled".into(), json!(conn.enabled));
    if let Some(s) = st {
        obj.insert("status".into(), json!(s.state));
        if let Some(sn) = &s.server_name {
            obj.insert("server_name".into(), json!(sn));
        }
        if let Some(sv) = &s.server_version {
            obj.insert("server_version".into(), json!(sv));
        }
    }
    Value::Object(obj)
}

/// Models sometimes emit tool names with stray newlines or spaces
/// inside (`execute\nblender_code`, `execute blender code`) — compare
/// alphanumeric-only lowercase forms so every mangled variant resolves
/// to `execute_blender_code`.
fn norm_tool_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// `describe_mcp` — full tool list (or a single tool's full schema)
/// for one connector.
pub async fn describe(connector_query: &str, tool_query: Option<&str>) -> Result<Value> {
    let conn = resolve_connector(connector_query).await?;
    if !conn.enabled {
        bail!(
            "MCP connector '{}' is disabled. The user can re-enable it from the Tools sheet or the Extensions panel.",
            conn.id
        );
    }
    let tools = runtime::session_tools(&conn.id).await;
    if tools.is_empty() {
        let statuses = runtime::statuses(&[conn.clone()]).await;
        let st = statuses.first();
        let state = st.map(|s| s.state.as_str()).unwrap_or("stopped");
        let detail = st.and_then(|s| s.detail.clone());
        bail!(
            "MCP connector '{}' is installed but not connected (state: {}{}). Ask the user to connect it from the Extensions panel, then retry.",
            conn.id,
            state,
            detail.map(|d| format!(" — {}", d)).unwrap_or_default()
        );
    }

    let statuses = runtime::statuses(&[conn.clone()]).await;
    let st = statuses.first();
    let header = connector_status_json(&conn, st);

    // Single-tool mode: return the FULL input schema — the escape
    // hatch when the compact list was truncated for size.
    if let Some(tq) = tool_query.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let tl = tq.to_lowercase();
        let nq = norm_tool_name(tq);
        let found = tools
            .iter()
            .find(|t| t.name == tq)
            .or_else(|| tools.iter().find(|t| t.name.eq_ignore_ascii_case(tq)))
            .or_else(|| {
                let mut it = tools.iter().filter(|t| t.name.to_lowercase().contains(&tl));
                match (it.next(), it.next()) {
                    (Some(t), None) => Some(t),
                    _ => None,
                }
            })
            .or_else(|| {
                if nq.is_empty() {
                    return None;
                }
                tools.iter().find(|t| norm_tool_name(&t.name) == nq)
            })
            .ok_or_else(|| {
                let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
                anyhow::anyhow!(
                    "Tool '{}' not found in connector '{}'. Available tools: {}",
                    tq,
                    conn.id,
                    names.join(", ")
                )
            })?;
        let mut single = json!({
            "connector": header,
            "tool": {
                "name": found.name,
                "qualified": found.qualified,
                "description": found.description,
                "parameters": found.input_schema,
            },
        });
        if crate::mcp::blender_bootstrap::wants_blender(&conn) {
            single["bpy_rules"] = json!(crate::mcp::blender_repair::BPY_RULES);
        }
        return Ok(single);
    }

    let mut entries: Vec<Value> = tools
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "qualified": t.qualified,
                "description": truncate(&t.description, 300),
                "parameters": compact_schema(&t.input_schema),
            })
        })
        .collect();

    // Size guard: remote schemas can still be huge after compaction.
    // Tier 1 (>14k chars ≈ 3.5k tokens): one-level lite schemas (types
    // only, no $defs/nesting). Tier 2 (>30k chars): drop parameters
    // entirely and tell the model to re-run with `tool` for the full
    // schema. Thresholds stay well under a small context window — a
    // describe result must never eat half the prompt.
    let mut note: Option<String> = None;
    let size_of = |entries: &[Value]| {
        serde_json::to_string(&json!({ "connector": header, "tools": entries }))
            .map(|s| s.len())
            .unwrap_or(0)
    };
    if size_of(&entries) > 14_000 {
        for e in entries.iter_mut() {
            if let Some(t) = e.get("parameters").cloned() {
                if let Some(obj) = e.as_object_mut() {
                    obj.insert("parameters".into(), lite_schema(&t));
                }
            }
        }
        note = Some(
            "Parameter schemas are lite (types only, no nested objects). For exact parameters of one tool, re-run describe_mcp with tool='<name>'."
                .to_string(),
        );
    }
    if size_of(&entries) > 30_000 {
        for e in entries.iter_mut() {
            if let Some(obj) = e.as_object_mut() {
                obj.insert("parameters".into(), json!({"type":"object"}));
            }
        }
        note = Some(
            "Parameter schemas were omitted for size. Re-run describe_mcp with tool='<name>' to get the full input schema of the tool you need."
                .to_string(),
        );
    }

    let mut out = json!({
        "connector": header,
        "tools_count": entries.len(),
        "tools": entries,
        "usage": "Call a tool with call_mcp_tool {connector: '<id>', tool: '<name>', arguments: {...}}",
    });
    if let Some(n) = note {
        out["note"] = json!(n);
    }
    // Blender-bridge connectors: ship the bpy cheat-sheet in the same
    // response that lists execute_blender_code — the model reads it
    // right before writing code, and it survives context compaction
    // (describe results are re-fetched, not summarized away).
    if crate::mcp::blender_bootstrap::wants_blender(&conn) {
        out["bpy_rules"] = json!(crate::mcp::blender_repair::BPY_RULES);
    }
    Ok(out)
}

/// `call_mcp_tool` — execute one tool on a connector. Goes through the
/// same sensitive-operation approval gate as direct `mcp__*` calls.
pub async fn call(
    connector_query: &str,
    tool_query: &str,
    arguments: &Value,
    conv_id: i64,
) -> Result<String> {
    let conn = resolve_connector(connector_query).await?;
    if !conn.enabled {
        bail!(
            "MCP connector '{}' is disabled. The user can re-enable it from the Tools sheet or the Extensions panel.",
            conn.id
        );
    }
    let tools = runtime::session_tools(&conn.id).await;
    if tools.is_empty() {
        bail!(
            "MCP connector '{}' is installed but not connected. Ask the user to connect it from the Extensions panel, then retry.",
            conn.id
        );
    }

    let tq = tool_query.trim();
    let tl = tq.to_lowercase();
    let nq = norm_tool_name(tq);
    fn find_tool<'a>(
        tools: &'a [runtime::McpToolInfo],
        tq: &str,
        tl: &str,
        nq: &str,
    ) -> Option<&'a runtime::McpToolInfo> {
        tools
            .iter()
            .find(|t| t.name == tq)
            .or_else(|| tools.iter().find(|t| t.name.eq_ignore_ascii_case(tq)))
            .or_else(|| {
                let mut it = tools.iter().filter(|t| t.name.to_lowercase().contains(tl));
                match (it.next(), it.next()) {
                    (Some(t), None) => Some(t),
                    _ => None,
                }
            })
            .or_else(|| {
                if nq.is_empty() {
                    return None;
                }
                tools.iter().find(|t| norm_tool_name(&t.name) == nq)
            })
    }
    let mut tools = runtime::session_tools(&conn.id).await;
    let mut found = find_tool(&tools, tq, &tl, &nq);
    if found.is_none() {
        // Lazy catalogs (e.g. REA hot/cold): the tool may have been loaded
        // server-side via discover_tools after the session handshake —
        // refresh tools/list once before giving up.
        if runtime::refresh_session_tools(&conn.id).await.is_ok() {
            tools = runtime::session_tools(&conn.id).await;
            found = find_tool(&tools, tq, &tl, &nq);
        }
    }
    let found = found.ok_or_else(|| {
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        anyhow::anyhow!(
            "Tool '{}' not found in connector '{}'. Available tools: {}",
            tq,
            conn.id,
            names.join(", ")
        )
    })?;

    let display = runtime::qualified_name(&conn.id, &found.name);
    runtime::execute_mcp_call(&conn.id, &found.name, &display, arguments, conv_id).await
}

/// Compact per-connector directory for the system prompt: one line per
/// installed connector (id, name, status, tool count, what it does) so
/// the model sees at a glance which external capabilities exist instead
/// of discovering them only after a search_mcp call — or worse, claiming
/// they don't exist. Read-only: statuses come from live sessions, no
/// connection is spawned.
pub async fn connector_directory() -> String {
    let connectors = runtime::installed_connectors().await;
    if connectors.is_empty() {
        return String::new();
    }
    let statuses = runtime::statuses(&connectors).await;
    let by_id: HashMap<String, &runtime::McpSessionStatus> =
        statuses.iter().map(|s| (s.connector_id.clone(), s)).collect();

    let mut out = String::from(
        "\n\n**CONNECTED SERVICES (MCP connectors installed on this machine)**\n\
         These capabilities ALREADY EXIST — never say you cannot do something \
         listed here; drive them with search_mcp → describe_mcp → call_mcp_tool. \
         Check this list BEFORE claiming a service is unavailable.\n",
    );
    let mut disabled_count = 0usize;
    let mut hidden_remote = 0usize;
    for c in &connectors {
        // Disabled connectors are not advertised: listing every installed
        // MCP used to tell the model a dozen services "already exist"
        // that the user never turned on. search_mcp still finds them
        // (status "désactivé") so the model can point the user to
        // Extensions when relevant.
        if !c.enabled {
            disabled_count += 1;
            continue;
        }
        // Offline: remote connectors are not advertised at all — they
        // cannot answer and the model must not try them.
        if !visible_offline(c) {
            hidden_remote += 1;
            continue;
        }
        let st = by_id.get(&c.id);
        let status = status_label(
            true,
            c.enabled,
            st.map(|s| s.state.as_str()),
            st.map(|s| s.needs_auth).unwrap_or(false),
        );
        let tools = st.map(|s| s.tools.len()).unwrap_or(0);
        let name = if c.name.is_empty() { c.id.as_str() } else { c.name.as_str() };
        let desc = truncate(c.description.trim(), 120);
        out.push_str(&format!(
            "- `{}` ({}) — {} — {} tool(s). {}\n",
            c.id, name, status, tools, desc
        ));
    }
    out.push_str(
        "Concrete examples: 'open my GitHub issues' → connector `github` → describe_mcp → \
         call_mcp_tool; 'create a 3D object' → `creative-blender` (read_skill \
         `blender-mcp` first); 'files in my cloud' → `dropbox`. Connector not \
         listed? It may exist in the catalog — search_mcp finds it.\n",
    );
    if disabled_count > 0 {
        out.push_str(&format!(
            "{} connector(s) are installed but DISABLED — not shown above. \
             search_mcp lists them; the user enables them from Extensions.\n",
            disabled_count
        ));
    }
    if hidden_remote > 0 {
        out.push_str(&format!(
            "{} remote connector(s) are hidden: this device is OFFLINE. \
             Web tools and remote MCPs are unavailable until connectivity \
             returns; the connectors listed above are local and still work.\n",
            hidden_remote
        ));
    }
    // Catalog connectors not installed yet: count only — the full list is
    // what search_mcp is for, and injecting hundreds of lines would drown
    // the prompt.
    let catalog_extra = crate::plugins::catalog::local_mcp_entries()
        .iter()
        .filter(|(id, _, _)| !connectors.iter().any(|c| &c.id == id))
        .count();
    if catalog_extra > 0 {
        out.push_str(&format!(
            "{} more connector(s) exist in the catalog but are NOT installed — \
             search_mcp lists them; the user installs them from Extensions.\n",
            catalog_extra
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::norm_tool_name;

    #[test]
    fn norm_tool_name_eats_mangled_names() {
        // Real failures observed in production logs.
        assert_eq!(norm_tool_name("execute\nblender_code\n"), "executeblendercode");
        assert_eq!(norm_tool_name("execute_blender_code"), "executeblendercode");
        assert_eq!(norm_tool_name("execute blender code"), "executeblendercode");
        assert_eq!(norm_tool_name("Execute_Blender_Code"), "executeblendercode");
        assert_eq!(norm_tool_name("get_scene_info"), "getsceneinfo");
        assert_eq!(norm_tool_name("  get\tscene\ninfo  "), "getsceneinfo");
        assert_eq!(norm_tool_name(""), "");
        assert_eq!(norm_tool_name("\n\n"), "");
    }
}

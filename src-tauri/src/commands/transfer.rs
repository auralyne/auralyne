// Conversation & workspace export/import.
//
// Export formats:
//   - json     : full-fidelity portable backup (round-trips through import)
//   - markdown : human-readable transcript (.md)
//   - html     : print-optimized document, opened in the browser so the
//                user can save it as PDF (format key "pdf" writes .html)
//
// Conversation import accepts the Auralyne JSON export plus ChatGPT
// (conversations.json with `mapping`) and Claude (`chat_messages`) exports.
// Workspace import accepts only the Auralyne JSON format produced by export.
// Projects and message attachments are machine-local paths and are therefore
// NOT portable — they are listed in the export metadata but skipped on import.

use crate::core::{AppState, ToolCall, ToolCallState};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::{api::dialog::FileDialogBuilder, State};

const EXPORT_FORMAT: &str = "auralyne-export";
const EXPORT_VERSION: u32 = 1;
/// Workspace file contents are embedded up to this size (per file).
const MAX_EMBED_FILE_BYTES: u64 = 25 * 1024 * 1024;

fn ts(dt: chrono::DateTime<Utc>) -> String {
    dt.to_rfc3339()
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn pick_export_path(default_name: String) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    FileDialogBuilder::new()
        .set_file_name(&default_name)
        .set_title("Export")
        .save_file(move |path| {
            let _ = tx.send(path);
        });
    rx.recv()
        .map_err(|e| e.to_string())?
        .map(|p| p.to_string_lossy().to_string())
        .map_or(Ok(None), |p| Ok(Some(p)))
}

#[tauri::command]
pub async fn pick_import_path() -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    FileDialogBuilder::new()
        .set_title("Import conversation (.json)")
        .add_filter("Conversation exports", &["json"])
        .pick_file(move |path| {
            let _ = tx.send(path);
        });
    rx.recv()
        .map_err(|e| e.to_string())?
        .map(|p| p.to_string_lossy().to_string())
        .map_or(Ok(None), |p| Ok(Some(p)))
}

// ---------------------------------------------------------------------------
// Export — data collection
// ---------------------------------------------------------------------------

fn tool_call_state_str(s: &ToolCallState) -> &'static str {
    match s {
        ToolCallState::Pending => "pending",
        ToolCallState::Running => "running",
        ToolCallState::Completed => "completed",
        ToolCallState::Failed => "failed",
    }
}

fn conversation_json(
    conv: &crate::core::Conversation,
    messages: &[crate::core::Message],
    tool_calls: &[ToolCall],
    attachments: &[crate::core::Attachment],
    workspace_name: Option<&str>,
) -> Value {
    json!({
        "title": conv.title,
        "model": conv.model,
        "tools_enabled": conv.tools_enabled,
        "workspace_name": workspace_name,
        "created_at": ts(conv.created_at),
        "updated_at": ts(conv.updated_at),
        "messages": messages.iter().map(|m| json!({
            "id": m.id,
            "role": m.role,
            "content": m.content,
            "tool_call_id": m.tool_call_id,
            "created_at": ts(m.created_at),
        })).collect::<Vec<_>>(),
        "tool_calls": tool_calls.iter().map(|tc| json!({
            "id": tc.id,
            "tool_name": tc.tool_name,
            "description": tc.description,
            "arguments": tc.arguments,
            "state": tool_call_state_str(&tc.state),
            "result": tc.result,
            "error": tc.error,
            "message_id": tc.message_id,
            "created_at": ts(tc.created_at),
            "completed_at": tc.completed_at.map(ts),
            "diff": tc.diff,
        })).collect::<Vec<_>>(),
        "attachments": attachments.iter().map(|a| json!({
            "original_name": a.original_name,
            "mime_type": a.mime_type,
            "extension": a.extension,
            "size_bytes": a.size_bytes,
            "sha256": a.sha256,
        })).collect::<Vec<_>>(),
    })
}

fn collect_conversation(
    state: &AppState,
    conv_id: i64,
) -> Result<(crate::core::Conversation, Value), String> {
    let db = state.db.as_ref();
    let conv = db
        .get_conversation(conv_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Conversation not found".to_string())?;
    let messages = db.get_messages(conv_id).map_err(|e| e.to_string())?;
    let tool_calls = db
        .get_tool_calls_for_conversation(conv_id)
        .map_err(|e| e.to_string())?;
    let attachments = db
        .get_attachments_for_conversation(conv_id)
        .map_err(|e| e.to_string())?;
    let ws_name = conv
        .workspace_id
        .and_then(|wid| db.get_workspace(wid).ok().flatten())
        .map(|w| w.name);
    let value = conversation_json(&conv, &messages, &tool_calls, &attachments, ws_name.as_deref());
    Ok((conv, value))
}

fn export_envelope(kind: &str, payload: Value) -> Value {
    json!({
        "format": EXPORT_FORMAT,
        "kind": kind,
        "version": EXPORT_VERSION,
        "exported_at": Utc::now().to_rfc3339(),
        "data": payload,
    })
}

// ---------------------------------------------------------------------------
// Renderers — markdown & html share the same message walk
// ---------------------------------------------------------------------------

fn tool_calls_by_message(tool_calls: &[ToolCall]) -> std::collections::HashMap<i64, Vec<&ToolCall>> {
    let mut map: std::collections::HashMap<i64, Vec<&ToolCall>> = Default::default();
    for tc in tool_calls {
        if let Some(mid) = tc.message_id {
            map.entry(mid).or_default().push(tc);
        }
    }
    map
}

fn fmt_duration(created: &str, completed: &Option<String>) -> String {
    let Ok(start) = chrono::DateTime::parse_from_rfc3339(created) else {
        return String::new();
    };
    let Some(end_s) = completed else { return String::new() };
    let Ok(end) = chrono::DateTime::parse_from_rfc3339(end_s) else {
        return String::new();
    };
    let secs = (end.with_timezone(&Utc) - start.with_timezone(&Utc)).num_milliseconds() as f64 / 1000.0;
    if secs >= 60.0 {
        format!(" ({:.1} min)", secs / 60.0)
    } else {
        format!(" ({:.1}s)", secs)
    }
}

fn tool_call_summary(tc: &ToolCall) -> String {
    let args = tc
        .arguments
        .as_ref()
        .map(|a| {
            let s = a.to_string();
            if s.chars().count() > 160 {
                format!("{}…", s.chars().take(160).collect::<String>())
            } else {
                s
            }
        })
        .unwrap_or_default();
    format!(
        "`{}` — {}{}{}",
        tc.tool_name,
        tool_call_state_str(&tc.state),
        fmt_duration(&ts(tc.created_at), &tc.completed_at.map(|d| d.to_rfc3339())),
        if args.is_empty() { String::new() } else { format!(" — {}", args) }
    )
}

fn render_markdown_conversation(
    conv: &crate::core::Conversation,
    messages: &[crate::core::Message],
    tool_calls: &[ToolCall],
    h1: &str,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("{} {}\n\n", h1, conv.title));
    out.push_str(&format!(
        "> Model: {} · Exported from Auralyne · {}\n\n",
        conv.model,
        conv.created_at.format("%Y-%m-%d %H:%M UTC")
    ));
    let by_msg = tool_calls_by_message(tool_calls);
    let role_h = if h1 == "#" { "##" } else { "###" };
    for m in messages {
        if m.role == "tool" {
            continue; // tool results are covered by the tool_calls section
        }
        let heading = match m.role.as_str() {
            "user" => "You",
            "assistant" => "Assistant",
            "system" => "System",
            other => other,
        };
        out.push_str(&format!("{} {}\n\n", role_h, heading));
        out.push_str(m.content.trim());
        out.push_str("\n\n");
        if let Some(tcs) = by_msg.get(&m.id) {
            if !tcs.is_empty() {
                out.push_str(&format!("<details><summary>{} tool call(s)</summary>\n\n", tcs.len()));
                for tc in tcs {
                    out.push_str(&format!("- {}\n", tool_call_summary(tc)));
                    if let Some(err) = &tc.error {
                        out.push_str(&format!("  - error: {}\n", err.replace('\n', " ")));
                    }
                }
                out.push_str("\n</details>\n\n");
            }
        }
    }
    out
}

fn render_html_conversation(
    conv: &crate::core::Conversation,
    messages: &[crate::core::Message],
    tool_calls: &[ToolCall],
    tag: &str,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "<section class=\"conv\"><{0}>{1}</{0}><p class=\"meta\">Model: {2} · {3} · Exported from Auralyne</p>",
        tag,
        escape_html(&conv.title),
        escape_html(&conv.model),
        conv.created_at.format("%Y-%m-%d %H:%M UTC")
    ));
    let by_msg = tool_calls_by_message(tool_calls);
    for m in messages {
        if m.role == "tool" {
            continue;
        }
        let cls = match m.role.as_str() {
            "user" => "user",
            "assistant" => "assistant",
            "system" => "system",
            _ => "other",
        };
        let label = match m.role.as_str() {
            "user" => "You",
            "assistant" => "Assistant",
            "system" => "System",
            other => other,
        };
        out.push_str(&format!(
            "<div class=\"msg {}\"><div class=\"who\">{}</div><div class=\"body\">{}</div>",
            cls,
            label,
            markdown_to_html(&m.content)
        ));
        if let Some(tcs) = by_msg.get(&m.id) {
            if !tcs.is_empty() {
                out.push_str(&format!("<details class=\"tools\"><summary>{} tool call(s)</summary><ul>", tcs.len()));
                for tc in tcs {
                    out.push_str(&format!(
                        "<li><code>{}</code> — {}{}</li>",
                        escape_html(&tc.tool_name),
                        tool_call_state_str(&tc.state),
                        fmt_duration(&ts(tc.created_at), &tc.completed_at.map(|d| d.to_rfc3339()))
                    ));
                }
                out.push_str("</ul></details>");
            }
        }
        out.push_str("</div>");
    }
    out.push_str("</section>");
    out
}

/// Minimal markdown → HTML for export documents: fenced code blocks,
/// inline code, bold/italic, headings, lists, links, paragraphs.
/// Content is escaped first, so this is XSS-safe.
fn markdown_to_html(md: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    let mut code_buf = String::new();
    let mut list_open = false;

    let close_list = |out: &mut String, list_open: &mut bool| {
        if *list_open {
            out.push_str("</ul>");
            *list_open = false;
        }
    };

    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            if in_code {
                out.push_str(&format!("<pre><code>{}</code></pre>", escape_html(code_buf.trim_end())));
                code_buf.clear();
                in_code = false;
            } else {
                close_list(&mut out, &mut list_open);
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            close_list(&mut out, &mut list_open);
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("### ") {
            close_list(&mut out, &mut list_open);
            out.push_str(&format!("<h4>{}</h4>", inline_md(h)));
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            close_list(&mut out, &mut list_open);
            out.push_str(&format!("<h3>{}</h3>", inline_md(h)));
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            close_list(&mut out, &mut list_open);
            out.push_str(&format!("<h3>{}</h3>", inline_md(h)));
        } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            if !list_open {
                out.push_str("<ul>");
                list_open = true;
            }
            out.push_str(&format!("<li>{}</li>", inline_md(trimmed[2..].trim())));
        } else if trimmed.starts_with("> ") {
            close_list(&mut out, &mut list_open);
            out.push_str(&format!("<blockquote>{}</blockquote>", inline_md(trimmed[2..].trim())));
        } else {
            close_list(&mut out, &mut list_open);
            out.push_str(&format!("<p>{}</p>", inline_md(trimmed)));
        }
    }
    if in_code {
        out.push_str(&format!("<pre><code>{}</code></pre>", escape_html(code_buf.trim_end())));
    }
    close_list(&mut out, &mut list_open);
    out
}

/// Toggle `open`/`close` tags at every `delim` occurrence.
fn apply_delim_pairs(s: &str, delim: &str, open: &str, close: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    let mut inside = false;
    while let Some(pos) = rest.find(delim) {
        out.push_str(&rest[..pos]);
        out.push_str(if inside { close } else { open });
        inside = !inside;
        rest = &rest[pos + delim.len()..];
    }
    out.push_str(rest);
    if inside {
        out.push_str(close);
    }
    out
}

fn inline_md(s: &str) -> String {
    let mut out = escape_html(s);
    // inline code
    let mut res = String::new();
    let mut rest = out.as_str();
    while let Some(pos) = rest.find('`') {
        res.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        match after.find('`') {
            Some(end) => {
                res.push_str(&format!("<code>{}</code>", &after[..end]));
                rest = &after[end + 1..];
            }
            None => {
                res.push('`');
                rest = after;
            }
        }
    }
    res.push_str(rest);
    out = res;
    out = apply_delim_pairs(&out, "**", "<strong>", "</strong>");
    out = apply_delim_pairs(&out, "*", "<em>", "</em>");
    // links [text](url) — urls already escaped; keep it conservative
    let mut final_out = String::new();
    let mut r = out.as_str();
    while let Some(lb) = r.find('[') {
        final_out.push_str(&r[..lb]);
        let after_lb = &r[lb + 1..];
        match after_lb.find("](") {
            Some(mid) => {
                let text = &after_lb[..mid];
                let after_paren = &after_lb[mid + 2..];
                match after_paren.find(')') {
                    Some(end) => {
                        let url = &after_paren[..end];
                        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
                            final_out.push_str(&format!("<a href=\"{}\">{}</a>", url, text));
                        } else {
                            final_out.push_str(&format!("[{}]({})", text, url));
                        }
                        r = &after_paren[end + 1..];
                    }
                    None => {
                        final_out.push_str(&r[lb..]);
                        r = "";
                        break;
                    }
                }
            }
            None => {
                final_out.push_str(&r[lb..]);
                r = "";
                break;
            }
        }
    }
    final_out.push_str(r);
    final_out
}

fn html_document(title: &str, body: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8">
<title>{}</title>
<style>
  @page {{ margin: 2cm; }}
  body {{ font-family: "Segoe UI", system-ui, sans-serif; color: #1c1f26; max-width: 820px; margin: 0 auto; padding: 32px 24px; line-height: 1.55; }}
  h1 {{ font-size: 1.6rem; border-bottom: 2px solid #d8d4c8; padding-bottom: 8px; }}
  .meta {{ color: #6b7280; font-size: 0.85rem; margin-top: -4px; }}
  .msg {{ margin: 18px 0; padding: 12px 16px; border-radius: 10px; page-break-inside: avoid; }}
  .msg .who {{ font-weight: 600; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.04em; color: #6b7280; margin-bottom: 4px; }}
  .msg.user {{ background: #eef2ff; }}
  .msg.assistant {{ background: #f6f7f9; }}
  .msg.system {{ background: #fff7ed; }}
  pre {{ background: #111827; color: #e5e7eb; padding: 12px; border-radius: 8px; overflow-x: auto; font-size: 0.85rem; }}
  code {{ font-family: "Cascadia Code", Consolas, monospace; font-size: 0.9em; background: rgba(0,0,0,0.06); padding: 1px 5px; border-radius: 4px; }}
  pre code {{ background: none; padding: 0; }}
  blockquote {{ border-left: 3px solid #d8d4c8; margin: 8px 0; padding: 4px 14px; color: #4b5563; }}
  ul {{ padding-left: 22px; }}
  details.tools {{ margin-top: 8px; font-size: 0.85rem; color: #4b5563; }}
  details.tools summary {{ cursor: pointer; }}
  a {{ color: #4f46e5; }}
  @media print {{ body {{ padding: 0; }} .msg {{ break-inside: avoid; }} }}
</style></head><body>{}</body></html>"#,
        escape_html(title),
        body
    )
}

// ---------------------------------------------------------------------------
// Export commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn export_conversation(
    conversation_id: i64,
    format: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let (conv, data) = collect_conversation(&state, conversation_id)?;
    let ext = match format.as_str() {
        "json" => "json",
        "markdown" | "md" => "md",
        "html" | "pdf" => "html",
        other => return Err(format!("Unknown export format: {}", other)),
    };
    let out_path = with_extension(&path, ext);
    let content = match format.as_str() {
        "json" => serde_json::to_string_pretty(&export_envelope("conversation", data))
            .map_err(|e| e.to_string())?,
        "markdown" | "md" => {
            let messages = state
                .db
                .get_messages(conversation_id)
                .map_err(|e| e.to_string())?;
            let tool_calls = state
                .db
                .get_tool_calls_for_conversation(conversation_id)
                .map_err(|e| e.to_string())?;
            render_markdown_conversation(&conv, &messages, &tool_calls, "#")
        }
        _ => {
            let messages = state
                .db
                .get_messages(conversation_id)
                .map_err(|e| e.to_string())?;
            let tool_calls = state
                .db
                .get_tool_calls_for_conversation(conversation_id)
                .map_err(|e| e.to_string())?;
            let body = render_html_conversation(&conv, &messages, &tool_calls, "h1");
            html_document(&format!("{} — Auralyne", conv.title), &body)
        }
    };
    std::fs::write(&out_path, content).map_err(|e| e.to_string())?;
    Ok(out_path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn export_workspace(
    workspace_id: i64,
    format: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let db = state.db.as_ref();
    let ws = db
        .get_workspace(workspace_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Workspace not found".to_string())?;
    let chats = db.get_workspace_chats(workspace_id).map_err(|e| e.to_string())?;
    let memory = db
        .list_workspace_memory(workspace_id, true)
        .map_err(|e| e.to_string())?;
    let files = db.get_workspace_files(workspace_id).map_err(|e| e.to_string())?;

    let ext = match format.as_str() {
        "json" => "json",
        "markdown" | "md" => "md",
        "html" | "pdf" => "html",
        other => return Err(format!("Unknown export format: {}", other)),
    };
    let out_path = with_extension(&path, ext);

    if format == "json" {
        // Embed file contents so the export is portable across machines.
        let mut file_entries = Vec::new();
        for f in &files {
            let mut entry = json!({
                "original_name": f.original_name,
                "mime_type": f.mime_type,
                "extension": f.extension,
                "size_bytes": f.size_bytes,
                "sha256": f.sha256,
                "source_path": f.file_path,
            });
            let p = Path::new(&f.file_path);
            if let Ok(meta) = std::fs::metadata(p) {
                if meta.len() <= MAX_EMBED_FILE_BYTES {
                    if let Ok(bytes) = std::fs::read(p) {
                        entry["content_b64"] = json!(B64.encode(bytes));
                    }
                } else {
                    entry["content_skipped"] = json!("file too large to embed");
                }
            } else {
                entry["content_skipped"] = json!("source file not found on this machine");
            }
            file_entries.push(entry);
        }

        let mut conv_values = Vec::new();
        for chat in &chats {
            let messages = db.get_messages(chat.id).map_err(|e| e.to_string())?;
            let tool_calls = db
                .get_tool_calls_for_conversation(chat.id)
                .map_err(|e| e.to_string())?;
            let attachments = db
                .get_attachments_for_conversation(chat.id)
                .map_err(|e| e.to_string())?;
            conv_values.push(conversation_json(
                chat, &messages, &tool_calls, &attachments, Some(&ws.name),
            ));
        }

        let payload = json!({
            "name": ws.name,
            "description": ws.description,
            "instructions": ws.instructions,
            "icon": ws.icon,
            "color": ws.color,
            "default_model": ws.default_model,
            "created_at": ts(ws.created_at),
            "updated_at": ts(ws.updated_at),
            "memory": memory.iter().map(|m| json!({
                "memory_key": m.memory_key,
                "category": m.category,
                "content": m.content,
                "confidence": m.confidence,
                "status": m.status,
                "created_at": ts(m.created_at),
                "updated_at": ts(m.updated_at),
            })).collect::<Vec<_>>(),
            "files": file_entries,
            "conversations": conv_values,
            "not_portable": ["projects (folder links)", "message attachments (stored_path)"],
        });
        let out = serde_json::to_string_pretty(&export_envelope("workspace", payload))
            .map_err(|e| e.to_string())?;
        std::fs::write(&out_path, out).map_err(|e| e.to_string())?;
        return Ok(out_path.to_string_lossy().to_string());
    }

    // markdown / html
    let mut md = String::new();
    let mut html_body = String::new();
    md.push_str(&format!("# Workspace: {}\n\n", ws.name));
    if !ws.description.is_empty() {
        md.push_str(&format!("{}\n\n", ws.description));
    }
    if !ws.instructions.is_empty() {
        md.push_str("## Instructions\n\n");
        md.push_str(&ws.instructions);
        md.push_str("\n\n");
    }
    html_body.push_str(&format!(
        "<h1>Workspace: {}</h1>",
        escape_html(&ws.name)
    ));
    if !ws.description.is_empty() {
        html_body.push_str(&format!("<p class=\"meta\">{}</p>", escape_html(&ws.description)));
    }
    if !ws.instructions.is_empty() {
        html_body.push_str(&format!(
            "<h3>Instructions</h3><div class=\"body\">{}</div>",
            markdown_to_html(&ws.instructions)
        ));
    }
    if !memory.is_empty() {
        md.push_str("## Memory\n\n");
        html_body.push_str("<h3>Memory</h3><ul>");
        for m in &memory {
            md.push_str(&format!("- **{}** ({}, {}): {}\n", m.memory_key, m.category, m.status, m.content));
            html_body.push_str(&format!(
                "<li><strong>{}</strong> ({}, {}) — {}</li>",
                escape_html(&m.memory_key),
                escape_html(&m.category),
                escape_html(&m.status),
                escape_html(&m.content)
            ));
        }
        md.push_str("\n");
        html_body.push_str("</ul>");
    }
    if !files.is_empty() {
        md.push_str("## Files\n\n");
        html_body.push_str("<h3>Files</h3><ul>");
        for f in &files {
            md.push_str(&format!("- {} ({}, {})\n", f.original_name, f.extension, f.size_bytes));
            html_body.push_str(&format!(
                "<li>{} <span class=\"meta\">({} · {} bytes)</span></li>",
                escape_html(&f.original_name),
                escape_html(&f.extension),
                f.size_bytes
            ));
        }
        md.push_str("\n");
        html_body.push_str("</ul>");
    }

    for chat in &chats {
        md.push_str("\n---\n\n");
        let messages = db.get_messages(chat.id).map_err(|e| e.to_string())?;
        let tool_calls = db
            .get_tool_calls_for_conversation(chat.id)
            .map_err(|e| e.to_string())?;
        md.push_str(&render_markdown_conversation(chat, &messages, &tool_calls, "##"));
        html_body.push_str(&render_html_conversation(chat, &messages, &tool_calls, "h2"));
    }

    let content = if format == "markdown" || format == "md" {
        md
    } else {
        html_document(&format!("Workspace: {} — Auralyne", ws.name), &html_body)
    };
    std::fs::write(&out_path, content).map_err(|e| e.to_string())?;
    Ok(out_path.to_string_lossy().to_string())
}

fn with_extension(path: &str, ext: &str) -> PathBuf {
    let p = PathBuf::from(path);
    match p.extension().and_then(|e| e.to_str()) {
        Some(existing) if existing.eq_ignore_ascii_case(ext) => p,
        _ => p.with_extension(ext),
    }
}

// ---------------------------------------------------------------------------
// External conversation imports (ChatGPT / Claude JSON exports)
// ---------------------------------------------------------------------------

fn value_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(value_text)
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(_) => value
            .get("text")
            .or_else(|| value.get("content"))
            .or_else(|| value.get("parts"))
            .map(value_text)
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn unix_to_rfc3339(ts: f64) -> String {
    // ChatGPT exports use seconds; some tools emit milliseconds.
    let secs = if ts > 100_000_000_000.0 { ts / 1000.0 } else { ts };
    chrono::DateTime::from_timestamp(secs as i64, 0)
        .map(|d| d.to_rfc3339())
        .unwrap_or_else(|| Utc::now().to_rfc3339())
}

fn opt_ts(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) if !s.trim().is_empty() => s.clone(),
        Some(Value::Number(n)) => n.as_f64().map(unix_to_rfc3339).unwrap_or_else(|| Utc::now().to_rfc3339()),
        _ => Utc::now().to_rfc3339(),
    }
}

fn chatgpt_content_text(content: Option<&Value>) -> String {
    content.map(value_text).unwrap_or_default().trim().to_string()
}

fn chatgpt_conversation(conv: &Value) -> Option<Value> {
    let mapping = conv.get("mapping")?.as_object()?;
    let nodes: std::collections::HashMap<String, &Value> = mapping
        .iter()
        .map(|(id, node)| (id.clone(), node))
        .collect();

    let mut cursor = conv
        .get("current_node")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| {
            mapping
                .iter()
                .find(|(_, node)| {
                    let leaf = node
                        .get("children")
                        .and_then(|c| c.as_array())
                        .map(|a| a.is_empty())
                        .unwrap_or(true);
                    leaf && node.get("message").map(|m| !m.is_null()).unwrap_or(false)
                })
                .map(|(id, _)| id.clone())
        });

    let mut chain = Vec::new();
    while let Some(id) = cursor.take() {
        let Some(node) = nodes.get(&id) else { break };
        if let Some(message) = node.get("message") {
            if !message.is_null() {
                chain.push(message.clone());
            }
        }
        cursor = node
            .get("parent")
            .and_then(|p| p.as_str())
            .map(str::to_string);
    }
    chain.reverse();

    let messages: Vec<Value> = chain
        .into_iter()
        .filter_map(|m| {
            let role = m
                .pointer("/author/role")
                .and_then(|r| r.as_str())
                .unwrap_or("user");
            let content = chatgpt_content_text(m.get("content"));
            if content.trim().is_empty() {
                return None;
            }
            Some(json!({
                "role": role,
                "content": content,
                "created_at": opt_ts(m.get("create_time")),
            }))
        })
        .collect();
    if messages.is_empty() {
        return None;
    }

    let title = conv
        .get("title")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("ChatGPT conversation")
        .to_string();
    Some(json!({
        "title": title,
        "model": conv.get("default_model_slug").and_then(|v| v.as_str()).unwrap_or(""),
        "tools_enabled": false,
        "created_at": opt_ts(conv.get("create_time").or_else(|| conv.get("created_at"))),
        "updated_at": opt_ts(conv.get("update_time").or_else(|| conv.get("updated_at"))),
        "messages": messages,
        "tool_calls": [],
    }))
}

fn claude_role(sender: &str) -> &str {
    match sender {
        "human" | "user" => "user",
        "assistant" => "assistant",
        "system" => "system",
        "tool" | "tool_result" => "tool",
        _ => "user",
    }
}

fn claude_conversation(conv: &Value) -> Option<Value> {
    let raw_messages = conv
        .get("chat_messages")
        .or_else(|| conv.get("messages"))
        .and_then(|m| m.as_array())?;
    let messages: Vec<Value> = raw_messages
        .iter()
        .filter_map(|m| {
            let sender = m
                .get("sender")
                .or_else(|| m.get("role"))
                .and_then(|v| v.as_str())
                .unwrap_or("human");
            let content = value_text(
                m.get("text")
                    .or_else(|| m.get("content"))
                    .or_else(|| m.get("message"))
                    .unwrap_or(&Value::Null),
            )
            .trim()
            .to_string();
            if content.is_empty() {
                return None;
            }
            Some(json!({
                "role": claude_role(sender),
                "content": content,
                "created_at": opt_ts(
                    m.get("created_at")
                        .or_else(|| m.get("create_time"))
                        .or_else(|| m.get("timestamp"))
                ),
            }))
        })
        .collect();
    if messages.is_empty() {
        return None;
    }

    let title = conv
        .get("name")
        .or_else(|| conv.get("title"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Claude conversation")
        .to_string();
    Some(json!({
        "title": title,
        "model": conv.get("model").and_then(|v| v.as_str()).unwrap_or(""),
        "tools_enabled": false,
        "created_at": opt_ts(conv.get("created_at").or_else(|| conv.get("create_time"))),
        "updated_at": opt_ts(conv.get("updated_at").or_else(|| conv.get("update_time"))),
        "messages": messages,
        "tool_calls": [],
    }))
}

fn external_conversations(v: &Value) -> Vec<Value> {
    let items: Vec<&Value> = if let Some(arr) = v.as_array() {
        arr.iter().collect()
    } else if let Some(arr) = v.get("conversations").and_then(|c| c.as_array()) {
        arr.iter().collect()
    } else {
        vec![v]
    };
    items
        .into_iter()
        .filter_map(|c| chatgpt_conversation(c).or_else(|| claude_conversation(c)))
        .collect()
}

fn parse_conversation_import(path: &str) -> Result<Vec<Value>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Cannot read file: {}", e))?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| format!("Invalid JSON: {}", e))?;
    if v.get("format").and_then(|f| f.as_str()) == Some(EXPORT_FORMAT) {
        if v.get("kind").and_then(|k| k.as_str()) != Some("conversation") {
            return Err("This file is not a conversation export".to_string());
        }
        return Ok(vec![v.get("data").cloned().unwrap_or(Value::Null)]);
    }
    let external = external_conversations(&v);
    if !external.is_empty() {
        return Ok(external);
    }
    Err("Not an Auralyne, ChatGPT or Claude conversation export".to_string())
}

// ---------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------

fn parse_export_file(path: &str) -> Result<Value, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Cannot read file: {}", e))?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| format!("Invalid JSON: {}", e))?;
    if v.get("format").and_then(|f| f.as_str()) != Some(EXPORT_FORMAT) {
        return Err("Not an Auralyne export file".to_string());
    }
    Ok(v)
}

/// Insert a conversation (with messages + tool calls) inside an existing
/// transaction. Returns the new conversation id. `workspace_id` is forced.
fn import_conversation_tx(
    tx: &rusqlite::Transaction,
    conv_json: &Value,
    workspace_id: Option<i64>,
) -> Result<i64, String> {
    let title = conv_json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Imported conversation")
        .to_string();
    let model = conv_json
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let tools_enabled = conv_json
        .get("tools_enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let created_at = conv_json
        .get("created_at")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let updated_at = conv_json
        .get("updated_at")
        .and_then(|v| v.as_str())
        .unwrap_or(created_at);
    let created_at = if created_at.is_empty() {
        Utc::now().to_rfc3339()
    } else {
        created_at.to_string()
    };
    let updated_at = if updated_at.is_empty() {
        created_at.clone()
    } else {
        updated_at.to_string()
    };

    tx.execute(
        "INSERT INTO conversations (title, model, created_at, updated_at, tools_enabled, workspace_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![title, model, created_at, updated_at, tools_enabled as i64, workspace_id],
    )
    .map_err(|e| e.to_string())?;
    let new_conv_id = tx.last_insert_rowid();

    // old message id -> new message id
    let mut msg_map: std::collections::HashMap<i64, i64> = Default::default();
    if let Some(messages) = conv_json.get("messages").and_then(|m| m.as_array()) {
        for m in messages {
            let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user");
            let content = m.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let tool_call_id = m.get("tool_call_id").and_then(|v| v.as_str());
            let m_created = m.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
            let m_created = if m_created.is_empty() {
                Utc::now().to_rfc3339()
            } else {
                m_created.to_string()
            };
            tx.execute(
                "INSERT INTO messages (conversation_id, role, content, reasoning_content, tool_call_id, created_at)
                 VALUES (?1, ?2, ?3, NULL, ?4, ?5)",
                rusqlite::params![new_conv_id, role, content, tool_call_id, m_created],
            )
            .map_err(|e| e.to_string())?;
            let new_mid = tx.last_insert_rowid();
            if let Some(old_id) = m.get("id").and_then(|v| v.as_i64()) {
                msg_map.insert(old_id, new_mid);
            }
        }
    }

    if let Some(tool_calls) = conv_json.get("tool_calls").and_then(|t| t.as_array()) {
        for tc in tool_calls {
            let id = tc.get("id").and_then(|v| v.as_str()).unwrap_or("");
            // Avoid PK collisions if the same export is imported twice.
            let new_id = if id.is_empty() {
                uuid::Uuid::new_v4().to_string()
            } else {
                format!("{}-imp{}", id, new_conv_id)
            };
            let tool_name = tc.get("tool_name").and_then(|v| v.as_str()).unwrap_or("");
            let description = tc.get("description").and_then(|v| v.as_str());
            let arguments = tc.get("arguments").map(|a| a.to_string());
            let state = tc.get("state").and_then(|v| v.as_str()).unwrap_or("completed");
            let result = tc.get("result").and_then(|v| v.as_str());
            let error = tc.get("error").and_then(|v| v.as_str());
            let created = tc.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
            let created = if created.is_empty() {
                Utc::now().to_rfc3339()
            } else {
                created.to_string()
            };
            let completed = tc.get("completed_at").and_then(|v| v.as_str());
            let diff = tc.get("diff").and_then(|v| v.as_str());
            let old_msg_id = tc.get("message_id").and_then(|v| v.as_i64());
            let new_msg_id = old_msg_id.and_then(|oid| msg_map.get(&oid).copied());
            tx.execute(
                "INSERT INTO tool_calls (id, conversation_id, message_id, tool_name, description, arguments, state, result, error, created_at, completed_at, diff)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                rusqlite::params![
                    new_id, new_conv_id, new_msg_id, tool_name, description, arguments,
                    state, result, error, created, completed, diff
                ],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(new_conv_id)
}

#[tauri::command]
pub async fn import_conversation(path: String, state: State<'_, AppState>) -> Result<i64, String> {
    let convs = parse_conversation_import(&path)?;
    let mut conn = state.db.conn.lock().unwrap();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut first_id = None;
    for conv in &convs {
        let id = import_conversation_tx(&tx, conv, None)?;
        if first_id.is_none() {
            first_id = Some(id);
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    first_id.ok_or_else(|| "No conversations found in file".to_string())
}

#[tauri::command]
pub async fn import_workspace(path: String, state: State<'_, AppState>) -> Result<i64, String> {
    let v = parse_export_file(&path)?;
    let kind = v.get("kind").and_then(|k| k.as_str()).unwrap_or("");
    if kind != "workspace" {
        return Err("This file is not a workspace export".to_string());
    }
    let data = v.get("data").cloned().unwrap_or(Value::Null);
    let db = state.db.as_ref();

    let name = data
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Imported workspace")
        .to_string();
    let ws_id = db
        .create_workspace(
            &name,
            data.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            data.get("instructions").and_then(|v| v.as_str()).unwrap_or(""),
            data.get("icon").and_then(|v| v.as_str()).unwrap_or(""),
            data.get("color").and_then(|v| v.as_str()).unwrap_or(""),
        )
        .map_err(|e| e.to_string())?;

    if let Some(dm) = data.get("default_model").and_then(|v| v.as_str()) {
        db.update_workspace(ws_id, None, None, None, None, None, Some(dm))
            .map_err(|e| e.to_string())?;
    }

    // Memory entries — direct insert preserves the exported status
    // (confirmed stays confirmed; this is a user-driven restore, not an
    // AI upsert, so the 'proposed' downgrade does not apply).
    if let Some(memory) = data.get("memory").and_then(|m| m.as_array()) {
        let conn = db.conn.lock().unwrap();
        for m in memory {
            let key = m.get("memory_key").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() {
                continue;
            }
            let _ = conn.execute(
                "INSERT INTO workspace_memory
                    (workspace_id, memory_key, category, content, confidence, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, COALESCE(?7, ?8), COALESCE(?9, ?8))
                 ON CONFLICT(workspace_id, memory_key) DO NOTHING",
                rusqlite::params![
                    ws_id,
                    key,
                    m.get("category").and_then(|v| v.as_str()).unwrap_or("fact"),
                    m.get("content").and_then(|v| v.as_str()).unwrap_or(""),
                    m.get("confidence").and_then(|v| v.as_str()).unwrap_or("medium"),
                    m.get("status").and_then(|v| v.as_str()).unwrap_or("proposed"),
                    m.get("created_at").and_then(|v| v.as_str()),
                    Utc::now().to_rfc3339(),
                    m.get("updated_at").and_then(|v| v.as_str()),
                ],
            );
        }
    }

    // Files: restore embedded contents under <data>/imported_files/<ws_id>/
    if let Some(files) = data.get("files").and_then(|f| f.as_array()) {
        if !files.is_empty() {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let import_dir = crate::bootstrap::resolve_app_data_dir(&cwd)
                .join("imported_files")
                .join(ws_id.to_string());
            let _ = std::fs::create_dir_all(&import_dir);
            for (idx, f) in files.iter().enumerate() {
                let Some(b64) = f.get("content_b64").and_then(|v| v.as_str()) else {
                    continue; // not embedded — source path is machine-local
                };
                let Ok(bytes) = B64.decode(b64) else { continue };
                let orig_name = f
                    .get("original_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("file");
                let safe = sanitize_filename(orig_name);
                let dest = import_dir.join(format!("{:03}-{}", idx, safe));
                if std::fs::write(&dest, &bytes).is_err() {
                    continue;
                }
                let file_id = format!("imp-{}-{}", ws_id, idx);
                let _ = db.add_workspace_file(&crate::core::WorkspaceFile {
                    id: file_id,
                    workspace_id: ws_id,
                    original_name: orig_name.to_string(),
                    file_path: dest.to_string_lossy().to_string(),
                    mime_type: f.get("mime_type").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    extension: f.get("extension")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    size_bytes: bytes.len() as i64,
                    sha256: f.get("sha256").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    created_at: Utc::now(),
                });
            }
        }
    }

    // Conversations — preserve order (oldest first in the export array is
    // already chronological per workspace listing? we sort by created_at).
    if let Some(convs) = data.get("conversations").and_then(|c| c.as_array()) {
        let mut ordered: Vec<&Value> = convs.iter().collect();
        ordered.sort_by_key(|c| {
            c.get("created_at")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        });
        let mut conn = db.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for c in ordered {
            import_conversation_tx(&tx, c, Some(ws_id))?;
        }
        tx.commit().map_err(|e| e.to_string())?;
    }

    Ok(ws_id)
}

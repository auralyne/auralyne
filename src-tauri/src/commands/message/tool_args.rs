
/// Free-text argument keys whose values are file/message content. Used by
/// the template-token check, the token-split detector and the auto-repair.
const TEXT_KEYS: &[&str] = &[
    "content",
    "new_string",
    "new_content",
    "old_string",
    "expected_content",
    "old_content",
    "body",
];

/// Several token-splitting line breaks are required before a content
/// argument is considered degenerate — real degeneration produces dozens,
/// legitimate short lines produce at most a couple.
const MAX_TOKEN_SPLIT_BREAKS: usize = 4;

/// Content arguments that may arrive as an array of lines (one element per
/// line) instead of one big string. Models use this form to avoid escaping
/// '\n' inside JSON strings; the array is joined with '\n' before dispatch.
const LINE_ARRAY_KEYS: &[&str] = &[
    "content",
    "new_string",
    "new_content",
    "old_string",
    "old_content",
    "expected_content",
    "anchor",
];

/// Tools allowed to receive line-array content arguments. Restricted to the
/// file-writing tools so an unrelated tool's legitimate array parameter is
/// never joined by mistake.
const LINE_ARRAY_TOOLS: &[&str] = &[
    "write_file",
    "edit_file",
    "apply_patch",
    "update_project_memory",
];

/// Detect corrupted tool arguments produced by the model (garbage unicode,
/// ellipsis runs, '?' floods in paths/URLs) before they reach the file/HTTP layer.
pub(crate) fn sanitize_tool_arguments(tool_name: &str, args: Option<&serde_json::Value>) -> Option<String> {
    let args = args?;
    let corrupt = |s: &str| -> bool {
        s.contains('…')
            || s.contains('‥')
            || s.chars().filter(|&c| c == '?').count() >= 3
            || s.chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t' && c != '\r')
    };
    let path_keys = [
        "relative_path",
        "path_filter",
        "project",
        "anchor",
        "working_directory",
    ];
    for key in path_keys {
        if let Some(v) = args.get(key).and_then(|v| v.as_str()) {
            if corrupt(v) {
                return Some(format!(
                    "Error: the '{}' argument appears corrupted (invalid characters such as ellipsis or repeated '?'). Copy the value exactly from the file list or a previous tool result - do not invent or truncate it.",
                    key
                ));
            }
        }
    }
    // Template/channel tokens leaking into arguments = degenerate generation:
    // reasoning text or a nested <|tool_call> spilled into the JSON (seen with
    // gemma-4 emitting '<|channel>thought' inside relative_path). Dispatching
    // it would hit the filesystem with garbage, so reject the whole call.
    // Large free-text fields (file contents, bodies) are exempt: they may
    // legitimately contain markup when editing templates or docs.
    const TEMPLATE_TOKENS: &[&str] = &[
        "<|tool_call>",
        "<tool_call|>",
        "<|channel>",
        "<channel|>",
        "<|turn>",
        "<turn|>",
        "<|think|>",
    ];
    if let Some(obj) = args.as_object() {
        for (key, value) in obj {
            if TEXT_KEYS.contains(&key.as_str()) {
                continue;
            }
            if let Some(s) = value.as_str() {
                if TEMPLATE_TOKENS.iter().any(|t| s.contains(t)) {
                    return Some(format!(
                        "Error: the '{}' argument contains raw chat-template tokens (<|tool_call>/<|channel>/...) - the generation degenerated and spilled markup into the arguments. Do NOT retry with the same arguments; emit ONE clean tool call with plain values copied from the file list.",
                        key
                    ));
                }
            }
        }
    }
    // Degenerate newline injection: small/local models sometimes emit stray
    // '\n' escapes inside file contents, splitting tokens mid-word
    // ("#0a0a0\nf", "rgba(255\n,", "2re\nm", "0.\n35s"). A clean write never
    // breaks a line inside a token: after the break comes closing
    // punctuation that cannot start a line, a ".5"-style number fragment,
    // or a <=4 char word fragment glued to an alphanumeric/hex/./%/- char.
    // Several hits are required so legitimate short lines ("};", "else\nif")
    // don't trip the detector — real degeneration produces dozens.
    if let Some(obj) = args.as_object() {
        for (key, value) in obj {
            let Some(s) = value.as_str() else { continue };
            if TEXT_KEYS.contains(&key.as_str())
                && token_split_break_positions(s).len() > MAX_TOKEN_SPLIT_BREAKS
            {
                return Some(format!(
                    "Error: the '{}' argument contains stray line breaks injected inside tokens (e.g. '#0a0a0\\nf', 'rgba(255\\n,'). This is degenerate output - do NOT write the file like this. Rewrite the content with clean, normal line breaks: only break lines at statement/property boundaries, never inside a word, number, color or unit. Resend ONE clean tool call.",
                    key
                ));
            }
        }
    }
    if tool_name == "open_webpage" {
        if let Some(urls) = args.get("urls").and_then(|v| v.as_array()) {
            for u in urls.iter().filter_map(|u| u.as_str()) {
                if corrupt(u) {
                    return Some(
                        "Error: a URL in 'urls' appears corrupted (invalid characters). Copy URLs exactly from internet_search results.".to_string(),
                    );
                }
                if !u.starts_with("http://") && !u.starts_with("https://") {
                    return Some(format!(
                        "Error: invalid URL '{}'. URLs must be absolute and start with http:// or https:// - copy them from internet_search results.",
                        u
                    ));
                }
            }
        }
    }
    None
}

/// True when the '\n' at byte index `i` splits a token instead of starting
/// a legitimate new line: after the break comes closing punctuation that
/// cannot start a line (')', ']', '}', ':' and '.' are excluded: they
/// legitimately start wrapped expressions, method chains and CSS
/// pseudo-classes), a ".5"-style number fragment, or a <=4 char word
/// fragment glued to an alphanumeric/hex/./%/- char.
fn is_token_split_break(b: &[u8], i: usize) -> bool {
    if b[i] != b'\n' || i + 1 >= b.len() {
        return false;
    }
    let prev = if i > 0 { b[i - 1] } else { 0 };
    let next = b[i + 1];
    if matches!(next, b',' | b';' | b'?' | b'!' | b'\'') {
        return true;
    }
    if next == b'.' && i + 2 < b.len() && b[i + 2].is_ascii_digit() {
        return true;
    }
    let prev_ok = prev.is_ascii_alphanumeric()
        || matches!(prev, b'#' | b'.' | b'_' | b'%' | b'-');
    if prev_ok && next.is_ascii_alphanumeric() {
        let word_len = b[i + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric())
            .count();
        return (1..=4).contains(&word_len);
    }
    false
}

/// Byte indices of every '\n' in `s` that splits a token mid-word.
fn token_split_break_positions(s: &str) -> Vec<usize> {
    let b = s.as_bytes();
    (0..b.len())
        .filter(|&i| is_token_split_break(b, i))
        .collect()
}

/// Accept an array of lines for file-content arguments (write_file
/// "content", edit_file "new_string"/"old_string", apply_patch contents,
/// project memory) and join it into a single '\n'-separated string. Models
/// emit this form to avoid escaping '\n' inside JSON strings, which is the
/// main source of degenerate output on small local models. Returns None
/// when nothing needed normalizing so callers can keep the original value.
pub(crate) fn normalize_line_array_args(
    tool_name: &str,
    args: Option<&serde_json::Value>,
) -> Option<serde_json::Value> {
    if !LINE_ARRAY_TOOLS.contains(&tool_name) {
        return None;
    }
    let obj = args?.as_object()?;
    let needs_join = obj.iter().any(|(k, v)| {
        LINE_ARRAY_KEYS.contains(&k.as_str()) && v.is_array()
    });
    if !needs_join {
        return None;
    }
    let mut out = obj.clone();
    for (key, value) in out.iter_mut() {
        if !LINE_ARRAY_KEYS.contains(&key.as_str()) {
            continue;
        }
        let Some(lines) = value.as_array() else { continue };
        let mut parts: Vec<String> = Vec::with_capacity(lines.len());
        let mut ok = true;
        for el in lines {
            match el {
                serde_json::Value::String(s) => parts.push(s.clone()),
                serde_json::Value::Number(n) => parts.push(n.to_string()),
                serde_json::Value::Bool(b) => parts.push(b.to_string()),
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            *value = serde_json::Value::String(parts.join("\n"));
        }
    }
    Some(serde_json::Value::Object(out))
}

/// Degenerate '\n' injection repair: when a content argument has MORE than
/// MAX_TOKEN_SPLIT_BREAKS token-splitting line breaks - the same threshold
/// sanitize_tool_arguments uses to reject the call - remove those breaks
/// and re-join the split tokens instead of failing the whole tool call.
/// Runs before sanitize, so borderline content (<=4 suspicious breaks)
/// still passes through untouched. Returns None when no repair was needed.
pub(crate) fn repair_token_split_breaks(
    _tool_name: &str,
    args: Option<&serde_json::Value>,
) -> Option<serde_json::Value> {
    let obj = args?.as_object()?;
    let mut repairs: Vec<(String, Vec<usize>)> = Vec::new();
    for (key, value) in obj {
        if !TEXT_KEYS.contains(&key.as_str()) {
            continue;
        }
        let Some(s) = value.as_str() else { continue };
        let positions = token_split_break_positions(s);
        if positions.len() > MAX_TOKEN_SPLIT_BREAKS {
            repairs.push((key.clone(), positions));
        }
    }
    if repairs.is_empty() {
        return None;
    }
    let mut out = obj.clone();
    for (key, positions) in repairs {
        let Some(serde_json::Value::String(s)) = out.get(&key) else { continue };
        let mut res = String::with_capacity(s.len());
        let mut idx = 0usize;
        for &p in &positions {
            res.push_str(&s[idx..p]);
            idx = p + 1; // skip the injected '\n'
        }
        res.push_str(&s[idx..]);
        out.insert(key, serde_json::Value::String(res));
    }
    Some(serde_json::Value::Object(out))
}

/// Ensure a tool call's raw `arguments` string is valid JSON before it is
/// sent back to llama.cpp inside an assistant message. A generation cut off
/// by the context limit leaves arguments as truncated, invalid JSON, which
/// makes llama-server reject the whole next request with HTTP 500
/// ("Failed to parse tool call arguments as JSON"). Invalid input is
/// replaced by an empty object - the paired tool result already explains
/// the failure to the model.
pub(crate) fn ensure_valid_arguments_json(arguments: &str) -> String {
    let trimmed = arguments.trim();
    if trimmed.is_empty() {
        return "{}".to_string();
    }
    match serde_json::from_str::<serde_json::Value>(trimmed) {
        Ok(_) => arguments.to_string(),
        Err(_) => {
            println!(
                "[TOOLS] WARNING: tool call arguments are not valid JSON (likely truncated by context limit); substituting empty object"
            );
            "{}".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn line_array_content_is_joined() {
        let args = json!({
            "relative_path": "a.py",
            "content": ["import os", "", "print('hi')", "x = 1"]
        });
        let out = normalize_line_array_args("write_file", Some(&args)).unwrap();
        assert_eq!(out["content"], "import os\n\nprint('hi')\nx = 1");
        assert_eq!(out["relative_path"], "a.py");
    }

    #[test]
    fn line_array_ignored_for_other_tools_and_string_content() {
        let args = json!({"content": ["a", "b"]});
        assert!(normalize_line_array_args("run_command", Some(&args)).is_none());
        let str_args = json!({"content": "a\nb"});
        assert!(normalize_line_array_args("write_file", Some(&str_args)).is_none());
    }

    #[test]
    fn line_array_with_non_string_elements_is_left_alone() {
        let args = json!({"content": ["ok", {"nested": true}]});
        let out = normalize_line_array_args("write_file", Some(&args)).unwrap();
        assert!(out["content"].is_array());
    }

    #[test]
    fn degenerate_newlines_are_repaired() {
        // >4 token splits: hex color, rgba, identifier, number, unit.
        let content = "body { color: #0a0a0\nf; background: rgba(255\n, 0, 0, .5); }\n\
                       let na\nme = 1;\nlet x = 0.\n35s;\nwidth: 10p\nx;\nend";
        let args = json!({"relative_path": "a.css", "content": content});
        let out = repair_token_split_breaks("write_file", Some(&args)).unwrap();
        let fixed = out["content"].as_str().unwrap();
        assert!(fixed.contains("#0a0a0f"));
        assert!(fixed.contains("rgba(255, 0, 0, .5)"));
        assert!(fixed.contains("let name = 1;"));
        assert!(fixed.contains("0.35s"));
        assert!(fixed.contains("10px"));
        // Sanitizer must now accept what it previously rejected.
        assert!(sanitize_tool_arguments("write_file", Some(&out)).is_none());
    }

    #[test]
    fn clean_content_is_not_touched() {
        let content = "fn main() {\n    let x = 1;\n    if x > 0 {\n        println!(\"{}\", x);\n    }\n}\n";
        let args = json!({"content": content});
        assert!(repair_token_split_breaks("write_file", Some(&args)).is_none());
    }

    #[test]
    fn few_suspicious_breaks_still_rejected_not_repaired() {
        // Only 2 token-split-looking breaks: below the repair threshold, the
        // sanitizer keeps its existing behavior for borderline cases.
        let content = "a#0a0a0\nf b\nc rgba(255\n, d";
        let args = json!({"content": content});
        assert!(repair_token_split_breaks("write_file", Some(&args)).is_none());
    }
}

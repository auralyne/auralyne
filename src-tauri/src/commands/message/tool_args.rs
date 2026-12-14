
/// This avoids code duplication between initial and continuation tool execution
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
    const TEXT_KEYS: &[&str] = &[
        "content",
        "new_string",
        "new_content",
        "old_string",
        "expected_content",
        "body",
    ];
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
    const MAX_TOKEN_SPLIT_BREAKS: usize = 4;
    let token_split_breaks = |s: &str| -> usize {
        let b = s.as_bytes();
        let mut count = 0usize;
        for i in 0..b.len() {
            if b[i] != b'\n' || i + 1 >= b.len() {
                continue;
            }
            let prev = if i > 0 { b[i - 1] } else { 0 };
            let next = b[i + 1];
            // Punctuation that essentially never begins a line (')', ']',
            // '}', ':' and '.' are excluded: they legitimately start wrapped
            // expressions, method chains and CSS pseudo-classes).
            if matches!(next, b',' | b';' | b'?' | b'!' | b'\'') {
                count += 1;
                continue;
            }
            // ".5" number continuation after a break.
            if next == b'.' && i + 2 < b.len() && b[i + 2].is_ascii_digit() {
                count += 1;
                continue;
            }
            // Token split: token-ish char before, alnum after, and the word
            // starting after the break is a <=4 char fragment.
            let prev_ok = prev.is_ascii_alphanumeric()
                || matches!(prev, b'#' | b'.' | b'_' | b'%' | b'-');
            if prev_ok && next.is_ascii_alphanumeric() {
                let word_len = b[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .count();
                if (1..=4).contains(&word_len) {
                    count += 1;
                }
            }
        }
        count
    };
    if let Some(obj) = args.as_object() {
        for (key, value) in obj {
            let Some(s) = value.as_str() else { continue };
            if TEXT_KEYS.contains(&key.as_str())
                && token_split_breaks(s) > MAX_TOKEN_SPLIT_BREAKS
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

use super::*;

pub fn apply_edit(content: &str, args: &serde_json::Value) -> Result<EditOutcome, String> {
    let sanitized = sanitize_args(args);
    let args = &sanitized;
    let hash_stale = if let Some(expected) = get_str(args, "expected_hash") {
        let actual = content_hash(content);
        // The model sometimes copies the hash without the "sha256:" prefix;
        // compare on the bare hex digest so both forms are accepted.
        let expected_hex = expected
            .strip_prefix(HASH_PREFIX)
            .unwrap_or(expected)
            .trim();
        let actual_hex = actual.strip_prefix(HASH_PREFIX).unwrap_or(&actual);
        !expected_hex.eq_ignore_ascii_case(actual_hex)
    } else {
        false
    };

    let operation = match get_str(args, "operation") {
        Some(op) => op.to_string(),
        None => {
            if get_str(args, "old_string")
                .or_else(|| get_str(args, "old_text"))
                .is_some()
            {
                "replace".to_string()
            } else if get_usize(args, "start_line").is_some()
                || get_usize(args, "end_line").is_some()
            {
                // Bare line numbers: replace_lines when replacement text is
                // present, delete otherwise.
                if get_str(args, "new_string")
                    .or_else(|| get_str(args, "new_text"))
                    .or_else(|| get_str(args, "new_content"))
                    .or_else(|| get_str(args, "content"))
                    .is_some()
                {
                    "replace_lines".to_string()
                } else {
                    "delete".to_string()
                }
            } else {
                return Err(
                    "Missing 'operation'. Use one of: replace, insert, delete, replace_lines."
                        .to_string(),
                );
            }
        }
    };

    let mut outcome = match operation.as_str() {
        "replace" => apply_replace(content, args),
        "insert" => apply_insert(content, args),
        "delete" => apply_delete(content, args),
        "replace_lines" => apply_replace_lines(content, args),
        other => Err(format!(
            "Unknown operation '{}'. Use: replace, insert, delete, replace_lines.",
            other
        )),
    }?;
    outcome.hash_stale = hash_stale;
    Ok(outcome)
}

fn apply_replace(content: &str, args: &serde_json::Value) -> Result<EditOutcome, String> {
    // Tolerate models that send expected_content/new_content instead of
    // old_string/new_string for a replace operation.
    let old = get_str(args, "old_string")
        .or_else(|| get_str(args, "old_text"))
        .or_else(|| get_str(args, "expected_content"))
        .ok_or_else(|| "Missing 'old_string' for replace operation".to_string())?;
    let new = get_str(args, "new_string")
        .or_else(|| get_str(args, "new_text"))
        .or_else(|| get_str(args, "new_content"))
        .unwrap_or("");
    let replace_all = args
        .get("replace_all")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let nl = detect_newline(content);
    let new_adapted = adapt_newlines(new, nl);
    let added_lines = str_line_count(&new_adapted);

    if replace_all {
        let matches = find_all(content, old)?;
        let count = matches.len();
        let mut result = content.to_string();
        for (offset, len) in matches.iter().rev() {
            result.replace_range(*offset..*offset + len, &new_adapted);
        }
        let starts = line_starts(content);
        let first_offset = matches.first().map(|m| m.0).unwrap_or(0);
        let removed_lines: usize = matches
            .iter()
            .map(|(o, l)| {
                let s = line_number_at(&starts, *o);
                let e = line_number_at(
                    &starts,
                    (*o + *l)
                        .saturating_sub(1)
                        .min(content.len().saturating_sub(1)),
                );
                e.saturating_sub(s) + 1
            })
            .sum();
        Ok(make_outcome(
            "replace",
            result,
            first_offset,
            added_lines * count,
            removed_lines,
        ))
    } else {
        let (offset, matched_len) = find_unique(content, old)?;
        let mut result = content.to_string();
        result.replace_range(offset..offset + matched_len, &new_adapted);
        let starts = line_starts(content);
        let start_line = line_number_at(&starts, offset);
        let match_end = (offset + matched_len).saturating_sub(1);
        let end_line_old = line_number_at(&starts, match_end.min(content.len().saturating_sub(1)));
        let removed_lines = if matched_len == 0 {
            0
        } else {
            end_line_old.saturating_sub(start_line) + 1
        };
        Ok(make_outcome(
            "replace",
            result,
            offset,
            added_lines,
            removed_lines,
        ))
    }
}

fn apply_insert(content: &str, args: &serde_json::Value) -> Result<EditOutcome, String> {
    let text = get_str(args, "new_string")
        .or_else(|| get_str(args, "content"))
        .or_else(|| get_str(args, "new_content"))
        .ok_or_else(|| "Missing 'new_string' for insert operation (the text to insert goes in 'new_string', NOT 'new_content' which is only for replace_lines)".to_string())?;

    let nl = detect_newline(content);
    let mut text_adapted = adapt_newlines(text, nl);
    let starts = line_starts(content);
    let total = starts.len();

    // Resolve insertion offset and whether it sits on a line boundary.
    let (offset, line_boundary) = if let Some(at) = get_str(args, "at") {
        match at {
            "start" => (0usize, true),
            "end" => (content.len(), true),
            other => {
                return Err(format!(
                    "Invalid 'at' value '{}'. Use 'start' or 'end'.",
                    other
                ))
            }
        }
    } else if let Some(line) = get_usize(args, "line") {
        if line == 0 {
            return Err("'line' must be >= 1 (1-based)".to_string());
        }
        if line > total + 1 {
            return Err(format!(
                "Cannot insert at line {}: file has {} line(s). Use line {} to append at end.",
                line,
                total,
                total + 1
            ));
        }
        let off = if line <= total {
            starts[line - 1]
        } else {
            content.len()
        };
        (off, true)
    } else if let Some(anchor) = get_str(args, "anchor") {
        let position = get_str(args, "position").unwrap_or("after");
        let (off, len) = find_unique(content, anchor)?;
        match position {
            "before" => (off, false),
            "after" => (off + len, false),
            other => {
                return Err(format!(
                    "Invalid 'position' value '{}'. Use 'before' or 'after'.",
                    other
                ))
            }
        }
    } else {
        return Err(
            "insert requires one of: 'anchor'+'position', 'line', or 'at' (start|end)".to_string(),
        );
    };

    // Line-boundary inserts must not merge with neighbouring lines.
    if line_boundary && !text_adapted.is_empty() {
        let nl_str = newline_str(nl);
        if offset < content.len() && !text_adapted.ends_with('\n') {
            text_adapted.push_str(nl_str);
        }
        if offset == content.len()
            && !content.is_empty()
            && !content.ends_with('\n')
            && !text_adapted.starts_with('\n')
        {
            text_adapted.insert_str(0, nl_str);
        }
    }

    if text_adapted.is_empty() {
        return Err("Insert text is empty".to_string());
    }

    let added_lines = str_line_count(&text_adapted);
    let mut result = content.to_string();
    result.insert_str(offset, &text_adapted);
    Ok(make_outcome("insert", result, offset, added_lines, 0))
}

/// When deleting exact text that covers whole lines but lacks the trailing
/// newline, extend the match to consume it so no empty line remains.
fn extend_to_line_boundary(content: &str, offset: usize, matched_len: usize) -> usize {
    if matched_len == 0 {
        return matched_len;
    }
    let at_line_start = offset == 0 || content.as_bytes()[offset - 1] == b'\n';
    let mut end = offset + matched_len;
    if at_line_start && !content[offset..end].ends_with('\n') {
        if content[end..].starts_with("\r\n") {
            end += 2;
        } else if content[end..].starts_with('\n') {
            end += 1;
        }
    }
    end - offset
}

fn apply_delete(content: &str, args: &serde_json::Value) -> Result<EditOutcome, String> {
    let starts = line_starts(content);

    if get_str(args, "old_string")
        .or_else(|| get_str(args, "old_text"))
        .is_some()
    {
        // Exact-text deletion.
        let old = get_str(args, "old_string")
            .or_else(|| get_str(args, "old_text"))
            .unwrap();
        let (offset, matched_len) = find_unique(content, old)?;
        let len = extend_to_line_boundary(content, offset, matched_len);
        let mut result = content.to_string();
        result.replace_range(offset..offset + len, "");
        let start_line = line_number_at(&starts, offset);
        let match_end = (offset + len).saturating_sub(1);
        let end_line_old = line_number_at(&starts, match_end.min(content.len().saturating_sub(1)));
        let removed_lines = if len == 0 {
            0
        } else {
            end_line_old.saturating_sub(start_line) + 1
        };
        Ok(make_outcome("delete", result, offset, 0, removed_lines))
    } else if get_str(args, "expected_content").is_some()
        && get_usize(args, "start_line").is_none()
        && get_usize(args, "end_line").is_none()
    {
        // Line range derived from a unique expected_content match.
        let expected = get_str(args, "expected_content").unwrap();
        let (offset, matched_len) = find_unique(content, expected)?;
        let len = extend_to_line_boundary(content, offset, matched_len);
        let mut result = content.to_string();
        result.replace_range(offset..offset + len, "");
        let start_line = line_number_at(&starts, offset);
        let match_end = (offset + len).saturating_sub(1);
        let end_line_old = line_number_at(&starts, match_end.min(content.len().saturating_sub(1)));
        let removed_lines = if len == 0 {
            0
        } else {
            end_line_old.saturating_sub(start_line) + 1
        };
        Ok(make_outcome("delete", result, offset, 0, removed_lines))
    } else {
        // Line-range deletion. expected_content is optional validation;
        // without it the range is snapped outward to statement boundaries
        // so a clipped range cannot cut a multi-line expression in half.
        let mut start_line = get_usize(args, "start_line").ok_or_else(|| {
            "delete requires 'old_string', 'expected_content', or 'start_line'+'end_line'"
                .to_string()
        })?;
        let mut end_line = get_usize(args, "end_line").unwrap_or(start_line);
        if end_line < start_line {
            std::mem::swap(&mut start_line, &mut end_line);
        }
        let (s_line, e_line, note) = resolve_line_range(content, &starts, start_line, end_line, args)?;
        let (s, e) = line_range_bytes(content, &starts, s_line, e_line)?;
        let mut result = content.to_string();
        result.replace_range(s..e, "");
        let removed_lines = e_line - s_line + 1;
        let mut outcome = make_outcome("delete", result, s, 0, removed_lines);
        outcome.range_note = note;
        Ok(outcome)
    }
}

/// Resolve a requested 1-based inclusive line range. With expected_content
/// the range is verified strictly (current behavior). Without it, the range
/// is snapped outward to statement boundaries so a clipped range cannot cut
/// a multi-line expression in half. Returns (start, end, model-facing note).
fn resolve_line_range(
    content: &str,
    starts: &[usize],
    start_line: usize,
    end_line: usize,
    args: &serde_json::Value,
) -> Result<(usize, usize, Option<String>), String> {
    if let Some(expected) = get_str(args, "expected_content") {
        verify_expected_range(content, starts, start_line, end_line, expected)?;
        return Ok((start_line, end_line, None));
    }
    // Validate bounds before snapping.
    line_range_bytes(content, starts, start_line, end_line)?;
    let (s, e) = snap_line_range(content, starts, start_line, end_line);
    let note = if (s, e) != (start_line, end_line) {
        Some(format!(
            "Line range auto-expanded {}-{} to {}-{} to avoid splitting a statement.",
            start_line, end_line, s, e
        ))
    } else {
        None
    };
    Ok((s, e, note))
}

fn apply_replace_lines(content: &str, args: &serde_json::Value) -> Result<EditOutcome, String> {
    let new = get_str(args, "new_content")
        .or_else(|| get_str(args, "new_string"))
        .or_else(|| get_str(args, "content"))
        .ok_or_else(|| "replace_lines requires 'new_string' (or 'new_content') - the replacement text".to_string())?;

    let start_line = get_usize(args, "start_line");
    let end_line = get_usize(args, "end_line");

    if start_line.is_none() && end_line.is_none() {
        // Line range derived from a unique expected_content match.
        let expected = get_str(args, "expected_content").ok_or_else(|| {
            "replace_lines requires 'start_line'+'end_line' or 'expected_content'".to_string()
        })?;
        let nl = detect_newline(content);
        let mut new_adapted = adapt_newlines(new, nl);
        let (offset, matched_len) = find_unique(content, expected)?;
        // If the match is followed by a line break, keep it after the new text.
        let after = offset + matched_len;
        if !new_adapted.is_empty()
            && after < content.len()
            && (content[after..].starts_with('\n') || content[after..].starts_with("\r\n"))
            && !new_adapted.ends_with('\n')
        {
            new_adapted.push_str(newline_str(nl));
        }
        let starts = line_starts(content);
        let start_line = line_number_at(&starts, offset);
        let match_end = (offset + matched_len).saturating_sub(1);
        let end_line_old = line_number_at(&starts, match_end.min(content.len().saturating_sub(1)));
        let removed_lines = if matched_len == 0 {
            0
        } else {
            end_line_old.saturating_sub(start_line) + 1
        };
        let added_lines = str_line_count(&new_adapted);
        let mut result = content.to_string();
        result.replace_range(offset..offset + matched_len, &new_adapted);
        return Ok(make_outcome(
            "replace_lines",
            result,
            offset,
            added_lines,
            removed_lines,
        ));
    }

    // Line-range mode: expected_content is optional validation; without it
    // the range snaps outward to statement boundaries.
    let mut start_line = start_line.ok_or_else(|| {
        "replace_lines by lines requires 'start_line'".to_string()
    })?;
    let mut end_line = end_line.unwrap_or(start_line);
    if end_line < start_line {
        std::mem::swap(&mut start_line, &mut end_line);
    }
    let starts = line_starts(content);
    let (s_line, e_line, note) =
        resolve_line_range(content, &starts, start_line, end_line, args)?;

    let nl = detect_newline(content);
    let mut new_adapted = adapt_newlines(new, nl);
    let (s, e) = line_range_bytes(content, &starts, s_line, e_line)?;
    // Preserve the line terminator of the replaced range when it had one.
    if !new_adapted.is_empty()
        && e > s
        && content.as_bytes()[e - 1] == b'\n'
        && !new_adapted.ends_with('\n')
    {
        new_adapted.push_str(newline_str(nl));
    }

    let mut result = content.to_string();
    result.replace_range(s..e, &new_adapted);
    let added_lines = str_line_count(&new_adapted);
    let removed_lines = e_line - s_line + 1;
    let mut outcome = make_outcome("replace_lines", result, s, added_lines, removed_lines);
    outcome.range_note = note;
    Ok(outcome)
}

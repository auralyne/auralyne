//! Exact, line-aware file editing engine for Auralyne.
//!
//! Pure functions only: no database or Tauri state. Everything operates on
//! the file content as an exact string so whitespace, indentation, line
//! endings (LF/CRLF), empty lines, Unicode and BOM are preserved byte-for-byte
//! outside the edited region.

use sha2::{Digest, Sha256};
use std::path::{Component, Path};

pub const HASH_PREFIX: &str = "sha256:";

/// SHA-256 hash of the exact file content, prefixed for readability.
/// Returned by read_file and accepted back as `expected_hash` by edit_file
/// so edits fail when the file changed on disk since it was read.
pub fn content_hash(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    format!("{}{:x}", HASH_PREFIX, hasher.finalize())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Newline {
    Lf,
    Crlf,
}

pub(crate) fn detect_newline(content: &str) -> Newline {
    if content.contains("\r\n") {
        Newline::Crlf
    } else {
        Newline::Lf
    }
}

pub(crate) fn newline_str(nl: Newline) -> &'static str {
    match nl {
        Newline::Lf => "\n",
        Newline::Crlf => "\r\n",
    }
}

/// Convert `\n`/`\r\n` inside model-provided text to the file's newline style.
pub(crate) fn adapt_newlines(text: &str, nl: Newline) -> String {
    match nl {
        Newline::Lf => text.replace("\r\n", "\n"),
        Newline::Crlf => {
            let mut out = String::with_capacity(text.len() + 8);
            let mut chars = text.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    out.push('\r');
                    out.push('\n');
                    chars.next();
                } else if c == '\n' {
                    out.push_str("\r\n");
                } else {
                    out.push(c);
                }
            }
            out
        }
    }
}

/// Byte offset of the start of each line. A trailing newline does not create
/// a phantom extra line: "a\n" is 1 line, "a\n\n" is 2 lines.
pub(crate) fn line_starts(content: &str) -> Vec<usize> {
    if content.is_empty() {
        return Vec::new();
    }
    let mut starts = vec![0usize];
    for (i, b) in content.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    if starts.last() == Some(&content.len()) {
        starts.pop();
    }
    starts
}

pub(crate) fn line_count(content: &str) -> usize {
    line_starts(content).len()
}

/// Number of lines spanned by a string fragment.
pub(crate) fn str_line_count(s: &str) -> usize {
    if s.is_empty() {
        return 0;
    }
    let n = s.split('\n').count();
    if s.ends_with('\n') {
        n - 1
    } else {
        n
    }
}

/// 1-based line number containing byte `offset`.
pub(crate) fn line_number_at(starts: &[usize], offset: usize) -> usize {
    match starts.binary_search(&offset) {
        Ok(idx) => idx + 1,
        Err(idx) => idx,
    }
}

/// Byte range [start, end) covering 1-based lines `start_line..=end_line`,
/// including the line terminator of `end_line` when present.
pub(crate) fn line_range_bytes(
    content: &str,
    starts: &[usize],
    start_line: usize,
    end_line: usize,
) -> Result<(usize, usize), String> {
    let total = starts.len();
    if start_line < 1 || end_line < start_line || end_line > total {
        return Err(format!(
            "Invalid line range {}-{}: file has {} line(s). Line numbers are 1-based and inclusive.",
            start_line, end_line, total
        ));
    }
    let start = starts[start_line - 1];
    let end = if end_line < total {
        starts[end_line]
    } else {
        content.len()
    };
    Ok((start, end))
}

/// Line text without its terminator.
pub(crate) fn strip_terminator(slice: &str) -> &str {
    let s = slice.strip_suffix('\n').unwrap_or(slice);
    s.strip_suffix('\r').unwrap_or(s)
}

/// Verify that `expected` matches the current content of lines
/// `start_line..=end_line` exactly (whitespace preserved, line-ending style ignored).
pub(crate) fn verify_expected_range(
    content: &str,
    starts: &[usize],
    start_line: usize,
    end_line: usize,
    expected: &str,
) -> Result<(), String> {
    let (s, e) = line_range_bytes(content, starts, start_line, end_line)?;
    let actual = &content[s..e];
    let mut actual_lines: Vec<&str> = actual.split('\n').map(strip_terminator).collect();
    // A trailing newline produces a phantom empty last element.
    if actual.ends_with('\n') && !actual_lines.is_empty() {
        actual_lines.pop();
    }
    let expected_lines: Vec<&str> = expected.split('\n').map(strip_terminator).collect();
    let expected_lines = if expected.ends_with('\n') && !expected_lines.is_empty() {
        &expected_lines[..expected_lines.len() - 1]
    } else {
        &expected_lines[..]
    };
    if actual_lines.as_slice() == expected_lines {
        return Ok(());
    }
    // Tolerant fallbacks: models often drop trailing whitespace or
    // indentation when copying expected_content. Accept the range if the
    // lines match after trimming (the line range is already explicit).
    if actual_lines.len() == expected_lines.len()
        && actual_lines
            .iter()
            .zip(expected_lines.iter())
            .all(|(a, b)| a.trim_end() == b.trim_end())
    {
        return Ok(());
    }
    if actual_lines.len() == expected_lines.len()
        && actual_lines
            .iter()
            .zip(expected_lines.iter())
            .all(|(a, b)| a.trim() == b.trim())
    {
        return Ok(());
    }
    let mut preview = String::new();
    let max = actual_lines.len().min(40);
    for (i, l) in actual_lines.iter().take(max).enumerate() {
        preview.push_str(&format!("{:>5} | {}\n", start_line + i, l));
    }
    if actual_lines.len() > max {
        preview.push_str(&format!("... ({} more lines)\n", actual_lines.len() - max));
    }
    Err(format!(
        "expected_content does not match current file content for lines {}-{} ({} lines). \
         Line numbers may have shifted - re-read the file and copy expected_content exactly.\n\
         Actual content:\n{}",
        start_line,
        end_line,
        actual_lines.len(),
        preview
    ))
}

/// Locate `needle` in `content`. Returns (byte offset, matched byte length).
/// When the file uses CRLF and the needle only uses LF, a CRLF variant is
/// tried as fallback so models can copy text from the numbered read output.
pub(crate) fn find_unique(content: &str, needle: &str) -> Result<(usize, usize), String> {
    if needle.is_empty() {
        return Err("Search text is empty".to_string());
    }
    let matches: Vec<(usize, usize)> = content
        .match_indices(needle)
        .map(|(i, m)| (i, m.len()))
        .collect();
    if matches.len() == 1 {
        return Ok(matches[0]);
    }
    if matches.len() > 1 {
        let starts = line_starts(content);
        let lines: Vec<usize> = matches
            .iter()
            .map(|(o, _)| line_number_at(&starts, *o))
            .collect();
        return Err(format!(
            "Text matches {} locations (lines {}). It must match exactly once - \
             include more surrounding context, or set replace_all=true.",
            matches.len(),
            lines
                .iter()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    // Fallback: LF needle against CRLF file.
    if detect_newline(content) == Newline::Crlf && !needle.contains('\r') {
        let crlf = needle.replace('\n', "\r\n");
        let matches: Vec<(usize, usize)> = content
            .match_indices(&crlf)
            .map(|(i, m)| (i, m.len()))
            .collect();
        if matches.len() == 1 {
            return Ok(matches[0]);
        }
        if matches.len() > 1 {
            return Err(format!(
                "Text matches {} locations in the file. It must match exactly once - \
                 include more surrounding context, or set replace_all=true.",
                matches.len()
            ));
        }
    }
    // Last resort: whole-line fuzzy match ignoring per-line whitespace.
    // Covers models that strip trailing spaces or indentation when copying.
    if let Ok(hit) = find_loose(content, needle) {
        return Ok(hit);
    }
    Err(
        "Text not found in file. Copy old_string EXACTLY from read_file output \
         (without the line numbers), preserving all whitespace and indentation."
            .to_string(),
    )
}

/// Locate all occurrences; returns (offset, len) pairs, same CRLF fallback.
pub(crate) fn find_all(content: &str, needle: &str) -> Result<Vec<(usize, usize)>, String> {
    if needle.is_empty() {
        return Err("Search text is empty".to_string());
    }
    let mut matches: Vec<(usize, usize)> = content
        .match_indices(needle)
        .map(|(i, m)| (i, m.len()))
        .collect();
    if matches.is_empty() && detect_newline(content) == Newline::Crlf && !needle.contains('\r') {
        let crlf = needle.replace('\n', "\r\n");
        matches = content
            .match_indices(&crlf)
            .map(|(i, m)| (i, m.len()))
            .collect();
    }
    if matches.is_empty() {
        return Err(
            "Text not found in file. Copy old_string EXACTLY from read_file output \
             (without the line numbers), preserving all whitespace and indentation."
                .to_string(),
        );
    }
    Ok(matches)
}

/// Remove " 42 | " style line-number prefixes that models sometimes paste
/// back from read_file output. Only strips when EVERY line matches the
/// pattern AND the numbers form a consecutive sequence (multi-line) or the
/// line had leading padding (single-line) - so legitimate content like
/// "2024 | sales" in a CSV is preserved.
fn strip_line_number_prefixes(text: &str) -> String {
    let raw_lines: Vec<&str> = text.split('\n').collect();
    let mut nums: Vec<u64> = Vec::with_capacity(raw_lines.len());
    let mut stripped: Vec<String> = Vec::with_capacity(raw_lines.len());
    let mut all_match = !raw_lines.is_empty();
    for l in &raw_lines {
        let t = l.trim_start_matches('\t').trim_start_matches(' ');
        let bytes = t.as_bytes();
        let mut i = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == 0 {
            all_match = false;
            break;
        }
        let digits = &t[..i];
        let rest = t[i..].trim_start();
        if !rest.starts_with('|') {
            all_match = false;
            break;
        }
        let after = rest[1..].strip_prefix(' ').unwrap_or(&rest[1..]);
        match digits.parse::<u64>() {
            Ok(n) => nums.push(n),
            Err(_) => {
                all_match = false;
                break;
            }
        }
        stripped.push(after.to_string());
    }
    if !all_match || stripped.is_empty() {
        return text.to_string();
    }
    if nums.len() > 1 {
        for w in nums.windows(2) {
            if w[1] != w[0] + 1 {
                return text.to_string();
            }
        }
    } else {
        let first = raw_lines[0];
        let trimmed = first.trim_start_matches(|c| c == ' ' || c == '\t');
        if trimmed.len() == first.len() {
            return text.to_string();
        }
    }
    stripped.join("\n")
}

/// Sanitize model-provided string fields: strip read_file "N |" prefixes.
pub(crate) fn sanitize_args(args: &serde_json::Value) -> serde_json::Value {
    const KEYS: &[&str] = &[
        "old_string",
        "old_text",
        "expected_content",
        "new_string",
        "new_text",
        "new_content",
        "content",
        "anchor",
    ];
    let mut out = args.clone();
    if let Some(obj) = out.as_object_mut() {
        for k in KEYS {
            if let Some(v) = obj.get(*k).and_then(|v| v.as_str()) {
                let cleaned = strip_line_number_prefixes(v);
                if cleaned != v {
                    obj.insert(k.to_string(), serde_json::Value::String(cleaned));
                }
            }
        }
        // expected_hash often arrives polluted with the model's own
        // commentary ("sha256:abc…** (Wait, the hash from read_file…)").
        // Keep only the hex digest so the stale-hash check compares real
        // data instead of a guaranteed-mismatch string.
        if let Some(v) = obj.get("expected_hash").and_then(|v| v.as_str()) {
            let cleaned = clean_expected_hash(v);
            if cleaned != v {
                obj.insert(
                    "expected_hash".to_string(),
                    serde_json::Value::String(cleaned),
                );
            }
        }
    }
    out
}

/// Reduce an expected_hash value to "sha256:" + leading hex digits (or a
/// bare hex digest). Anything after the first non-hex character - model
/// commentary, ellipses, markdown - is dropped.
fn clean_expected_hash(raw: &str) -> String {
    let s = raw.trim();
    let lower = s.to_lowercase();
    let hex_start = lower
        .find("sha256:")
        .map(|i| i + "sha256:".len())
        .unwrap_or(0);
    let prefix = if hex_start > 0 { "sha256:" } else { "" };
    let hex_len = s[hex_start..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .take(64)
        .count();
    if hex_len == 0 {
        return s.to_string();
    }
    // Byte length of the kept hex prefix (all ASCII, so chars == bytes).
    format!("{}{}", prefix, &s[hex_start..hex_start + hex_len])
}

/// Fuzzy fallback for find_unique: match the needle line-by-line ignoring
/// leading/trailing whitespace per line. Only whole-line matches are
/// considered. Returns the byte span covering the matched lines (excluding
/// the final line terminator so it is preserved).
fn find_loose(content: &str, needle: &str) -> Result<(usize, usize), String> {
    let v: Vec<&str> = needle.split('\n').map(strip_terminator).collect();
    let nlines: &[&str] = if needle.ends_with('\n') && !v.is_empty() {
        &v[..v.len() - 1]
    } else {
        &v[..]
    };
    if nlines.is_empty() {
        return Err("empty".to_string());
    }
    let starts = line_starts(content);
    let total = starts.len();
    if nlines.len() > total {
        return Err("empty".to_string());
    }
    let mut clines: Vec<(usize, usize, &str)> = Vec::with_capacity(total);
    for (i, &st) in starts.iter().enumerate() {
        let mut e = if i + 1 < total {
            starts[i + 1]
        } else {
            content.len()
        };
        if e > st && content.as_bytes()[e - 1] == b'\n' {
            e -= 1;
        }
        if e > st && content.as_bytes()[e - 1] == b'\r' {
            e -= 1;
        }
        clines.push((st, e, strip_terminator(&content[st..e])));
    }
    let mut hits: Vec<(usize, usize)> = Vec::new();
    'outer: for i in 0..=(total - nlines.len()) {
        for (j, nl) in nlines.iter().enumerate() {
            if clines[i + j].2.trim() != nl.trim() {
                continue 'outer;
            }
        }
        hits.push((clines[i].0, clines[i + nlines.len() - 1].1 - clines[i].0));
    }
    match hits.len() {
        1 => Ok(hits[0]),
        0 => Err("no loose match".to_string()),
        _ => {
            let lines: Vec<usize> = hits
                .iter()
                .map(|(o, _)| line_number_at(&starts, *o))
                .collect();
            Err(format!(
                "Text matches {} locations (lines {}) ignoring whitespace. It must match exactly once.",
                hits.len(),
                lines.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(", ")
            ))
        }
    }
}

pub(crate) fn get_str<'a>(args: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str())
}

pub(crate) fn get_usize(args: &serde_json::Value, key: &str) -> Option<usize> {
    args.get(key).and_then(|v| v.as_u64()).map(|v| v as usize)
}

/// Result of a successful edit.
pub struct EditOutcome {
    pub new_content: String,
    pub operation: &'static str,
    /// 1-based range in the NEW file covering the written text
    /// (for pure deletions, the line where content was removed).
    pub start_line: usize,
    pub end_line: usize,
    pub lines_added: i64,
    pub lines_removed: i64,
    pub total_lines: usize,
    pub new_hash: String,
    /// True when expected_hash did not match the file at edit time. The edit
    /// still applied because old_string/expected_content verify the target
    /// region exactly; surfaced as a warning to the model.
    pub hash_stale: bool,
}

impl std::fmt::Debug for EditOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditOutcome")
            .field("operation", &self.operation)
            .field("start_line", &self.start_line)
            .field("end_line", &self.end_line)
            .field("lines_added", &self.lines_added)
            .field("lines_removed", &self.lines_removed)
            .field("total_lines", &self.total_lines)
            .field("new_hash", &self.new_hash)
            .finish()
    }
}

/// Build the outcome after a splice. `offset` is the byte position in the NEW
/// content where the change begins, `added_lines` the number of lines the new
/// text spans, `removed_lines` the number of old-file lines removed.
pub(crate) fn make_outcome(
    operation: &'static str,
    new_content: String,
    offset: usize,
    added_lines: usize,
    removed_lines: usize,
) -> EditOutcome {
    let total = line_count(&new_content);
    let new_hash = content_hash(&new_content);
    if new_content.is_empty() {
        return EditOutcome {
            new_content,
            operation,
            start_line: 1,
            end_line: 0,
            lines_added: 0,
            lines_removed: removed_lines as i64,
            total_lines: total,
            new_hash,
            hash_stale: false,
        };
    }
    let starts = line_starts(&new_content);
    let start_line = line_number_at(&starts, offset.min(new_content.len()));
    let end_line = if added_lines == 0 {
        start_line.saturating_sub(1).max(1)
    } else {
        start_line + added_lines - 1
    };
    EditOutcome {
        new_content,
        operation,
        start_line,
        end_line,
        lines_added: added_lines as i64,
        lines_removed: removed_lines as i64,
        total_lines: total,
        new_hash,
        hash_stale: false,
    }
}

/// Apply an edit described by tool-call `args` to `content`.
///
/// Schema (all keys optional except those required per operation):
/// - operation: "replace" | "insert" | "delete" | "replace_lines"
///   (absent + old_string/old_text => legacy "replace")
/// - old_string / old_text: exact text to find
/// - new_string / new_text / content: replacement or inserted text
/// - replace_all: bool (default false: exactly one match required)
/// - anchor + position ("before"|"after"): insert relative to exact text
/// - line: 1-based line number, insert BEFORE it (total+1 = append at end)
/// - at: "start" | "end"
/// - start_line / end_line: 1-based inclusive line range
/// - expected_content: exact current text of the line range (required for
///   delete-by-lines and replace_lines)
/// - new_content: replacement text for replace_lines
/// - expected_hash: sha256 hash from read_file; a mismatch is reported as a
///   warning (the edit still applies - old_string/expected_content are the
///   real verification), not a hard failure.
mod ops;
mod io;
mod runner;
#[cfg(test)]
mod tests;

pub(crate) use ops::*;
pub use io::*;
pub use runner::*;



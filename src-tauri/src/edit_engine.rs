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
    // Last resort: punctuation-insensitive per-line compare. Models drop
    // (),{},,,;'" when copying blocks; the explicit line range already
    // pins the location, so a normalized match is enough to confirm it.
    let expected_alnum: usize = expected_lines
        .iter()
        .map(|l| l.chars().filter(|c| c.is_alphanumeric()).count())
        .sum();
    if expected_alnum >= 8
        && actual_lines.len() == expected_lines.len()
        && actual_lines
            .iter()
            .zip(expected_lines.iter())
            .all(|(a, b)| {
                let ka = alnum_key(a);
                !ka.is_empty() && ka == alnum_key(b)
            })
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
    // Ambiguity errors are propagated so the model learns the text matches
    // several places instead of a misleading "not found".
    match find_loose(content, needle) {
        Ok(hit) => return Ok(hit),
        Err(e) if e.contains("locations") => return Err(e),
        _ => {}
    }
    // Punctuation-insensitive fallback: models also drop (),{},,,;'" and
    // operators when copying. Alphanumeric-only line compare, still
    // requiring a unique whole-line-sequence match.
    match find_loose_punct(content, needle) {
        Ok(hit) => return Ok(hit),
        Err(e) if e.contains("locations") => return Err(e),
        _ => {}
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

/// Alphanumeric-only key of a line: drops every non-alphanumeric char so
/// punctuation mangling (dropped parens, commas, quotes, operators) does not
/// affect the comparison. Case is preserved.
fn alnum_key(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LooseMode {
    /// Whole-line match ignoring leading/trailing whitespace.
    Trim,
    /// Whole-line match on alphanumeric chars only (punctuation-insensitive).
    Alnum,
}

/// Fuzzy fallback for find_unique/find_all: match the needle line-by-line.
/// Only whole-line matches are considered. Returns the byte span covering
/// the matched lines (excluding the final line terminator so it is
/// preserved).
fn find_loose_mode(content: &str, needle: &str, mode: LooseMode) -> Result<(usize, usize), String> {
    let v: Vec<&str> = needle.split('\n').map(strip_terminator).collect();
    let nlines: &[&str] = if needle.ends_with('\n') && !v.is_empty() {
        &v[..v.len() - 1]
    } else {
        &v[..]
    };
    if nlines.is_empty() {
        return Err("empty".to_string());
    }
    // Safety floor for the punctuation-insensitive mode: a tiny needle like
    // "x=1" could normalize onto unrelated lines. Require enough surviving
    // alphanumeric content to make a unique whole-sequence match meaningful.
    if mode == LooseMode::Alnum {
        let alnum_total: usize = nlines
            .iter()
            .map(|l| l.chars().filter(|c| c.is_alphanumeric()).count())
            .sum();
        if alnum_total < 4 {
            return Err("needle too small for punctuation-insensitive match".to_string());
        }
    }
    let starts = line_starts(content);
    let total = starts.len();
    if nlines.len() > total {
        return Err("empty".to_string());
    }
    let mut clines: Vec<(usize, usize, String)> = Vec::with_capacity(total);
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
        let text = strip_terminator(&content[st..e]);
        clines.push((st, e, line_key(text, mode)));
    }
    let nkeys: Vec<String> = nlines.iter().map(|l| line_key(l, mode)).collect();
    let mut hits: Vec<(usize, usize)> = Vec::new();
    'outer: for i in 0..=(total - nlines.len()) {
        for (j, nk) in nkeys.iter().enumerate() {
            if clines[i + j].2 != *nk {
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

fn line_key(s: &str, mode: LooseMode) -> String {
    match mode {
        LooseMode::Trim => s.trim().to_string(),
        LooseMode::Alnum => alnum_key(s),
    }
}

fn find_loose(content: &str, needle: &str) -> Result<(usize, usize), String> {
    find_loose_mode(content, needle, LooseMode::Trim)
}

fn find_loose_punct(content: &str, needle: &str) -> Result<(usize, usize), String> {
    find_loose_mode(content, needle, LooseMode::Alnum)
}

pub(crate) fn get_str<'a>(args: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str())
}

pub(crate) fn get_usize(args: &serde_json::Value, key: &str) -> Option<usize> {
    args.get(key).and_then(|v| v.as_u64()).map(|v| v as usize)
}

/// What a `{` opens — expression (dict/set/object/struct literal) or block
/// (function/if/for body). `(`/ `[` are always expression brackets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BraceKind {
    Paren,
    Bracket,
    ExprBrace,
    BlockBrace,
}

impl BraceKind {
    fn is_expr(self) -> bool {
        !matches!(self, BraceKind::BlockBrace)
    }
}

/// Per-line bracket depth (before the line), multi-line string state and
/// the code region of each line (comments excluded). Used by
/// snap_line_range to detect statements spanning several lines.
struct LineDepths {
    /// Expression depth (unclosed `(`, `[`, expression `{`) at the start of
    /// each line. Block braces do NOT count — a line inside `fn f() {` is a
    /// new statement, not a continuation.
    depth: Vec<i32>,
    /// True when the line begins inside a multi-line string literal.
    in_str: Vec<bool>,
    /// Byte range (start, end) of the line's code with comments excluded;
    /// None for blank or comment-only lines.
    code: Vec<Option<(usize, usize)>>,
    /// 0-based index of the nearest previous line that has code — lets
    /// continuation checks look past comment/blank lines.
    prev_code: Vec<Option<usize>>,
    /// When the line's first code byte is `}`, the brace kind it closes —
    /// expression close → continuation, block close → boundary.
    first_close: Vec<Option<BraceKind>>,
    /// When the line's last code byte is `{`, whether it opens an
    /// expression (dict literal) or a block (function body).
    eol_brace: Vec<Option<BraceKind>>,
}

/// Decide whether a `{` opens an expression or a block. `before` is the code
/// text preceding the `{` (same line, or the previous code line for
/// Allman-style `{` on its own line).
fn brace_opens_expr(before: &str) -> bool {
    let t = before.trim_end();
    let Some(last) = t.chars().last() else {
        return true;
    };
    // `f() {`, `if (x) {`, `} else if (y) {`, `x => {`, `|| {` → block.
    if matches!(last, ')' | ']' | '>' | '|') {
        return false;
    }
    // `; {` starts a bare block; `= {`, `({`, `, {`, `[ {`, `: {`, `? {`…
    // are literals.
    if last == ';' {
        return false;
    }
    if matches!(
        last,
        '=' | '(' | '[' | ',' | ':' | '+' | '-' | '*' | '/' | '%' | '<' | '!' | '&' | '^'
            | '~' | '?'
    ) {
        return true;
    }
    // Word-level checks: `else {`, `try {`, `unsafe {`, `move {`… → block.
    let last_word = t
        .split_whitespace()
        .next_back()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
    if matches!(
        last_word,
        "else" | "try" | "catch" | "finally" | "do" | "then" | "unsafe" | "async" | "move"
            | "loop" | "defer" | "guard" | "static" | "synchronized" | "init" | "deinit"
            | "get" | "set" | "willSet" | "didSet"
    ) {
        return false;
    }
    // Statement-leading keywords → block: `if x {`, `struct S {`,
    // `impl T {`, `match x {`, `fn f() {` (Go has no parens)…
    let first_word = t
        .split_whitespace()
        .find(|w| w.chars().any(|c| c.is_alphanumeric()))
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
    if matches!(
        first_word,
        "if" | "elif" | "else" | "for" | "while" | "fn" | "func" | "def" | "class" | "struct"
            | "enum" | "union" | "trait" | "impl" | "mod" | "match" | "switch" | "select"
            | "loop" | "try" | "catch" | "finally" | "do" | "with" | "except" | "case"
            | "type" | "typedef" | "extern" | "namespace" | "interface" | "extension"
            | "protocol" | "defer" | "guard" | "async" | "unsafe" | "static" | "synchronized"
            | "package" | "init" | "deinit"
    ) {
        return false;
    }
    // Anything else (`Foo {`, `return {`, `yield {`) → expression literal.
    true
}

/// Scan `content` line by line tracking expression-bracket depth outside
/// strings and comments. Handles `'…'`, `"…"`, `'''…'''`, `"""…"""`,
/// `` `…` `` (JS templates), `#` comments (unless preceded by `.` —
/// `this.#x`) and full-line `//` comments. Single/double-quoted strings only
/// count when closed on the same line, so Rust lifetimes (`'a`) and
/// apostrophes do not swallow the rest of the line.
fn compute_line_depths(content: &str) -> LineDepths {
    #[derive(Clone, Copy, PartialEq)]
    enum Multi {
        Triple(u8),
        Backtick,
    }
    let lines: Vec<&str> = content.lines().collect();
    let mut depth = 0i32;
    let mut multi: Option<Multi> = None;
    // Brace stack for `}`-close-kind lookups; expr_depth mirrors the count
    // of expression openers currently on it.
    let mut stack: Vec<BraceKind> = Vec::new();
    let mut depths = Vec::new();
    let mut instr = Vec::new();
    let mut codes: Vec<Option<(usize, usize)>> = Vec::new();
    let mut prev_code: Vec<Option<usize>> = Vec::new();
    let mut first_close: Vec<Option<BraceKind>> = Vec::new();
    let mut eol_brace: Vec<Option<BraceKind>> = Vec::new();
    let mut last_code_idx: Option<usize> = None;

    for (li, line) in lines.iter().enumerate() {
        depths.push(depth);
        instr.push(multi.is_some());
        prev_code.push(last_code_idx);
        let b = line.as_bytes();
        let mut i = 0usize;
        let mut comment_at: Option<usize> = None;
        let mut first_code_pos: Option<usize> = None;
        let mut last_brace_push: Option<(usize, BraceKind)> = None;
        let mut close_kind: Option<BraceKind> = None;

        if let Some(m) = multi {
            // Find where the multi-line string ends on this line; scanning
            // resumes AFTER the delimiter so trailing code still counts.
            let mut j = 0usize;
            let mut close_end: Option<usize> = None;
            match m {
                Multi::Triple(q) => {
                    while j + 2 < b.len() {
                        if b[j] == b'\\' {
                            j += 2;
                            continue;
                        }
                        if b[j] == q && b[j + 1] == q && b[j + 2] == q {
                            close_end = Some(j + 3);
                            break;
                        }
                        j += 1;
                    }
                }
                Multi::Backtick => {
                    while j < b.len() {
                        if b[j] == b'\\' {
                            j += 2;
                            continue;
                        }
                        if b[j] == b'`' {
                            close_end = Some(j + 1);
                            break;
                        }
                        j += 1;
                    }
                }
            }
            match close_end {
                Some(end) => {
                    multi = None;
                    i = end;
                }
                None => {
                    // The whole line is string content.
                    codes.push(None);
                    first_close.push(None);
                    eol_brace.push(None);
                    continue;
                }
            }
        }
        while i < b.len() {
            let c = b[i];
            // '#' comment — but not `this.#x` style private fields.
            if c == b'#' && (i == 0 || b[i - 1] != b'.') {
                comment_at = Some(i);
                break;
            }
            // '//' comment only when it is the first non-whitespace token.
            if c == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
                if b[..i].iter().all(|&x| x == b' ' || x == b'\t') {
                    comment_at = Some(i);
                    break;
                }
            }
            if first_code_pos.is_none() && !c.is_ascii_whitespace() {
                first_code_pos = Some(i);
            }
            // Triple-quoted strings enter multi-line state.
            if (c == b'\'' || c == b'"') && i + 2 < b.len() && b[i + 1] == c && b[i + 2] == c {
                multi = Some(Multi::Triple(c));
                i += 3;
                // Try to close on the same line.
                while i < b.len() {
                    if b[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if b[i] == c && i + 2 < b.len() && b[i + 1] == c && b[i + 2] == c {
                        i += 3;
                        multi = None;
                        break;
                    }
                    i += 1;
                }
                if multi.is_some() {
                    i = b.len();
                }
                continue;
            }
            if c == b'`' {
                multi = Some(Multi::Backtick);
                i += 1;
                while i < b.len() {
                    if b[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if b[i] == b'`' {
                        i += 1;
                        multi = None;
                        break;
                    }
                    i += 1;
                }
                if multi.is_some() {
                    i = b.len();
                }
                continue;
            }
            // Single-line '…' / "…" — only when a closing quote exists later
            // on the same line (avoids Rust lifetimes / apostrophes).
            if c == b'\'' || c == b'"' {
                let mut j = i + 1;
                let mut closed = false;
                while j < b.len() {
                    if b[j] == b'\\' {
                        j += 2;
                        continue;
                    }
                    if b[j] == c {
                        closed = true;
                        break;
                    }
                    j += 1;
                }
                if closed {
                    i = j + 1;
                } else {
                    i += 1;
                }
                continue;
            }
            match c {
                b'(' => {
                    stack.push(BraceKind::Paren);
                    depth += 1;
                }
                b'[' => {
                    stack.push(BraceKind::Bracket);
                    depth += 1;
                }
                b'{' => {
                    // `before` = code text preceding the brace on this line;
                    // for a `{` that opens the line's code, look back through
                    // previous code lines (Allman style).
                    let mut before = line[..i].trim().to_string();
                    let mut hops = 0;
                    while (before.is_empty() || before.chars().all(|c| "{};".contains(c)))
                        && hops < 8
                    {
                        hops += 1;
                        let next = match prev_code[li] {
                            Some(p) => codes[p].map(|(ps, pe)| lines[p][ps..pe].trim().to_string()),
                            None => None,
                        };
                        match next {
                            Some(text) => before = text,
                            None => break,
                        }
                    }
                    let kind = if brace_opens_expr(&before) {
                        BraceKind::ExprBrace
                    } else {
                        BraceKind::BlockBrace
                    };
                    if kind.is_expr() {
                        depth += 1;
                    }
                    stack.push(kind);
                    last_brace_push = Some((i, kind));
                }
                b')' => {
                    while let Some(k) = stack.pop() {
                        if k.is_expr() {
                            depth -= 1;
                        }
                        if k == BraceKind::Paren {
                            break;
                        }
                    }
                }
                b']' => {
                    while let Some(k) = stack.pop() {
                        if k.is_expr() {
                            depth -= 1;
                        }
                        if k == BraceKind::Bracket {
                            break;
                        }
                    }
                }
                b'}' => {
                    let mut closed = None;
                    while let Some(k) = stack.pop() {
                        if k.is_expr() {
                            depth -= 1;
                        }
                        if matches!(k, BraceKind::ExprBrace | BraceKind::BlockBrace) {
                            closed = Some(k);
                            break;
                        }
                    }
                    if first_code_pos == Some(i) {
                        close_kind = closed;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        // Code region = non-whitespace span before any comment.
        let region_end = comment_at.unwrap_or(b.len());
        let mut s = 0usize;
        let mut e = region_end;
        while s < e && (b[s] == b' ' || b[s] == b'\t') {
            s += 1;
        }
        while e > s && (b[e - 1] == b' ' || b[e - 1] == b'\t') {
            e -= 1;
        }
        let code = if s < e { Some((s, e)) } else { None };
        if code.is_some() {
            last_code_idx = Some(li);
        }
        // EOL brace: last code byte is the `{` we pushed.
        let eol = match (code, last_brace_push) {
            (Some((_, pe)), Some((pos, kind))) if pos == pe - 1 => Some(kind),
            _ => None,
        };
        codes.push(code);
        first_close.push(close_kind);
        eol_brace.push(eol);
    }
    LineDepths {
        depth: depths,
        in_str: instr,
        code: codes,
        prev_code,
        first_close,
        eol_brace,
    }
}

/// Keywords that open a block — a line ending in `:` after one of these is a
/// header, not a continued expression (`def f():` vs `x = d['a':`).
fn is_block_header(line: &str) -> bool {
    let first = line
        .trim_start()
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
        .trim_end_matches(':');
    matches!(
        first,
        "if" | "elif"
            | "else"
            | "for"
            | "while"
            | "def"
            | "class"
            | "with"
            | "try"
            | "except"
            | "finally"
            | "match"
            | "case"
            | "async"
            | "lambda"
    )
}

/// Words that leave a statement unfinished when they end a line
/// (`x = a and`, `return`, `yield from`-style continuations).
fn ends_with_cont_keyword(line_trimmed: &str) -> bool {
    let token = line_trimmed
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_end_matches(|c: char| {
            matches!(c, ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '>' | '"' | '\'')
        });
    matches!(
        token,
        "and" | "or"
            | "if"
            | "else"
            | "for"
            | "in"
            | "is"
            | "not"
            | "lambda"
            | "await"
            | "yield"
            | "return"
            | "raise"
            | "assert"
            | "del"
            | "global"
            | "nonlocal"
            | "import"
            | "from"
            | "as"
            | "with"
            | "do"
    )
}

/// Does 1-based line `i` continue the statement started above it?
fn line_continues(
    lines: &[&str],
    scans: &LineDepths,
    i: usize,
) -> bool {
    if i <= 1 || i > lines.len() {
        return false;
    }
    // A line starting inside a multi-line string is literal text.
    if scans.in_str[i - 1] {
        return false;
    }
    // Inside unclosed brackets the line is part of the expression.
    if scans.depth[i - 1] > 0 {
        return true;
    }
    // Comment-only lines carry no code — skip their "first byte" check.
    if let Some((s, _)) = scans.code[i - 1] {
        match lines[i - 1].as_bytes()[s] as char {
            // `)`/`]` and separators/operators → continuation.
            ')' | ']' | ',' | '.' | '+' | '-' | '*' | '/' | '%' | '<' | '>' | '=' | '!'
            | '&' | '|' | '^' | '~' | '?' | ':' => return true,
            // `}` continues only when it closes an expression brace (dict/
            // object literal); closing a block is a statement boundary.
            '}' => {
                return scans.first_close[i - 1]
                    .map(|k| k.is_expr())
                    .unwrap_or(false);
            }
            _ => {}
        }
    }
    // Look at the nearest previous line that actually has code — comment
    // and blank lines in between do not break a continued statement.
    let p = match scans.prev_code[i - 1] {
        Some(p) => p,
        None => return false,
    };
    let (ps, pe) = match scans.code[p] {
        Some(r) => r,
        None => return false,
    };
    let prev_code = lines[p][ps..pe].trim_end();
    let prev_bytes = prev_code.as_bytes();
    let Some(&last) = prev_bytes.last() else {
        return false;
    };
    let ch = last as char;
    match ch {
        // `:` is ambiguous: block header vs slice/dict/ternary tail.
        ':' => return !is_block_header(prev_code),
        // `{` continues only for expression braces (dict literal); a block
        // opener (`fn f() {`, `if (x) {`) starts a new statement scope.
        '{' => return scans.eol_brace[p] == Some(BraceKind::ExprBrace),
        '\\' | ',' | '(' | '[' | '+' | '-' | '*' | '/' | '%' | '<' | '>'
        | '=' | '!' | '&' | '|' | '^' | '~' | '.' | '?' => return true,
        _ => {}
    }
    // A line ending on a quote is a finished string literal, not a keyword.
    if !matches!(ch, '"' | '\'' | '`') && ends_with_cont_keyword(prev_code) {
        return true;
    }
    false
}

/// Expand a 1-based inclusive line range outward so it does not cut a
/// statement in half. Models routinely clip the first/last line of a
/// multi-line call when they only have read_file line numbers; pulling the
/// range to statement boundaries is safer than splicing mid-expression.
pub(crate) fn snap_line_range(
    content: &str,
    starts: &[usize],
    start_line: usize,
    end_line: usize,
) -> (usize, usize) {
    let total = starts.len();
    let lines: Vec<&str> = content.lines().collect();
    let scans = compute_line_depths(content);
    let mut s = start_line;
    let mut e = end_line;
    while s > 1 && line_continues(&lines, &scans, s) {
        s -= 1;
    }
    while e < total && line_continues(&lines, &scans, e + 1) {
        e += 1;
    }
    (s, e)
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
    /// Note surfaced to the model when the requested line range was
    /// auto-expanded to statement boundaries (bare start_line/end_line
    /// edits without expected_content).
    pub range_note: Option<String>,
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
            range_note: None,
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
        range_note: None,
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
/// - start_line / end_line: 1-based inclusive line range (end_line defaults
///   to start_line). For delete/replace_lines, expected_content is OPTIONAL:
///   with it the range is verified strictly; without it the range is snapped
///   outward to statement boundaries so multi-line expressions are never cut.
/// - expected_content: exact current text of the line range (required only
///   when no start_line/end_line is given)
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



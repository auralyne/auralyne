//! Code sanity fixes applied BEFORE snippets reach an executor
//! (Blender `execute_*_code`, MCP code tools, write_file/edit_file).
//!
//! Two layers:
//! - `balance` — bracket matching for ()[]{} that is string/comment
//!   aware: closes brackets left open at end-of-line headers (`for i in
//!   range(4:`) and at EOF, repairs mismatched closers (`([)]`), removes
//!   stray closers.
//! - `balance_python` — `balance` plus `fix_bare_calls`, which wraps
//!   missing call parentheses on dotted names (`math.hypot cx, cy` →
//!   `math.hypot(cx, cy)`), the most common small-model Python mangling.

pub struct FixOutcome {
    pub code: String,
    pub fixes: Vec<String>,
}

fn note(name: &str, fixes: &mut Vec<String>) {
    if !fixes.iter().any(|f| *f == name) {
        fixes.push(name.to_string());
    }
}

// ------------------------------------------------------------ scanner

#[derive(Clone, Copy)]
enum Ev {
    Open { ch: u8, line: usize },
    Close { ch: u8, pos: usize },
    Newline { pos: usize, line: usize }, // line = index of the line just ended
}

struct Scan {
    /// true = byte is real code (not inside a string/comment)
    mask: Vec<bool>,
    events: Vec<Ev>,
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Byte-level scanner: tracks (), [], {} plus # comments and Python-style
/// strings (', ", ''', """, escapes). Multi-byte UTF-8 never matches the
/// ASCII delimiters so byte indexing stays on char boundaries.
fn scan_code(code: &str) -> Scan {
    let b = code.as_bytes();
    let n = b.len();
    let mut mask = vec![false; n];
    let mut events = Vec::new();
    let mut i = 0usize;
    let mut line = 0usize;
    while i < n {
        let c = b[i];
        match c {
            b'#' => {
                // line comment — swallow to (not incl.) newline
                while i < n && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'\'' | b'"' => {
                let q = c;
                let triple = i + 2 < n && b[i + 1] == q && b[i + 2] == q;
                let qlen = if triple { 3 } else { 1 };
                i += qlen;
                while i < n {
                    if b[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if triple {
                        if i + 2 < n && b[i] == q && b[i + 1] == q && b[i + 2] == q {
                            i += 3;
                            break;
                        }
                        i += 1;
                    } else if b[i] == q {
                        i += 1;
                        break;
                    } else if b[i] == b'\n' {
                        // unterminated single-quoted string — stop at EOL
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b'(' | b'[' | b'{' => {
                mask[i] = true;
                events.push(Ev::Open { ch: c, line });
                i += 1;
            }
            b')' | b']' | b'}' => {
                mask[i] = true;
                events.push(Ev::Close { ch: c, pos: i });
                i += 1;
            }
            b'\n' => {
                mask[i] = true;
                events.push(Ev::Newline { pos: i, line });
                line += 1;
                i += 1;
            }
            _ => {
                mask[i] = true;
                i += 1;
            }
        }
    }
    Scan { mask, events }
}

fn matching_open(close: u8) -> u8 {
    match close {
        b')' => b'(',
        b']' => b'[',
        _ => b'{',
    }
}

fn matching_close(open: u8) -> u8 {
    match open {
        b'(' => b')',
        b'[' => b']',
        _ => b'}',
    }
}

/// Compound-statement keywords whose header lines may end with `:` while
/// brackets are still open — the missing closers belong right before `:`.
const BLOCK_STARTS: &[&str] = &[
    "if", "elif", "else", "for", "while", "def", "class", "try",
    "except", "finally", "with", "match", "case", "async",
];

pub fn balance(code: &str) -> FixOutcome {
    let scan = scan_code(code);
    let bytes = code.as_bytes();
    let n = bytes.len();

    // deletions: byte pos -> replacement char (None = delete)
    let mut edits: Vec<(usize, Option<u8>, &'static str)> = Vec::new();
    // insertions: byte pos -> text to insert BEFORE that pos
    let mut inserts: Vec<(usize, String, &'static str)> = Vec::new();

    #[derive(Clone, Copy)]
    struct Open {
        ch: u8,
        line: usize,
    }
    let mut stack: Vec<Open> = Vec::new();

    // For the `:`-at-EOL fix we need the line text; precompute line starts.
    let mut line_starts: Vec<usize> = vec![0];
    for (i, &c) in bytes.iter().enumerate() {
        if c == b'\n' {
            line_starts.push(i + 1);
        }
    }

    for ev in &scan.events {
        match *ev {
            Ev::Open { ch, line } => stack.push(Open { ch, line }),
            Ev::Close { ch, pos } => {
                let want_open = matching_open(ch);
                match stack.last() {
                    None => {
                        edits.push((pos, None, "removed stray closing bracket"));
                    }
                    Some(&top) if top.ch == want_open => {
                        stack.pop();
                    }
                    Some(&top) => {
                        // Mismatched closer — rewrite it to the bracket the
                        // stack actually expects, then pop.
                        let fixed = matching_close(top.ch);
                        edits.push((pos, Some(fixed), "corrected mismatched bracket"));
                        stack.pop();
                    }
                }
            }
            Ev::Newline { pos, line } => {
                if stack.is_empty() {
                    continue;
                }
                // Line that just ended: [line_starts[line] .. pos]
                let ls = line_starts.get(line).copied().unwrap_or(0);
                let le = pos.min(n);
                if le <= ls {
                    continue;
                }
                // Strip trailing comment: find first '#' in this line that
                // is real code-adjacent (comments are unmasked, '#' itself is
                // unmasked too — detect via mask? '#' byte is masked false
                // only inside strings; a '#' starting a comment is unmarked.
                // Simplest reliable check: the last non-ws char must be ':'
                // AND not inside a comment — comments run to EOL so if the
                // ':' were inside a comment the line would end with comment
                // text; we verify ':' is the last non-ws code byte by
                // requiring mask[colon_pos].)
                let mut end = le;
                while end > ls && bytes[end - 1].is_ascii_whitespace() {
                    end -= 1;
                }
                if end == ls || bytes[end - 1] != b':' {
                    continue;
                }
                let colon = end - 1;
                if colon >= n || !scan.mask[colon] {
                    continue; // ':' inside a string/comment
                }
                // Block-header keywords only (dict literals like {'a': are
                // excluded because the line doesn't start with a keyword).
                let mut wstart = ls;
                while wstart < end && (bytes[wstart] == b' ' || bytes[wstart] == b'\t') {
                    wstart += 1;
                }
                let mut wend = wstart;
                while wend < end && is_ident(bytes[wend]) {
                    wend += 1;
                }
                let word = &code[wstart..wend.min(code.len())];
                let is_block = BLOCK_STARTS.iter().any(|k| word == *k)
                    || (word == "async"
                        && code[wstart..end.min(code.len())]
                            .trim_start()
                            .starts_with("async def"));
                if !is_block {
                    continue;
                }
                // Close only PARENS opened on THIS line, innermost first.
                // `(`/`[`/`{` from earlier lines may be legitimate
                // multi-line expressions; `{`/`[` on this line may be a
                // dict/list literal that continues on the next line
                // (`for x in {'a':` is valid) — only `(` before a block
                // `:` is a near-certain missing `)`.
                let closers: String = stack
                    .iter()
                    .rev()
                    .filter(|o| o.line == line && o.ch == b'(')
                    .map(|_| ')')
                    .collect();
                if !closers.is_empty() {
                    inserts.push((colon, closers, "closed bracket before ':'"));
                    // The inserted `)`s close those `(`s for real — pop
                    // them so the EOF pass doesn't append duplicates.
                    stack.retain(|o| !(o.line == line && o.ch == b'('));
                }
            }
        }
    }

    // EOF: close whatever is still open — inserted BEFORE trailing
    // whitespace so `x = [1,2,3\n` becomes `x = [1,2,3]\n`, not `…3\n]`.
    if !stack.is_empty() {
        let closers: String = stack
            .iter()
            .rev()
            .map(|o| matching_close(o.ch) as char)
            .collect();
        let mut eof = n;
        while eof > 0 && bytes[eof - 1].is_ascii_whitespace() {
            eof -= 1;
        }
        inserts.push((eof, closers, "closed unclosed brackets at end of code"));
    }

    if edits.is_empty() && inserts.is_empty() {
        return FixOutcome { code: code.to_string(), fixes: Vec::new() };
    }

    // Apply: collect unique fix labels.
    let mut fixes: Vec<String> = Vec::new();
    for (_, _, label) in &edits {
        note(label, &mut fixes);
    }
    for (_, _, label) in &inserts {
        note(label, &mut fixes);
    }

    // Rebuild: walk bytes, apply edits (replace/delete) and inserts
    // (before pos). Multi-byte UTF-8 chars are copied whole.
    let mut out = String::with_capacity(code.len() + 16);
    let mut edit_map: std::collections::HashMap<usize, Option<u8>> =
        std::collections::HashMap::new();
    for (pos, rep, _) in edits {
        edit_map.insert(pos, rep);
    }
    let mut ins_map: std::collections::HashMap<usize, String> =
        std::collections::HashMap::new();
    for (pos, text, _) in inserts {
        ins_map.entry(pos).or_default().push_str(&text);
    }
    let mut i = 0usize;
    while i < n {
        if let Some(text) = ins_map.get(&i) {
            out.push_str(text);
        }
        match edit_map.get(&i) {
            Some(None) => {
                i += 1;
            }
            Some(Some(rep)) => {
                out.push(*rep as char);
                i += 1;
            }
            None => {
                let ch_len = utf8_len(bytes[i]);
                out.push_str(&code[i..i + ch_len]);
                i += ch_len;
            }
        }
    }
    if let Some(text) = ins_map.get(&n) {
        out.push_str(text);
    }
    FixOutcome { code: out, fixes }
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

// ------------------------------------------------------- python extras

/// Words that can never start a bare call's argument list.
const CALL_STOP_WORDS: &[&str] = &[
    "and", "or", "not", "in", "is", "if", "else", "elif", "for", "while",
    "return", "yield", "lambda", "with", "as", "import", "from", "pass",
    "break", "continue", "raise", "try", "except", "finally", "def",
    "class", "global", "nonlocal", "assert", "del", "True", "False",
    "None",
];

/// `math.hypot cx, cy / k` → `math.hypot(cx, cy) / k`.
/// Only DOTTED names are wrapped (module.func style) — bare `foo bar`
/// stays untouched since it may be a merged-statement artifact handled
/// elsewhere. The argument span ends at end-of-line, a comment, a
/// top-level spaced binary operator, a closer, or a stop keyword.
fn fix_bare_calls(code: &str, scan: &Scan) -> (String, bool) {
    let b = code.as_bytes();
    let n = b.len();
    // (insert_pos, text) pairs — applied right-to-left.
    let mut wraps: Vec<(usize, usize, usize)> = Vec::new(); // (name_end_ws, args_start, args_end)
    // End of the rightmost recorded arg span: dotted names inside an
    // already-wrapped call's arguments are skipped — nested wraps would
    // overlap and corrupt the output.
    let mut skip_until = 0usize;
    let mut i = 0usize;
    while i < n {
        // identifier start: alpha/_ preceded by non-ident
        if !(b[i].is_ascii_alphabetic() || b[i] == b'_')
            || (i > 0 && (is_ident(b[i - 1]) || b[i - 1] == b'.'))
            || !scan.mask[i]
        {
            i += 1;
            continue;
        }
        // consume dotted identifier
        let name_start = i;
        let mut j = i;
        let mut dots = 0usize;
        while j < n && (is_ident(b[j]) || b[j] == b'.') {
            if b[j] == b'.' {
                dots += 1;
            }
            j += 1;
        }
        // trim trailing dots
        let mut name_end = j;
        while name_end > name_start && b[name_end - 1] == b'.' {
            name_end -= 1;
        }
        if dots == 0 || name_end <= name_start || name_start < skip_until {
            i = j.max(i + 1);
            continue;
        }
        // require whitespace then args on same line
        let mut k = name_end;
        while k < n && (b[k] == b' ' || b[k] == b'\t') {
            k += 1;
        }
        // mask[k] is false for string CONTENT — but a quote byte is a
        // string delimiter (code), so `f "arg"` is still wrappable.
        if k == name_end
            || k >= n
            || b[k] == b'\n'
            || (!scan.mask[k] && b[k] != b'"' && b[k] != b'\'')
        {
            i = j.max(i + 1);
            continue;
        }
        // already a call? `f (…)` — next non-ws was checked; if it's '(' the
        // scanner would have emitted Open — but mask[k]=='(' is code; check
        // the raw byte: a parenthesized call already has its '('.
        if b[k] == b'(' {
            i = j.max(i + 1);
            continue;
        }
        // `name = value`, `name < x`, `name,` … can never be call args —
        // these chars can't start an argument list.
        if matches!(
            b[k],
            b'=' | b'<' | b'>' | b'!' | b':' | b';' | b',' | b')' | b']'
                | b'}' | b'/' | b'%' | b'@' | b'&' | b'|' | b'^' | b'~'
        ) {
            i = j.max(i + 1);
            continue;
        }
        // scan args until terminator at bracket depth 0
        let args_start = k;
        let mut depth = 0i32;
        let mut end = k;
        while end < n {
            let c = b[end];
            if !scan.mask[end] {
                // inside string/comment — skip bytes but they belong to args
                end += 1;
                continue;
            }
            match c {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    if depth == 0 {
                        break; // closer ends the expression
                    }
                    depth -= 1;
                }
                b'\n' => break,
                b'#' => break,
                b':' if depth == 0 => break,
                b'=' if depth == 0 => {
                    // `==`, `<=`, `>=`, `!=` end args; single `=` is a kwarg —
                    // keep scanning (f a=1 → f(a=1)).
                    let prev = end > 0 && matches!(b[end - 1], b'=' | b'!' | b'<' | b'>');
                    let next = end + 1 < n && b[end + 1] == b'=';
                    if prev || next {
                        break;
                    }
                }
                b'+' | b'-' | b'*' | b'/' | b'%' | b'@' if depth == 0 => {
                    // spaced binary operator ends the arg list — but a
                    // unary +/- directly attached to a token stays inside.
                    let spaced_l = end > args_start
                        && (b[end - 1] == b' ' || b[end - 1] == b'\t');
                    let spaced_r = end + 1 < n
                        && (b[end + 1] == b' ' || b[end + 1] == b'\t');
                    if spaced_l && spaced_r {
                        break;
                    }
                }
                b'<' | b'>' | b'!' | b'&' | b'|' if depth == 0 => break,
                _ => {}
            }
            // stop keywords at depth 0: ` and `, ` or `, ` in `, ` is ` …
            if depth == 0 && c.is_ascii_alphabetic() {
                let mut we = end;
                while we < n && is_ident(b[we]) {
                    we += 1;
                }
                let word = &code[end..we];
                let bounded_l = end == 0 || !is_ident(b[end - 1]);
                let bounded_r = we >= n || !is_ident(b[we]);
                if bounded_l
                    && bounded_r
                    && CALL_STOP_WORDS.contains(&word)
                    && end > args_start
                {
                    break;
                }
                end = we;
                continue;
            }
            end += 1;
        }
        // args_end: trim trailing whitespace
        let mut ae = end;
        while ae > args_start && (b[ae - 1] == b' ' || b[ae - 1] == b'\t') {
            ae -= 1;
        }
        if ae > args_start {
            // require args to contain something other than whitespace and
            // not end mid-string (unmasked tail is fine — strings allowed)
            wraps.push((name_end, args_start, ae));
            skip_until = ae;
        }
        i = j.max(i + 1);
    }
    if wraps.is_empty() {
        return (code.to_string(), false);
    }
    // Apply right-to-left: ')' at args_end, then replace the whitespace
    // gap between the name and the args with '(' — `f a, b` → `f(a, b)`.
    let mut out = code.to_string();
    for &(name_end, as_, ae) in wraps.iter().rev() {
        out.insert(ae, ')');
        out.replace_range(name_end..as_, "(");
    }
    (out, true)
}

/// `max(0 int(x))` → `max(0, int(x))` — a digit immediately followed by
/// `name(` is always a missing comma in Python (numbers can't be called).
fn fix_missing_commas(code: &str, scan: &Scan) -> (String, bool) {
    let b = code.as_bytes();
    let n = b.len();
    // (gap_start, gap_end) whitespace runs to replace with ", "
    let mut gaps: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i < n {
        if !scan.mask[i] || !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // not part of a longer number/identifier (0x1F, 1.5, abc123)
        if i > 0 && (is_ident(b[i - 1]) || b[i - 1] == b'.') {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < n && b[j].is_ascii_digit() {
            j += 1;
        }
        // skip the whitespace gap
        let mut k = j;
        while k < n && (b[k] == b' ' || b[k] == b'\t') {
            k += 1;
        }
        if k == j || k >= n || !scan.mask[k] || (!b[k].is_ascii_alphabetic() && b[k] != b'_') {
            i = j;
            continue;
        }
        // consume the identifier
        let mut we = k;
        while we < n && is_ident(b[we]) {
            we += 1;
        }
        let word = &code[k..we];
        if CALL_STOP_WORDS.contains(&word) {
            i = j;
            continue;
        }
        // must be followed by '(' (possibly after ws)
        let mut p = we;
        while p < n && (b[p] == b' ' || b[p] == b'\t') {
            p += 1;
        }
        if p < n && scan.mask[p] && b[p] == b'(' {
            gaps.push((j, k));
        }
        i = j;
    }
    if gaps.is_empty() {
        return (code.to_string(), false);
    }
    let mut out = code.to_string();
    for &(gs, ge) in gaps.iter().rev() {
        out.replace_range(gs..ge, ", ");
    }
    (out, true)
}

/// Python flavour: bare-call parens + missing commas first, then balance.
pub fn balance_python(code: &str) -> FixOutcome {
    // Bare-call wrapping runs up to 3 passes: wrapping an outer call can
    // expose inner bare calls (`f.g h.i x` → `f.g(h.i x)` → `f.g(h.i(x))`).
    let mut fixed = code.to_string();
    let mut changed = false;
    for _ in 0..3 {
        let scan = scan_code(&fixed);
        let (next, ch) = fix_bare_calls(&fixed, &scan);
        if !ch {
            break;
        }
        fixed = next;
        changed = true;
    }
    // Positions shifted after the paren pass — rescan before comma fix.
    let scan2 = scan_code(&fixed);
    let (fixed, changed2) = fix_missing_commas(&fixed, &scan2);
    let mut out = if changed || changed2 { fixed } else { code.to_string() };
    let mut fixes: Vec<String> = Vec::new();
    if changed {
        note("added missing call parentheses", &mut fixes);
    }
    if changed2 {
        note("added missing comma between arguments", &mut fixes);
    }
    let bal = balance(&out);
    if bal.code != out {
        out = bal.code;
        for f in bal.fixes {
            note(&f, &mut fixes);
        }
    }
    FixOutcome { code: out, fixes }
}

#[cfg(test)]
mod tests {
    use super::{balance, balance_python};

    #[test]
    fn closes_unclosed_at_eof() {
        let r = balance("x = [1, 2, 3\n");
        assert!(r.code.contains("[1, 2, 3]"), "{}", r.code);
        assert!(!r.fixes.is_empty());
    }

    #[test]
    fn closes_before_colon_on_block_header() {
        let r = balance("for i in range(4:\n    pass\n");
        assert!(r.code.contains("range(4):"), "{}", r.code);
        assert!(r.code.contains("    pass"), "{}", r.code);
    }

    #[test]
    fn nested_colon_fix() {
        let r = balance("def f(a, g(b:\n    return a\n");
        assert!(r.code.contains("g(b)):"), "{}", r.code);
    }

    #[test]
    fn does_not_touch_dict_colon() {
        let code = "d = {'a': 1,\n     'b': 2}\n";
        let r = balance(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn ignores_brackets_in_strings_and_comments() {
        let code = "s = \"((([\"  # )]\nx = 1\n";
        let r = balance(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn removes_stray_closer() {
        let r = balance("x = (1 + 2))\n");
        assert!(r.code.contains("x = (1 + 2)"), "{}", r.code);
        assert!(!r.code.contains("))"), "{}", r.code);
    }

    #[test]
    fn fixes_mismatched_closer() {
        let r = balance("x = [1, 2)\n");
        assert!(r.code.contains("x = [1, 2]"), "{}", r.code);
    }

    #[test]
    fn multiline_brackets_untouched() {
        let code = "result = func(\n    arg1,\n    arg2,\n)\n";
        let r = balance(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn adds_missing_call_parens() {
        let r = balance_python("r = math.hypot cx, cy / (N*0.55)\n");
        assert!(r.code.contains("math.hypot(cx, cy) / (N*0.55)"), "{}", r.code);
    }

    #[test]
    fn bare_call_inside_expression() {
        let r = balance_python("x = obj.method a, b + 1\n");
        assert!(r.code.contains("obj.method(a, b) + 1"), "{}", r.code);
    }

    #[test]
    fn does_not_wrap_already_parenthesized() {
        let code = "x = math.hypot(cx, cy)\n";
        let r = balance_python(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn adds_missing_comma_between_args() {
        let r = balance_python("row.append(max(0 int(round(base))))\n");
        assert!(r.code.contains("max(0, int(round(base)))"), "{}", r.code);
    }

    #[test]
    fn does_not_wrap_keywords_or_bare_names() {
        let code = "import bpy\nreturn value\nfoo bar\n";
        let r = balance_python(code);
        assert_eq!(r.code, code);
    }

    // ------------------------------------------------------ stress tests

    #[test]
    fn stress_def_with_tuple_default() {
        let r = balance("def build(name, size=1.0, loc=(0, 0, 0:\n    pass\n");
        assert!(r.code.contains("loc=(0, 0, 0)):"), "{}", r.code);
    }

    #[test]
    fn stress_async_def_header() {
        let r = balance("async def fetch(url, timeout=5:\n    pass\n");
        assert!(r.code.contains("timeout=5):"), "{}", r.code);
    }

    #[test]
    fn stress_class_def_header() {
        let r = balance("class MyClass(Base1, Base2:\n    pass\n");
        assert!(r.code.contains("Base2):"), "{}", r.code);
    }

    #[test]
    fn stress_with_statement_header() {
        let r = balance("with bpy.context.temp_override(scene=sc:\n    pass\n");
        assert!(r.code.contains("scene=sc):"), "{}", r.code);
    }

    #[test]
    fn stress_fstring_docstring_comment_untouched() {
        let code = "def f():\n    \"\"\"Doc (unbalanced [brackets {and) \\\"quotes\\\"\"\"\n    s = f\"value: {data['key']} and (paren)\"\n    # comment with )]]}} (((\n    return s\n";
        let r = balance(code);
        assert_eq!(r.code, code, "f-string/docstring/comment brackets must not count");
    }

    #[test]
    fn stress_mismatched_nested_rewrite() {
        let r = balance("x = compute(a[0), b}\n");
        assert!(r.code.contains("compute(a[0], b)"), "{}", r.code);
    }

    #[test]
    fn stress_crlf_line_endings() {
        let r = balance("for i in range(3:\r\n    pass\r\n");
        assert!(r.code.contains("range(3):"), "{}", r.code);
    }

    #[test]
    fn stress_unicode_and_emoji() {
        let code = "# café — commentaire avec )(((\ns = \"héllo (wörld) 🎉\"\nx = len(s) + 1\n";
        let r = balance(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn stress_empty_and_comment_only() {
        let code = "# just a comment\n\n   \n";
        let r = balance(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn stress_unterminated_string_safe() {
        let code = "x = \"oops (unclosed\n";
        let r = balance(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn stress_dict_list_eof_close() {
        let r = balance("config = {'a': [1, 2\n");
        assert!(r.code.contains("{'a': [1, 2]}"), "{}", r.code);
    }

    #[test]
    fn stress_multiple_bare_calls_one_line() {
        let r = balance_python("r = math.hypot cx, cy\ns = math.sin angle * math.cos angle\n");
        assert!(r.code.contains("math.hypot(cx, cy)"), "{}", r.code);
        assert!(r.code.contains("math.sin(angle) * math.cos(angle)"), "{}", r.code);
    }

    #[test]
    fn stress_bare_call_with_kwargs() {
        let r = balance_python("bpy.ops.mesh.primitive_cube_add size=1, location=(0, 0, 0)\n");
        assert!(
            r.code.contains("primitive_cube_add(size=1, location=(0, 0, 0))"),
            "{}",
            r.code
        );
    }

    #[test]
    fn stress_bare_call_stops_at_and_or() {
        let r = balance_python("ok = check.valid a and check.other b\n");
        // `and` is a stop keyword: first call wraps `a`, second wraps `b`
        assert!(r.code.contains("check.valid(a)"), "{}", r.code);
        assert!(r.code.contains("check.other(b)"), "{}", r.code);
    }

    #[test]
    fn stress_bare_call_string_arg_with_parens() {
        let r = balance_python("log.info \"hello (world)\"\n");
        assert!(r.code.contains("log.info(\"hello (world)\")"), "{}", r.code);
    }

    #[test]
    fn stress_nested_bare_calls() {
        let r = balance_python("loc = mathutils.Vector math.sin angle, math.cos angle\n");
        let out = &r.code;
        // Whatever the exact nesting, brackets must end balanced and the
        // outermost dotted call must be wrapped.
        assert!(out.contains("mathutils.Vector("), "{}", out);
        assert!(out.contains("math.sin("), "{}", out);
        assert!(out.contains("math.cos("), "{}", out);
        let opens = out.matches('(').count();
        let closes = out.matches(')').count();
        assert_eq!(opens, closes, "unbalanced: {}", out);
    }

    #[test]
    fn stress_missing_commas_nested() {
        let r = balance_python("row = [max(0 int(v)) for v in values]\n");
        assert!(r.code.contains("max(0, int(v))"), "{}", r.code);
    }

    #[test]
    fn stress_no_wrap_strings_comments() {
        let code = "s = \"use math.hypot cx, cy here\"\n# math.sin angle\nx = 1\n";
        let r = balance_python(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn stress_no_false_positive_on_assignment() {
        let code = "obj.location = Vector((1, 2, 3))\nconfig.timeout = 30\n";
        let r = balance_python(code);
        assert_eq!(r.code, code);
    }

    #[test]
    fn stress_full_blender_pipeline_script() {
        // A realistic broken Blender script combining every failure mode.
        let code = concat!(
            "import bpy, math, random\n",
            "from mathutils import Vector\n",
            "\n",
            "def make_island(name, radius, height:\n",
            "    verts = []\n",
            "    for i in range(32:\n",
            "        a = i * 2 * math.pi / 32\n",
            "        r = radius * (0.7 + 0.3 * math.sin(3 * a))\n",
            "        verts.append((r * math.cos(a), r * math.sin(a), height * random.random()))\n",
            "    mesh = bpy.data.meshes.new(name)\n",
            "    mesh.from_pydata(verts, [], [])\n",
            "    ob = bpy.data.objects.new(name, mesh)\n",
            "    bpy.context.collection.objects.link(ob)\n",
            "    return ob\n",
            "\n",
            "island = make_island(\"Island\", 10, 2\n",
        );
        let r = balance_python(code);
        assert!(r.code.contains("height):"), "{}", r.code);
        assert!(r.code.contains("range(32):"), "{}", r.code);
        // unclosed call at EOF gets its closer appended
        assert!(r.code.trim_end().ends_with("2)"), "{}", r.code);
        // every bracket must balance in the output
        let scan = super::scan_code(&r.code);
        let mut depth = 0i32;
        for ev in &scan.events {
            match ev {
                super::Ev::Open { .. } => depth += 1,
                super::Ev::Close { .. } => depth -= 1,
                _ => {}
            }
        }
        assert_eq!(depth, 0, "brackets still unbalanced: {}", r.code);
    }
}

use super::*;
use anyhow::{Context, Result};
use std::io::Read;
use std::path::Path;

pub(crate) fn extract_pdf(path: &Path) -> Result<String> {
    let data = std::fs::read(path).context("Cannot read PDF file")?;
    pdf_extract::extract_text_from_mem(&data).context("PDF text extraction failed")
}

// ---------------------------------------------------------------------------
// ZIP helpers (OOXML, ODF, EPUB are all zip containers)
// ---------------------------------------------------------------------------

/// Read every zip entry whose name matches `pred`, returning (name, bytes).
pub(crate) fn read_zip_entries(path: &Path, pred: impl Fn(&str) -> bool) -> Result<Vec<(String, Vec<u8>)>> {
    let file = std::fs::File::open(path).context("Cannot open file (not a valid zip container?)")?;
    let mut archive = zip::ZipArchive::new(file).context("Failed to open zip archive")?;
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = match entry.name() {
            Ok(n) => n.to_string(),
            Err(_) => continue,
        };
        if !pred(&name) {
            continue;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        out.push((name, buf));
    }
    Ok(out)
}

/// Decode the small set of XML/HTML entities that appear in office docs.
pub(crate) fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        let mut ent = String::new();
        for c2 in chars.by_ref() {
            if c2 == ';' || ent.len() > 10 {
                break;
            }
            ent.push(c2);
        }
        match ent.as_str() {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" | "#39" => out.push('\''),
            "nbsp" => out.push(' '),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                if let Ok(n) = u32::from_str_radix(&ent[2..], 16) {
                    if let Some(ch) = char::from_u32(n) {
                        out.push(ch);
                    }
                }
            }
            _ if ent.starts_with('#') => {
                if let Ok(n) = ent[1..].parse::<u32>() {
                    if let Some(ch) = char::from_u32(n) {
                        out.push(ch);
                    }
                }
            }
            _ => {
                out.push('&');
                out.push_str(&ent);
                out.push(';');
            }
        }
    }
    out
}

/// Extract text content between occurrences of `<tag ...>...</tag>`.
/// `tag` is the local tag name (e.g. "w:t", "a:t", "text:p").
pub(crate) fn extract_tagged_text(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        // Skip self-closing or comments/mismatched tags: find '>' of the open tag.
        let after_open = &rest[start..];
        let Some(gt) = after_open.find('>') else { break };
        let inner_start = start + gt + 1;
        let Some(end_rel) = rest[inner_start..].find(&close) else { break };
        let inner = &rest[inner_start..inner_start + end_rel];
        // Reject if the "open" match was actually inside another context like </w:t>
        let segment = &rest[start..inner_start + end_rel + close.len()];
        if segment.starts_with(&format!("</{}", tag)) {
            rest = &rest[inner_start + end_rel + close.len()..];
            continue;
        }
        let cleaned = strip_xml_tags(inner);
        let cleaned = decode_entities(&cleaned);
        let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        if !cleaned.is_empty() {
            out.push(cleaned);
        }
        rest = &rest[inner_start + end_rel + close.len()..];
    }
    out
}

/// Remove all XML/HTML tags from a fragment, keeping text content.
pub(crate) fn strip_xml_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------
// OOXML word documents (.docx family)
// ---------------------------------------------------------------------------

pub(crate) fn extract_ooxml_word(path: &Path) -> Result<String> {
    let entries = read_zip_entries(path, |n| {
        n == "word/document.xml"
            || (n.starts_with("word/header") && n.ends_with(".xml"))
            || (n.starts_with("word/footer") && n.ends_with(".xml"))
    })?;
    if entries.is_empty() {
        anyhow::bail!("No word/document.xml found - not a valid .docx file")
    }
    let mut out = String::new();
    for (name, bytes) in entries {
        let xml = String::from_utf8_lossy(&bytes);
        if name == "word/document.xml" {
            // Paragraphs give natural line breaks; w:t holds run text.
            let mut rest = xml.as_ref();
            loop {
                let p_pos = rest.find("</w:p>");
                let t_pos = rest.find("<w:t");
                match (p_pos, t_pos) {
                    (Some(p), Some(t)) if t < p => {
                        let gt = rest[t..].find('>').map(|g| t + g + 1).unwrap_or(t);
                        let close = rest[gt..].find("</w:t>").map(|c| gt + c);
                        if let Some(c) = close {
                            let inner = decode_entities(&rest[gt..c]);
                            out.push_str(inner.trim());
                            out.push(' ');
                        }
                        rest = &rest[gt..];
                    }
                    (Some(p), _) => {
                        out.push('\n');
                        rest = &rest[p + 6..];
                    }
                    _ => break,
                }
            }
        } else {
            // headers/footers: plain tagged text
            for chunk in extract_tagged_text(&xml, "w:t") {
                out.push_str(&chunk);
                out.push(' ');
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// OOXML presentations (.pptx family)
// ---------------------------------------------------------------------------

pub(crate) fn extract_ooxml_slides(path: &Path) -> Result<String> {
    let mut entries = read_zip_entries(path, |n| {
        n.starts_with("ppt/slides/slide") && n.ends_with(".xml")
    })?;
    // Natural sort by slide number
    entries.sort_by(|a, b| {
        let num = |n: &str| {
            n.trim_start_matches("ppt/slides/slide")
                .trim_end_matches(".xml")
                .parse::<u32>()
                .unwrap_or(0)
        };
        num(&a.0).cmp(&num(&b.0))
    });
    if entries.is_empty() {
        anyhow::bail!("No ppt/slides/*.xml found - not a valid .pptx file")
    }
    let mut out = String::new();
    for (i, (_, bytes)) in entries.iter().enumerate() {
        let xml = String::from_utf8_lossy(bytes);
        out.push_str(&format!("\n## Slide {}\n", i + 1));
        for chunk in extract_tagged_text(&xml, "a:t") {
            out.push_str(&chunk);
            out.push(' ');
        }
        out.push('\n');
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Spreadsheets (.xlsx/.xls/.xlsb/.ods) via calamine -> markdown-ish tables
// ---------------------------------------------------------------------------

pub(crate) fn cell_text(cell: &calamine::Data) -> String {
    use calamine::Data;
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 {
                format!("{}", *f as i64)
            } else {
                format!("{}", f)
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => format!("{:?}", dt),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("{:?}", e),
    }
}

pub(crate) fn extract_spreadsheet(path: &Path) -> Result<String> {
    let mut workbook = calamine::open_workbook_auto(path)
        .map_err(|e| anyhow::anyhow!("Cannot open spreadsheet: {}", e))?;
    let sheet_names: Vec<String> = workbook.sheet_names().to_vec();
    if sheet_names.is_empty() {
        anyhow::bail!("Spreadsheet has no sheets")
    }

    let mut out = String::new();
    for name in sheet_names.iter().take(MAX_SHEETS) {
        let range = workbook
            .worksheet_range(name)
            .map_err(|e| anyhow::anyhow!("Cannot read sheet '{}': {}", name, e))?;
        out.push_str(&format!("\n## Sheet: {}\n", name));
        let mut rows = range.rows();
        let mut written = 0usize;
        let mut first_row = true;
        while written < MAX_SHEET_ROWS {
            let Some(row) = rows.next() else { break };
            let cells: Vec<String> = row
                .iter()
                .take(MAX_SHEET_COLS)
                .map(cell_text)
                .collect();
            // Skip fully-empty rows
            if cells.iter().all(|c| c.trim().is_empty()) {
                continue;
            }
            if first_row {
                out.push_str("| ");
                out.push_str(&cells.join(" | "));
                out.push_str(" |\n|");
                for _ in 0..cells.len() {
                    out.push_str("---|");
                }
                out.push('\n');
                first_row = false;
            } else {
                out.push_str("| ");
                out.push_str(&cells.join(" | "));
                out.push_str(" |\n");
            }
            written += 1;
        }
        if sheet_names.len() > MAX_SHEETS {
            out.push_str(&format!(
                "\n[... {} more sheets not shown ...]\n",
                sheet_names.len() - MAX_SHEETS
            ));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// ODF text documents (.odt/.odp/.odg) - content.xml paragraphs
// ---------------------------------------------------------------------------

pub(crate) fn extract_odf_text(path: &Path) -> Result<String> {
    let entries = read_zip_entries(path, |n| n == "content.xml")?;
    let Some((_, bytes)) = entries.into_iter().next() else {
        anyhow::bail!("No content.xml found - not a valid ODF file")
    };
    let xml = String::from_utf8_lossy(&bytes);

    // Paragraphs and headings carry the text; extract each block then strip tags.
    let mut out = String::new();
    for tag in ["text:h", "text:p"] {
        for chunk in extract_tagged_text(&xml, tag) {
            out.push_str(&chunk);
            out.push('\n');
        }
    }
    if out.trim().is_empty() {
        // Fallback: whole-document tag strip
        out = strip_xml_tags(&xml);
        out = decode_entities(&out);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// EPUB - ordered html/xhtml entries -> text
// ---------------------------------------------------------------------------

pub(crate) fn extract_epub(path: &Path) -> Result<String> {
    let mut entries = read_zip_entries(path, |n| {
        let lower = n.to_lowercase();
        lower.ends_with(".xhtml")
            || lower.ends_with(".html")
            || lower.ends_with(".htm")
    })?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    if entries.is_empty() {
        anyhow::bail!("No html/xhtml content found - not a valid .epub")
    }
    let mut out = String::new();
    for (_, bytes) in entries {
        let html = String::from_utf8_lossy(&bytes);
        // Drop script/style blocks
        let mut cleaned = String::with_capacity(html.len());
        let mut rest = html.as_ref();
        loop {
            let next = rest
                .find("<script")
                .into_iter()
                .chain(rest.find("<style"))
                .min();
            let Some(pos) = next else {
                cleaned.push_str(rest);
                break;
            };
            cleaned.push_str(&rest[..pos]);
            let close = rest[pos..]
                .find("</script>")
                .map(|c| (pos + c, "</script>".len()))
                .into_iter()
                .chain(
                    rest[pos..]
                        .find("</style>")
                        .map(|c| (pos + c, "</style>".len())),
                )
                .min_by_key(|(p, _)| *p)
                .map(|(p, len)| p + len)
                .unwrap_or(rest.len());
            rest = &rest[close..];
        }
        // Block-level tags become newlines for readability
        let mut text = String::with_capacity(cleaned.len());
        let mut cur = cleaned.as_str();
        loop {
            let next = ["<p", "<div", "<br", "<li", "<h1", "<h2", "<h3", "<h4", "<section", "<article"]
                .iter()
                .filter_map(|t| cur.find(t).map(|p| (p, *t)))
                .min_by_key(|(p, _)| *p);
            let Some((pos, _)) = next else {
                text.push_str(cur);
                break;
            };
            text.push_str(&cur[..pos]);
            text.push('\n');
            let tag_end = cur[pos..]
                .find('>')
                .map(|e| pos + e + 1)
                .unwrap_or(cur.len());
            cur = &cur[tag_end..];
        }
        let text = strip_xml_tags(&text);
        let text = decode_entities(&text);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            out.push_str(&text);
            out.push_str("\n\n");
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// EML - headers + plain/html body via mail-parser
// ---------------------------------------------------------------------------

pub(crate) fn extract_eml(path: &Path) -> Result<String> {
    let data = std::fs::read(path).context("Cannot read .eml file")?;
    let parser = mail_parser::MessageParser::default()
        .with_mime_headers()
        .with_minimal_headers();
    let Some(message) = parser.parse(&data) else {
        anyhow::bail!("Failed to parse email")
    };

    let mut out = String::new();
    if let Some(subject) = message.subject() {
        out.push_str(&format!("Subject: {}\n", subject));
    }
    for (label, name) in [
        ("From", mail_parser::HeaderName::From),
        ("To", mail_parser::HeaderName::To),
        ("Date", mail_parser::HeaderName::Date),
    ] {
        if let Some(v) = message.header_raw(name) {
            out.push_str(&format!("{}: {}\n", label, v));
        }
    }
    out.push('\n');

    let text_count = message.text_body_count();
    if text_count > 0 {
        for i in 0..text_count {
            if let Some(body) = message.body_text(i) {
                out.push_str(&body);
                out.push('\n');
            }
        }
    } else {
        for i in 0..message.html_body_count() {
            if let Some(body) = message.body_html(i) {
                out.push_str(&decode_entities(&strip_xml_tags(&body)));
                out.push('\n');
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// RTF - strip control words and groups
// ---------------------------------------------------------------------------

pub(crate) fn extract_rtf(path: &Path) -> Result<String> {
    let raw = std::fs::read_to_string(path).context("Cannot read .rtf file")?;
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    let mut skip_group_depth = 0usize; // inside {\* ... } destination groups

    while let Some(c) = chars.next() {
        match c {
            '{' => {
                // Check for {\* destination marker
                let mut lookahead = chars.clone();
                if lookahead.next() == Some('\\') && lookahead.next() == Some('*') {
                    skip_group_depth += 1;
                    // consume the two chars
                    chars.next();
                    chars.next();
                }
            }
            '}' => {
                if skip_group_depth > 0 {
                    skip_group_depth -= 1;
                }
            }
            '\\' => {
                if skip_group_depth > 0 {
                    // still inside ignorable group: skip control word/symbol
                    skip_control(&mut chars);
                    continue;
                }
                skip_control(&mut chars);
            }
            _ => {
                if skip_group_depth == 0 {
                    out.push(c);
                }
            }
        }
    }
    // Unicode escapes \'hh are rare in practice; paragraph marks \par -> newline
    // handled approximately: collapse whitespace.
    let text = out.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(text)
}

pub(crate) fn skip_control(chars: &mut std::iter::Peekable<std::str::Chars>) {
    // Skip a control symbol/word after backslash
    match chars.peek() {
        Some('\'') => {
            chars.next();
            chars.next();
            chars.next();
        }
        Some('*') | Some('~') | Some('-') | Some('_') | Some('|') | Some(':') | Some(';') => {
            chars.next();
        }
        Some(c) if c.is_ascii_alphabetic() => {
            // control word: letters then optional signed number then space
            while matches!(chars.peek(), Some(c) if c.is_ascii_alphabetic()) {
                chars.next();
            }
            let mut sign = false;
            if matches!(chars.peek(), Some('-') | Some('+')) {
                sign = true;
                chars.next();
            }
            while matches!(chars.peek(), Some(c) if c.is_ascii_digit()) {
                chars.next();
            }
            let _ = sign;
            // A single space after a control word is a delimiter, not content
            if matches!(chars.peek(), Some(' ')) {
                chars.next();
            }
        }
        _ => {
            chars.next();
        }
    }
}

// ---------------------------------------------------------------------------
// SQLite - schema + bounded row samples (read-only)
// ---------------------------------------------------------------------------

pub(crate) fn extract_sqlite(path: &Path) -> Result<String> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .context("Cannot open SQLite database")?;

    let mut stmt = conn
        .prepare(
            "SELECT name, sql FROM sqlite_master \
             WHERE type IN ('table','view') AND name NOT LIKE 'sqlite_%' \
             ORDER BY name LIMIT ?1",
        )
        .context("Failed to list tables")?;
    let tables: Vec<(String, Option<String>)> = stmt
        .query_map([MAX_SQLITE_TABLES as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?
        .collect::<std::result::Result<_, _>>()?;

    if tables.is_empty() {
        anyhow::bail!("Database contains no user tables")
    }

    let mut out = String::from("# SQLite database dump (schema + sample rows)\n\n");
    for (idx, (name, sql)) in tables.iter().enumerate() {
        if idx >= MAX_SQLITE_TABLES {
            break;
        }
        out.push_str(&format!("## Table: {}\n", name));
        if let Some(ddl) = sql {
            out.push_str(ddl);
            out.push_str(";\n\n");
        }

        // Column names first for a readable dump
        let quoted = format!("\"{}\"", name.replace('"', "\"\""));
        let count_sql = format!("SELECT COUNT(*) FROM {}", quoted);
        let total: i64 = conn
            .query_row(&count_sql, [], |r| r.get(0))
            .unwrap_or(0);
        out.push_str(&format!("Rows: {} (showing up to {})\n\n", total, MAX_SQLITE_ROWS));

        let select_sql = format!("SELECT * FROM {} LIMIT ?1", quoted);
        let mut rows_stmt = match conn.prepare(&select_sql) {
            Ok(s) => s,
            Err(e) => {
                out.push_str(&format!("[cannot read rows: {}]\n\n", e));
                continue;
            }
        };
        let col_count = rows_stmt.column_count().min(MAX_SQLITE_COLS);
        let headers: Vec<String> = (0..col_count)
            .map(|i| rows_stmt.column_name(i).unwrap_or("?").to_string())
            .collect();
        out.push_str(&headers.join(" | "));
        out.push_str("\n");
        out.push_str(&"-".repeat(headers.join(" | ").len()));
        out.push_str("\n");

        let mut rows = rows_stmt.query([MAX_SQLITE_ROWS as i64]).unwrap();
        while let Some(row) = rows.next().unwrap_or(None) {
            let mut cells = Vec::new();
            for i in 0..col_count {
                let v: rusqlite::types::Value = row.get(i).unwrap_or(rusqlite::types::Value::Null);
                cells.push(match v {
                    rusqlite::types::Value::Null => "NULL".to_string(),
                    rusqlite::types::Value::Integer(n) => n.to_string(),
                    rusqlite::types::Value::Real(f) => f.to_string(),
                    rusqlite::types::Value::Text(s) => {
                        let s = s.replace('\n', " ");
                        if s.chars().count() > 120 {
                            format!("{}...", s.chars().take(120).collect::<String>())
                        } else {
                            s
                        }
                    }
                    rusqlite::types::Value::Blob(b) => format!("<blob {} bytes>", b.len()),
                });
            }
            out.push_str(&cells.join(" | "));
            out.push('\n');
        }
        out.push('\n');
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Apple iWork (.pages / .numbers / .key)
//
// iWork files are zip packages whose payloads are protobuf "IWA" streams.
// There is no simple XML to parse, but document text is stored as plain
// UTF-8 protobuf strings, so we recover it by scanning every zip entry for
// runs of printable characters. Numeric cell values in .numbers are stored
// as binary doubles and may not appear - text labels and strings do.
// ---------------------------------------------------------------------------

pub(crate) fn extract_iwork(path: &Path) -> Result<String> {
    let file = std::fs::File::open(path).context("Cannot open iWork file")?;
    let mut archive =
        zip::ZipArchive::new(file).context("iWork file is not a valid zip package")?;

    let mut out = String::new();
    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let name = entry.name().map(|n| n.to_string()).unwrap_or_default();
        // Skip metadata plists and assets we cannot use; cap each entry so a
        // huge embedded media file cannot exhaust memory.
        let lower = name.to_lowercase();
        if lower.ends_with(".plist") || lower.contains("metadata") {
            continue;
        }
        let mut buf = Vec::new();
        if entry.by_ref().take(64 * 1024 * 1024).read_to_end(&mut buf).is_err() {
            continue;
        }
        let text = String::from_utf8_lossy(&buf);

        // Collect runs of printable (non-control) characters. Protobuf string
        // payloads are valid UTF-8, so real text survives the binary noise.
        let mut runs: Vec<String> = Vec::new();
        let mut run = String::new();
        for ch in text.chars() {
            if !ch.is_control() {
                run.push(ch);
            } else {
                if run.chars().count() >= 5 {
                    runs.push(std::mem::take(&mut run));
                } else {
                    run.clear();
                }
            }
        }
        if run.chars().count() >= 5 {
            runs.push(run);
        }
        if runs.is_empty() {
            continue;
        }
        out.push_str(&format!("== {} ==\n", name));
        for r in runs.into_iter().take(400) {
            out.push_str(&truncate_hit(&r, 400));
            out.push('\n');
        }
        out.push('\n');
    }

    if out.trim().is_empty() {
        anyhow::bail!("No readable text found in iWork document")
    }
    Ok(out)
}

use super::*;
use anyhow::{Context, Result};
use std::path::Path;

pub(crate) const MAX_SEARCH_HITS: usize = 100;
/// Rows scanned per spreadsheet sheet.
pub(crate) const SEARCH_SCAN_ROWS: usize = 5_000;
/// Rows fetched per SQLite column.
pub(crate) const SEARCH_ROWS_PER_COLUMN: i64 = 25;

/// Search inside a supported document file.
///
/// Returns formatted hits `"location | matched text"`. Errors mean the file
/// could not be opened as its declared format (caller should skip it).
pub fn search_document_file(
    path: &Path,
    query: &str,
    is_regex: bool,
    case_sensitive: bool,
    max_results: usize,
) -> Result<Vec<String>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let cap = max_results.clamp(1, MAX_SEARCH_HITS);
    match ext.as_str() {
        "sqlite" | "sqlite3" | "db" | "db3" => {
            search_sqlite_db(path, query, case_sensitive, cap)
        }
        "xls" | "xlsb" | "xlsx" | "xlsm" | "xltx" | "xltm" | "ods" => {
            search_spreadsheet(path, query, is_regex, case_sensitive, cap)
        }
        _ if is_document_extension(&ext) => {
            let text = extract_document_text(path)?;
            Ok(search_text_lines(&text, query, is_regex, case_sensitive, cap))
        }
        _ => anyhow::bail!("Not a searchable document format: .{}", ext),
    }
}

pub(crate) fn truncate_hit(s: &str, max: usize) -> String {
    let s = s.replace('\n', " ").replace('\r', " ");
    if s.chars().count() <= max {
        s
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

/// Line-oriented search over already-extracted plain text.
pub(crate) fn search_text_lines(
    text: &str,
    query: &str,
    is_regex: bool,
    case_sensitive: bool,
    cap: usize,
) -> Vec<String> {
    let re = if is_regex {
        let pattern = if case_sensitive {
            query.to_string()
        } else {
            format!("(?i){}", query)
        };
        regex::Regex::new(&pattern).ok()
    } else {
        None
    };
    let needle = if case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };

    let mut hits = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let hit = match &re {
            Some(re) => re.is_match(line),
            None => {
                if case_sensitive {
                    line.contains(query)
                } else {
                    line.to_lowercase().contains(&needle)
                }
            }
        };
        if hit {
            hits.push(format!("line {} | {}", i + 1, truncate_hit(line, 300)));
            if hits.len() >= cap {
                break;
            }
        }
    }
    hits
}

// ---------------------------------------------------------------------------
// SQLite search: LIKE over every non-BLOB column of every table
// ---------------------------------------------------------------------------

pub(crate) fn search_sqlite_db(
    path: &Path,
    query: &str,
    case_sensitive: bool,
    cap: usize,
) -> Result<Vec<String>> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .context("Cannot open as SQLite database")?;

    // Escape LIKE wildcards so the query is a literal substring match.
    fn like_escape(s: &str) -> String {
        s.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    }
    let pattern = format!(
        "%{}%",
        like_escape(&if case_sensitive {
            query.to_string()
        } else {
            query.to_lowercase()
        })
    );

    let mut tables_stmt = conn.prepare(
        "SELECT name FROM sqlite_master \
         WHERE type IN ('table','view') AND name NOT LIKE 'sqlite_%' \
         ORDER BY name LIMIT ?1",
    )?;
    let tables: Vec<String> = tables_stmt
        .query_map([MAX_SQLITE_TABLES as i64], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;

    let mut hits = Vec::new();
    'outer: for table in tables {
        let tname = table.replace('"', "\"\"");
        let cols_sql = format!("SELECT name, type FROM pragma_table_info(\"{}\")", tname);
        let cols: Vec<(String, String)> = match conn.prepare(&cols_sql) {
            Ok(mut st) => st
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<std::result::Result<_, _>>()
                .unwrap_or_default(),
            Err(_) => continue,
        };
        for (col, ctype) in cols.into_iter().take(MAX_SQLITE_COLS) {
            // Skip pure binary columns: CASTing blobs to text yields garbage.
            if ctype.to_uppercase().contains("BLOB") {
                continue;
            }
            let cname = col.replace('"', "\"\"");
            let value_expr = if case_sensitive {
                format!("CAST(\"{}\" AS TEXT)", cname)
            } else {
                format!("LOWER(CAST(\"{}\" AS TEXT))", cname)
            };
            let sql = format!(
                "SELECT rowid, substr({}, 1, 300) FROM \"{}\" \
                 WHERE {} LIKE ?1 ESCAPE '\\\\' LIMIT ?2",
                value_expr, tname, value_expr
            );
            let mut stmt = match conn.prepare(&sql) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let rows = stmt.query_map(
                rusqlite::params![pattern, SEARCH_ROWS_PER_COLUMN],
                |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<String>>(1)?)),
            );
            let rows = match rows {
                Ok(r) => r,
                Err(_) => continue,
            };
            for row in rows.flatten() {
                let (rowid, value) = row;
                let row_label = rowid.map(|r| r.to_string()).unwrap_or_else(|| "?".into());
                hits.push(format!(
                    "{}.{} (row {}) | {}",
                    table,
                    col,
                    row_label,
                    truncate_hit(&value.unwrap_or_default(), 300)
                ));
                if hits.len() >= cap {
                    break 'outer;
                }
            }
        }
    }
    Ok(hits)
}

// ---------------------------------------------------------------------------
// Spreadsheet search: per-cell scan via calamine, Sheet!A1 references
// ---------------------------------------------------------------------------

pub(crate) fn col_letter(mut n: u32) -> String {
    let mut s = String::new();
    while n > 0 {
        n -= 1;
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    s
}

pub(crate) fn search_spreadsheet(
    path: &Path,
    query: &str,
    is_regex: bool,
    case_sensitive: bool,
    cap: usize,
) -> Result<Vec<String>> {
    let mut wb = calamine::open_workbook_auto(path).context("Cannot open as spreadsheet")?;
    let re = if is_regex {
        let pattern = if case_sensitive {
            query.to_string()
        } else {
            format!("(?i){}", query)
        };
        regex::Regex::new(&pattern).ok()
    } else {
        None
    };
    let needle = if case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };

    let mut hits = Vec::new();
    let sheet_names = wb.sheet_names().to_vec();
    'sheets: for sheet in sheet_names.iter().take(MAX_SHEETS) {
        let range = match wb.worksheet_range(sheet) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let (start_row, start_col) = range.start().unwrap_or((0, 0));
        for (r, row) in range.rows().enumerate().take(SEARCH_SCAN_ROWS) {
            for (c, cell) in row.iter().enumerate().take(MAX_SHEET_COLS) {
                let text = cell.to_string();
                if text.trim().is_empty() {
                    continue;
                }
                let hit = match &re {
                    Some(re) => re.is_match(&text),
                    None => {
                        if case_sensitive {
                            text.contains(query)
                        } else {
                            text.to_lowercase().contains(&needle)
                        }
                    }
                };
                if !hit {
                    continue;
                }
                let abs_row = start_row as usize + r + 1;
                let abs_col = start_col as usize + c;
                hits.push(format!(
                    "{}!{}{} | {}",
                    sheet,
                    col_letter(abs_col as u32 + 1),
                    abs_row,
                    truncate_hit(&text, 200)
                ));
                if hits.len() >= cap {
                    break 'sheets;
                }
            }
        }
    }
    Ok(hits)
}

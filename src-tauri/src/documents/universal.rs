// Universal document extractor - turns many binary/office/archive formats
// into plain text so the model can read them through attachments or read_file.
//
// Supported families:
//   PDF            -> pdf-extract crate
//   OOXML office   -> docx/docm/pptx/xlsx (zip + xml, calamine for sheets)
//   ODF (LibreOffice) -> odt/odp text, ods via calamine
//   Spreadsheets   -> xls/xlsb/xlsx/xlsm/ods via calamine (markdown tables)
//   EPUB           -> zip -> html -> text
//   EML            -> mail-parser (headers + body)
//   RTF            -> control-word stripping
//   SQLite         -> schema + bounded row dump (rusqlite, read-only)
use anyhow::Result;
use calamine::Reader as _;
use std::path::Path;

/// Hard cap on extracted text so a huge document cannot flood the context.
const MAX_EXTRACTED_CHARS: usize = 200_000;
/// Bound for spreadsheet dumps (rows x cols).
const MAX_SHEET_ROWS: usize = 200;
const MAX_SHEET_COLS: usize = 30;
const MAX_SHEETS: usize = 10;
/// Bound for SQLite dumps.
const MAX_SQLITE_TABLES: usize = 30;
const MAX_SQLITE_ROWS: usize = 50;
const MAX_SQLITE_COLS: usize = 25;

/// Extensions routed to the universal extractor (binary/compound formats).
pub const DOCUMENT_EXTENSIONS: &[&str] = &[
    // PDF
    "pdf",
    // Microsoft Office OpenXML
    "docx", "docm", "dotx", "dotm",
    "pptx", "ppsx", "potx", "pptm",
    "xlsx", "xlsm", "xltx", "xltm",
    // Legacy Excel (calamine reads the binary format too)
    "xls", "xlsb",
    // OpenDocument (LibreOffice / OpenOffice)
    "odt", "ods", "odp", "odg", "odf",
    // Ebook
    "epub",
    // Email
    "eml",
    // Rich text
    "rtf",
    // Databases
    "sqlite", "sqlite3", "db", "db3", "sqlite-shm", "sqlite-wal",
    // Apple iWork (zip package of protobuf .iwa streams - text is recovered
    // via printable-string extraction)
    "pages", "numbers", "key",
];

pub fn is_document_extension(ext: &str) -> bool {
    DOCUMENT_EXTENSIONS.contains(&ext.to_lowercase().as_str())
}

/// Extract plain text from a supported document. Returns an error with a
/// human-readable reason for unsupported or unreadable formats.
pub fn extract_document_text(path: &Path) -> Result<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let text = match ext.as_str() {
        "pdf" => extract_pdf(path)?,
        "docx" | "docm" | "dotx" | "dotm" => extract_ooxml_word(path)?,
        "pptx" | "ppsx" | "potx" | "pptm" => extract_ooxml_slides(path)?,
        "xlsx" | "xlsm" | "xltx" | "xltm" | "xls" | "xlsb" | "ods" => {
            extract_spreadsheet(path)?
        }
        "odt" | "odg" | "odf" => extract_odf_text(path)?,
        "odp" => extract_odf_text(path)?,
        "epub" => extract_epub(path)?,
        "eml" => extract_eml(path)?,
        "rtf" => extract_rtf(path)?,
        "sqlite" | "sqlite3" | "db" | "db3" => extract_sqlite(path)?,
        "pages" | "numbers" | "key" => extract_iwork(path)?,
        "sqlite-shm" | "sqlite-wal" => {
            anyhow::bail!("SQLite sidecar file ({}), not a database itself", ext)
        }
        _ => anyhow::bail!(
            "Unsupported document format '.{}' - supported: pdf, office (docx/pptx/xlsx/doc/xls), \
             libreoffice (odt/ods/odp), epub, eml, rtf, sqlite",
            ext
        ),
    };

    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        anyhow::bail!("No extractable text found (document may be scanned, image-only or empty)")
    }
    Ok(cap_text(&trimmed))
}

fn cap_text(text: &str) -> String {
    if text.chars().count() <= MAX_EXTRACTED_CHARS {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MAX_EXTRACTED_CHARS).collect();
    out.push_str("\n\n[... extraction truncated to fit context ...]");
    out
}

// ---------------------------------------------------------------------------
// PDF
// ---------------------------------------------------------------------------

mod formats;
mod search;
#[cfg(test)]
mod tests;

pub(crate) use formats::*;
pub(crate) use search::*;


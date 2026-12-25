// Webpage extraction implementation using HTML to Markdown conversion
use crate::web::cache::WebCache;
use crate::web::types::{OpenWebpageRequest, WebToolError, WebpageContent, WebpageSection};
use anyhow::Result;
use reqwest::Client;
use std::sync::OnceLock;
use uuid::Uuid;

const MAX_CONTENT_LENGTH: usize = 200_000; // 200KB limit for cached document
const MAX_HTML_BYTES: usize = 2 * 1024 * 1024; // stop downloading past 2MB
const MODEL_PREVIEW_CHARS: usize = 12_000; // chars returned inline to the model
const MIN_USABLE_CHARS: usize = 200;
const GOOD_USABLE_CHARS: usize = 800;
const FETCH_TIMEOUT_SECS: u64 = 15;

fn http_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(FETCH_TIMEOUT_SECS))
            .connect_timeout(std::time::Duration::from_secs(8))
            .pool_max_idle_per_host(8)
            // Same SSRF redirect guard as fetch_client: never follow a
            // hop onto a metadata/link-local target.
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if crate::web::is_blocked_fetch_url(attempt.url().as_str()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

fn tag_strip_regex() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"<[^>]+>").unwrap())
}

fn href_regex() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r#"href=["']([^"']*)["']"#).unwrap())
}

struct ExtractedPage {
    markdown: String,
    status: String,
    quality_score: u8,
    usable_chars: usize,
    warnings: Vec<String>,
}

pub async fn open_webpage(
    request: OpenWebpageRequest,
    cache: &WebCache,
) -> Result<Vec<WebpageContent>, WebToolError> {
    let client = http_client();
    let mut results = Vec::new();

    for url in request.urls {
        let content = extract_single_page(&client, &url, cache).await?;
        results.push(content);
    }

    Ok(results)
}

async fn extract_single_page(
    client: &Client,
    url: &str,
    cache: &WebCache,
) -> Result<WebpageContent, WebToolError> {
    let document_id = Uuid::new_v4().to_string();

    if crate::web::is_blocked_fetch_url(url) {
        return Err(WebToolError {
            tool: "open_webpage".to_string(),
            message: format!("URL blocked by fetch policy: {}", url),
            details: None,
        });
    }

    let response = client
        .get(url)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.8")
        .send()
        .await
        .map_err(|e| WebToolError {
            tool: "open_webpage".to_string(),
            message: format!("HTTP request failed: {}", e),
            details: None,
        })?;

    if !response.status().is_success() {
        return Err(WebToolError {
            tool: "open_webpage".to_string(),
            message: format!("HTTP error: {}", response.status()),
            details: Some(format!("URL: {}", url)),
        });
    }

    // Bounded read: stop after MAX_HTML_BYTES so huge pages don't stall the tool.
    let mut resp = response;
    let mut html_bytes = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                let remaining = MAX_HTML_BYTES.saturating_sub(html_bytes.len());
                if chunk.len() >= remaining {
                    html_bytes.extend_from_slice(&chunk[..remaining]);
                    break;
                }
                html_bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(e) => {
                return Err(WebToolError {
                    tool: "open_webpage".to_string(),
                    message: format!("Failed to read response: {}", e),
                    details: None,
                })
            }
        }
    }
    let html = String::from_utf8_lossy(&html_bytes).into_owned();

    let title = extract_title(&html);
    let author = extract_meta(&html, "author");
    let published_date = extract_meta_date(&html);
    let modified_date = extract_meta_date_modified(&html);

    let extracted = extract_page_content(&html);
    let (stored_markdown, truncated_for_cache) =
        truncate_chars(&extracted.markdown, MAX_CONTENT_LENGTH);

    let mut warnings = extracted.warnings.clone();
    if truncated_for_cache {
        warnings.push("content_truncated_for_cache".to_string());
    }

    let sections = split_into_sections(&stored_markdown, &document_id);
    let content_length = stored_markdown.len();

    let stored_content = WebpageContent {
        url: url.to_string(),
        document_id: document_id.clone(),
        title,
        author,
        published_date,
        modified_date,
        content: stored_markdown,
        content_length,
        sections,
        extraction_status: extracted.status.clone(),
        quality_score: extracted.quality_score,
        usable_chars: extracted.usable_chars,
        warnings: warnings.clone(),
    };

    cache.set_content(document_id, stored_content.clone()).await;

    let mut model_content = stored_content.clone();
    model_content.content = preview_content(&stored_content.content, MODEL_PREVIEW_CHARS);
    model_content.sections = stored_content
        .sections
        .iter()
        .map(|s| WebpageSection {
            section_id: s.section_id.clone(),
            title: s.title.clone(),
            content: String::new(),
            offset: s.offset,
            length: s.length,
        })
        .collect();

    if stored_content.content_length > MODEL_PREVIEW_CHARS || stored_content.sections.len() > 1 {
        model_content
            .warnings
            .push("large_document_content_is_bounded".to_string());
    }
    if stored_content.extraction_status != "completed" {
        model_content.warnings.push(format!(
            "extraction_status_{}",
            stored_content.extraction_status
        ));
    }

    Ok(model_content)
}

fn extract_page_content(html: &str) -> ExtractedPage {
    let main_html = extract_main_html(html);
    let cleaned = remove_script_style(&main_html);
    let prepared = cleaned.replace("><", ">\n<");

    let markdown = html_to_markdown(&prepared);
    let (mut usable, mut score, mut warnings) = assess_content(&markdown);
    let mut best_markdown = markdown;

    if usable < GOOD_USABLE_CHARS {
        let text = html_to_text(&prepared);
        let (text_usable, text_score, text_warnings) = assess_content(&text);
        if text_usable > usable {
            best_markdown = text;
            usable = text_usable;
            score = text_score;
            warnings = text_warnings;
        }
    }

    let status = if usable == 0 {
        "empty"
    } else if usable < MIN_USABLE_CHARS || score < 55 {
        "partial"
    } else {
        "completed"
    };

    if status != "completed" {
        warnings.push(format!("extraction_{}", status));
    }
    if best_markdown.trim().is_empty() {
        warnings.push("no_text_content_extracted".to_string());
    }

    ExtractedPage {
        markdown: best_markdown,
        status: status.to_string(),
        quality_score: score,
        usable_chars: usable,
        warnings,
    }
}

fn assess_content(text: &str) -> (usize, u8, Vec<String>) {
    let mut total_nonspace = 0usize;
    let mut noise_chars = 0usize;
    let mut warnings = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let nonspace = trimmed.chars().filter(|c| !c.is_whitespace()).count();
        total_nonspace += nonspace;
        if is_noise_line(trimmed) {
            noise_chars += nonspace;
        }
    }

    let usable = total_nonspace.saturating_sub(noise_chars);
    let noise_ratio = if total_nonspace == 0 {
        1.0
    } else {
        noise_chars as f64 / total_nonspace as f64
    };

    let mut score: u8 = if usable >= 4000 {
        95
    } else if usable >= 1500 {
        85
    } else if usable >= GOOD_USABLE_CHARS {
        75
    } else if usable >= 300 {
        55
    } else if usable > 0 {
        35
    } else {
        0
    };

    if noise_ratio > 0.45 {
        score = score.saturating_sub(30);
        warnings.push("mostly_markup_or_script".to_string());
    }
    if usable < 300 {
        warnings.push("thin_content_possible_metadata".to_string());
    }
    if usable == 0 {
        warnings.push("no_usable_text".to_string());
    }

    (usable, score.min(100), warnings)
}

fn is_noise_line(line: &str) -> bool {
    let lower = line.to_lowercase();
    let hits = [
        "function",
        "window.",
        "document.",
        "console.",
        "=>",
        "var ",
        "let ",
        "const ",
        "</",
        "<script",
        "{",
        "}",
        "[object object]",
        "charset=",
        "http-equiv",
        "__next_data__",
        "application/ld+json",
    ]
    .iter()
    .filter(|token| lower.contains(**token))
    .count();
    hits >= 3 || (line.contains('<') && line.contains('>') && line.contains('='))
}

fn extract_main_html(html: &str) -> String {
    for pattern in [
        r"(?is)<article\b[^>]*>(.*?)</article>",
        r"(?is)<main\b[^>]*>(.*?)</main>",
    ] {
        if let Ok(re) = regex::Regex::new(pattern) {
            let mut longest: Option<String> = None;
            for caps in re.captures_iter(html) {
                if let Some(inner) = caps.get(1) {
                    let inner = inner.as_str();
                    if longest
                        .as_ref()
                        .map_or(true, |best| inner.len() > best.len())
                    {
                        longest = Some(inner.to_string());
                    }
                }
            }
            if longest.as_ref().map_or(false, |s| s.len() > 500) {
                return longest.unwrap();
            }
        }
    }

    if let Ok(re) = regex::Regex::new(r"(?is)<body\b[^>]*>(.*?)</body>") {
        if let Some(caps) = re.captures(html) {
            if let Some(body) = caps.get(1) {
                let body = body.as_str();
                if body.len() > 200 {
                    return body.to_string();
                }
            }
        }
    }

    html.to_string()
}

fn remove_script_style(html: &str) -> String {
    let mut out = html.to_string();
    for pattern in [
        r"(?is)<script\b[^>]*>.*?</script>",
        r"(?is)<style\b[^>]*>.*?</style>",
        r"(?is)<noscript\b[^>]*>.*?</noscript>",
        r"(?is)<!--.*?-->",
    ] {
        if let Ok(re) = regex::Regex::new(pattern) {
            out = re.replace_all(&out, "").to_string();
        }
    }
    out
}

fn html_to_markdown(html: &str) -> String {
    let mut markdown = String::new();
    let mut in_pre = false;

    let heading_regex = regex::Regex::new(r#"<h([1-6])[^>]*>(.*?)</h[1-6]>"#).unwrap();

    for line in html.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with("<pre") {
            in_pre = true;
            continue;
        }
        if line.starts_with("</pre>") {
            in_pre = false;
            markdown.push_str("```\n\n");
            continue;
        }
        if in_pre {
            markdown.push_str(line);
            markdown.push('\n');
            continue;
        }

        if let Some(caps) = heading_regex.captures(line) {
            let level: usize = caps
                .get(1)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(1);
            let text = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let text = clean_html_entities(&strip_tags(text));
            if !text.is_empty() {
                markdown.push_str(&format!("{} {}\n\n", "#".repeat(level), text));
            }
            continue;
        }

        if line.contains("<code") {
            let line = line.replace("<code>", "`").replace("</code>", "`");
            let text = clean_html_entities(&strip_tags(&line));
            if !text.is_empty() {
                markdown.push_str(&text);
                markdown.push('\n');
            }
            continue;
        }

        if line.contains("<a ") {
            if let Some((url, text)) = extract_link(line) {
                if !text.is_empty() {
                    markdown.push_str(&format!("[{}]({})\n", text, url));
                    continue;
                }
            }
        }

        if line.starts_with("<li>") {
            let text = clean_html_entities(&strip_tags(line));
            if !text.is_empty() {
                markdown.push_str(&format!("- {}\n", text));
            }
            continue;
        }

        let text = clean_html_entities(&strip_tags(line));
        if !text.is_empty() {
            markdown.push_str(&text);
            markdown.push('\n');
        }
    }

    markdown
}

fn html_to_text(html: &str) -> String {
    let without_tags = strip_tags(html);
    let decoded = clean_html_entities(&without_tags);
    let mut out = String::new();
    for line in decoded.lines() {
        let line = line.trim();
        if line.len() < 2 || is_noise_line(line) {
            continue;
        }
        out.push_str(line);
        out.push_str("\n\n");
    }
    out
}

fn is_markdown_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    if !trimmed.starts_with('#') {
        return false;
    }
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    hashes > 0
        && hashes <= 6
        && trimmed
            .chars()
            .nth(hashes)
            .map(|c| c.is_whitespace())
            .unwrap_or(false)
}

fn extract_link(line: &str) -> Option<(String, String)> {
    let url = href_regex()
        .captures(line)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())?;
    let text = clean_html_entities(&strip_tags(line));
    Some((url, text))
}

fn strip_tags(html: &str) -> String {
    tag_strip_regex().replace_all(html, "").to_string()
}

fn extract_title(html: &str) -> Option<String> {
    let title_regex = regex::Regex::new(r"<title>(.*?)</title>").unwrap();
    title_regex
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| clean_html_entities(m.as_str()))
        .filter(|s| !s.is_empty())
}

fn extract_meta(html: &str, name: &str) -> Option<String> {
    let pattern = format!(
        r#"<meta[^>]*name=["']{}["'][^>]*content=["']([^"']*)["']"#,
        regex::escape(name)
    );
    let meta_regex = regex::Regex::new(&pattern).ok()?;
    meta_regex
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| clean_html_entities(m.as_str()))
        .filter(|s| !s.is_empty())
}

fn extract_meta_property(html: &str, property: &str) -> Option<String> {
    let pattern = format!(
        r#"<meta[^>]*property=["']{}["'][^>]*content=["']([^"']*)["']"#,
        regex::escape(property)
    );
    let meta_regex = regex::Regex::new(&pattern).ok()?;
    meta_regex
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| clean_html_entities(m.as_str()))
        .filter(|s| !s.is_empty())
}

fn extract_meta_date(html: &str) -> Option<String> {
    extract_meta(html, "article:published_time")
        .or_else(|| extract_meta_property(html, "article:published_time"))
        .or_else(|| extract_meta(html, "datePublished"))
        .or_else(|| extract_meta(html, "pubdate"))
        .or_else(|| extract_meta(html, "DC.date"))
}

fn extract_meta_date_modified(html: &str) -> Option<String> {
    extract_meta(html, "article:modified_time")
        .or_else(|| extract_meta_property(html, "article:modified_time"))
        .or_else(|| extract_meta(html, "dateModified"))
        .or_else(|| extract_meta(html, "DC.date.modified"))
}

fn clean_html_entities(text: &str) -> String {
    let text = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    text.trim().to_string()
}

fn truncate_chars(text: &str, max_chars: usize) -> (String, bool) {
    if text.chars().count() <= max_chars {
        return (text.to_string(), false);
    }
    let truncated: String = text.chars().take(max_chars).collect();
    (
        format!(
            "{}\n\n[CONTENT TRUNCATED - Original was {} chars, showing first {} chars]",
            truncated,
            text.chars().count(),
            max_chars
        ),
        true,
    )
}

fn preview_content(content: &str, max_chars: usize) -> String {
    if content.chars().count() <= max_chars {
        return content.to_string();
    }
    let preview: String = content.chars().take(max_chars).collect();
    format!(
        "{}\n\n[PREVIEW TRUNCATED - {} chars total; content_preview is bounded]",
        preview,
        content.chars().count()
    )
}

fn split_into_sections(content: &str, document_id: &str) -> Vec<WebpageSection> {
    let mut sections = Vec::new();
    let mut current_content = String::new();
    let mut current_title: Option<String> = None;
    let mut section_start = 0;

    const SECTION_SIZE: usize = 12_000;

    for line in content.lines() {
        if is_markdown_heading(line) {
            if !current_content.is_empty() {
                let content_len = current_content.len();
                sections.push(WebpageSection {
                    section_id: format!("{}_{}", document_id, sections.len()),
                    title: current_title.clone(),
                    content: current_content.clone(),
                    offset: section_start,
                    length: content_len,
                });
                section_start += content_len;
                current_content.clear();
            }
            current_title = Some(line.trim_start_matches('#').trim().to_string());
        }

        current_content.push_str(line);
        current_content.push('\n');

        if current_content.len() > SECTION_SIZE {
            let content_len = current_content.len();
            sections.push(WebpageSection {
                section_id: format!("{}_{}", document_id, sections.len()),
                title: current_title.clone(),
                content: current_content.clone(),
                offset: section_start,
                length: content_len,
            });
            section_start += content_len;
            current_content.clear();
            current_title = None;
        }
    }

    if !current_content.is_empty() {
        let content_len = current_content.len();
        sections.push(WebpageSection {
            section_id: format!("{}_{}", document_id, sections.len()),
            title: current_title,
            content: current_content,
            offset: section_start,
            length: content_len,
        });
    }

    sections
}

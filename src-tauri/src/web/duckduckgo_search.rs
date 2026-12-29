use crate::web::cache::WebCache;
use crate::web::types::{
    DuckDuckGoSearchItem, DuckDuckGoSearchRequest, DuckDuckGoSearchResult, WebToolError,
};
use anyhow::Result;
use chrono::{TimeZone, Utc};
use reqwest::Client;

const MAX_RESULTS: usize = 10;
const DDG_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

pub async fn duckduckgo_search(
    request: DuckDuckGoSearchRequest,
    cache: &WebCache,
) -> Result<DuckDuckGoSearchResult, WebToolError> {
    let cache_key = search_cache_key(&request);
    if let Some(hit) = cache.get_search(&cache_key).await {
        println!("[SEARCH] cache hit for {}", cache_key);
        return Ok(hit);
    }

    let client = crate::web::fetch_client();
    let start_time = std::time::Instant::now();
    let _search_guard = cache.acquire_search().await;
    cache.wait_search_slot().await;

    let items = fetch_duckduckgo(&client, &request).await?;

    let total_results = items.len();
    let search_time_ms = Some(start_time.elapsed().as_millis() as u64);
    let now_local = chrono::Local::now();
    let result = DuckDuckGoSearchResult {
        query: request.query.clone(),
        current_date: now_local.format("%Y-%m-%d").to_string(),
        current_year: chrono::Datelike::year(&now_local),
        searched_at: now_local.to_rfc3339(),
        results: items,
        total_results,
        search_time_ms,
        blocked: false,
        captcha_required: false,
    };

    if result.total_results > 0 {
        cache.set_search(cache_key, result.clone()).await;
    }

    Ok(result)
}

fn search_cache_key(request: &DuckDuckGoSearchRequest) -> String {
    let q = request
        .query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    format!(
        "{}|{}|{}",
        q,
        request.time_range.as_deref().unwrap_or("all"),
        request.mode.as_deref().unwrap_or("general")
    )
}

fn df_param(time_range: &Option<String>) -> Option<&'static str> {
    match time_range
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .as_str()
    {
        "d" | "day" | "24h" => Some("d"),
        "w" | "week" | "7d" => Some("w"),
        "m" | "month" | "30d" => Some("m"),
        "y" | "year" | "365d" => Some("y"),
        _ => None,
    }
}

fn web_tool_error(message: String) -> WebToolError {
    WebToolError {
        tool: "internet_search".to_string(),
        message,
        details: None,
    }
}

async fn fetch_duckduckgo(
    client: &Client,
    request: &DuckDuckGoSearchRequest,
) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    match fetch_duckduckgo_json(client, request).await {
        Ok(items) => return Ok(items),
        Err(api_err) => {
            eprintln!("[SEARCH] DuckDuckGo JSON API failed: {}", api_err.message);
            match fetch_duckduckgo_post(client, request).await {
                Ok(items) => return Ok(items),
                Err(html_err) => {
                    eprintln!("[SEARCH] DuckDuckGo HTML failed: {}", html_err.message);
                    match fetch_duckduckgo_lite(client, request).await {
                        Ok(items) => Ok(items),
                        Err(lite_err) => {
                            eprintln!("[SEARCH] DuckDuckGo Lite failed: {}", lite_err.message);
                            if api_err.message.contains("challenge")
                                || api_err.message.contains("202")
                                || api_err.message.contains("JSA")
                            {
                                Err(api_err)
                            } else {
                                Err(lite_err)
                            }
                        }
                    }
                }
            }
        }
    }
}

async fn fetch_duckduckgo_json(
    client: &Client,
    request: &DuckDuckGoSearchRequest,
) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    let main_html = fetch_ddg_main_page(client, request).await?;
    let signed_url = extract_signed_api_url(&main_html, request.mode.as_deref())?;
    let body = fetch_ddg_api_raw(client, &signed_url).await?;
    parse_ddg_api_response(&body, request.mode.as_deref())
}

async fn fetch_ddg_main_page(
    client: &Client,
    request: &DuckDuckGoSearchRequest,
) -> Result<String, WebToolError> {
    let mut url = format!(
        "https://duckduckgo.com/?q={}&kl=fr-fr",
        urlencoding::encode(&request.query)
    );
    if let Some(df) = df_param(&request.time_range) {
        url.push_str(&format!("&df={}", df));
    }
    if request.mode.as_deref().unwrap_or("") == "news" {
        url.push_str("&ia=news");
    }

    let response = client
        .get(url)
        .header("User-Agent", DDG_UA)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.8")
        .header("Referer", "https://duckduckgo.com/")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| web_tool_error(format!("DuckDuckGo main page request failed: {}", e)))?;

    let status = response.status();
    if status.as_u16() == 202 {
        return Err(web_tool_error(
            "DuckDuckGo anti-bot challenge on main page (HTTP 202)".to_string(),
        ));
    }
    if !status.is_success() {
        return Err(web_tool_error(format!(
            "DuckDuckGo main page HTTP error: {}",
            status
        )));
    }
    crate::web::read_body_capped(response, 2 * 1024 * 1024)
        .await
        .ok_or_else(|| web_tool_error("DuckDuckGo main page read failed".to_string()))
}

fn extract_signed_api_url(html: &str, mode: Option<&str>) -> Result<String, WebToolError> {
    let re =
        regex::Regex::new(r#"https://links\.duckduckgo\.com/([a-z]+)\.js\?([^"'<>\s]+)"#).unwrap();
    let mut first: Option<(String, String)> = None;
    let mut preferred: Option<(String, String)> = None;

    for caps in re.captures_iter(html) {
        let name = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        let query = caps
            .get(2)
            .map(|m| m.as_str().replace("&amp;", "&"))
            .unwrap_or_default();
        if query.is_empty() {
            continue;
        }
        let item = (name.clone(), query);
        if first.is_none() {
            first = Some(item.clone());
        }
        let want_news = mode == Some("news");
        if (want_news && name.contains("news")) || (!want_news && name == "d") {
            preferred = Some(item);
            break;
        }
    }

    let (name, query) = preferred.or(first).ok_or_else(|| {
        web_tool_error("DuckDuckGo signed API URL not found in main page".to_string())
    })?;
    Ok(format!(
        "https://links.duckduckgo.com/{}.js?{}",
        name, query
    ))
}

async fn fetch_ddg_api_raw(client: &Client, url: &str) -> Result<String, WebToolError> {
    let response = client
        .get(url)
        .header("User-Agent", DDG_UA)
        .header("Accept", "application/json,*/*;q=0.8")
        .header("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.8")
        .header("Referer", "https://duckduckgo.com/")
        .header("Sec-Fetch-Dest", "empty")
        .header("Sec-Fetch-Mode", "cors")
        .header("Sec-Fetch-Site", "same-site")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| web_tool_error(format!("DuckDuckGo API request failed: {}", e)))?;

    let status = response.status();
    let body = crate::web::read_body_capped(response, 2 * 1024 * 1024)
        .await
        .ok_or_else(|| web_tool_error("DuckDuckGo API read failed".to_string()))?;

    if status.as_u16() == 202
        || body.contains("DDG.deep.initialize")
        || body.contains("anomalyDetectionBlock")
        || body.contains("let jsa")
    {
        if let Some(solved) = solve_jsa_challenge(client, &body).await {
            return Ok(solved);
        }
        return Err(web_tool_error(format!(
            "DuckDuckGo anti-bot JSA challenge (HTTP {})",
            status.as_u16()
        )));
    }
    if !status.is_success() {
        return Err(web_tool_error(format!(
            "DuckDuckGo API HTTP error: {}",
            status
        )));
    }
    Ok(body)
}

async fn solve_jsa_challenge(client: &Client, js: &str) -> Option<String> {
    let jsa_re =
        regex::Regex::new(r"(?s)let jsa = (\d+);.*?DDG\.deep\.initialize\('([^']+)'").ok()?;
    let caps = jsa_re.captures(js)?;
    let mut jsa: i64 = caps.get(1)?.as_str().parse().ok()?;
    let init_arg = caps.get(2)?.as_str();

    let call_re = regex::Regex::new(r"jsa = (\w+)\(jsa\);").ok()?;
    let mut applied = false;
    for call in call_re.captures_iter(js) {
        let name = call.get(1)?.as_str();
        let func_re = regex::Regex::new(&format!(
            r"let {}\s*=\s*function\(num\)\s*\{{([^}}]*)\}}",
            regex::escape(name)
        ))
        .ok()?;
        let body = func_re.captures(js)?.get(1)?.as_str();
        let mul_re = regex::Regex::new(r"num \* (\d+)").ok()?;
        let mul = mul_re
            .captures(body)?
            .get(1)?
            .as_str()
            .parse::<i64>()
            .ok()?;
        jsa = jsa.checked_mul(mul)?;
        applied = true;
    }
    if !applied {
        return None;
    }

    let follow = if init_arg.starts_with("http") {
        format!("{}{}", init_arg, jsa)
    } else if init_arg.starts_with('/') {
        format!("https://links.duckduckgo.com{}{}", init_arg, jsa)
    } else {
        format!("https://links.duckduckgo.com/{}{}", init_arg, jsa)
    };

    let response = client
        .get(follow)
        .header("User-Agent", DDG_UA)
        .header("Accept", "application/json,*/*;q=0.8")
        .header("Referer", "https://duckduckgo.com/")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    crate::web::read_body_capped(response, 2 * 1024 * 1024).await
}

fn parse_ddg_api_response(
    body: &str,
    mode: Option<&str>,
) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    let trimmed = body.trim_start();
    if trimmed.starts_with('{') {
        let value: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| web_tool_error(format!("DuckDuckGo API returned invalid JSON: {}", e)))?;
        return parse_ddg_api_json_value(&value);
    }

    if body.contains("DDG.pageLayout.load(") || body.contains("DDG.duckbar.load(") {
        let organic = parse_js_organic(body);
        let news = parse_js_news(body);
        let items = if mode == Some("news") {
            if !news.is_empty() {
                news
            } else {
                organic
            }
        } else {
            organic
        };
        eprintln!("[SEARCH] DuckDuckGo API JS: Found {} results", items.len());
        return Ok(items);
    }

    Err(web_tool_error(
        "DuckDuckGo API returned unrecognized response".to_string(),
    ))
}

fn parse_ddg_api_json_value(
    value: &serde_json::Value,
) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    let results = value
        .get("results")
        .and_then(|r| r.as_array())
        .ok_or_else(|| web_tool_error("DuckDuckGo API JSON missing results array".to_string()))?;

    let mut items = Vec::new();
    for row in results.iter().take(MAX_RESULTS) {
        push_api_result(
            &mut items,
            row.get("t").and_then(|v| v.as_str()).unwrap_or(""),
            row.get("u").and_then(|v| v.as_str()).unwrap_or(""),
            row.get("a").and_then(|v| v.as_str()).unwrap_or(""),
            item_date(row),
        );
    }
    eprintln!("[SEARCH] DuckDuckGo API: Found {} results", items.len());
    Ok(items)
}

fn parse_js_organic(body: &str) -> Vec<DuckDuckGoSearchItem> {
    let mut items = Vec::new();
    for marker in [
        "DDG.pageLayout.load('d',",
        "DDG.pageLayout.load('o',",
        "DDG.pageLayout.load('r',",
    ] {
        let Some(raw) = extract_balanced_after(body, marker, '[', ']') else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some(rows) = value.as_array() else {
            continue;
        };
        for row in rows {
            push_api_result(
                &mut items,
                row.get("t").and_then(|v| v.as_str()).unwrap_or(""),
                row.get("u").and_then(|v| v.as_str()).unwrap_or(""),
                row.get("a").and_then(|v| v.as_str()).unwrap_or(""),
                item_date(row),
            );
            if items.len() >= MAX_RESULTS {
                return items;
            }
        }
        if !items.is_empty() {
            return items;
        }
    }
    items
}

fn parse_js_news(body: &str) -> Vec<DuckDuckGoSearchItem> {
    let mut items = Vec::new();
    let Some(raw) = extract_balanced_after(body, "DDG.duckbar.load('news',", '{', '}') else {
        return items;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return items;
    };
    let Some(rows) = value.get("results").and_then(|r| r.as_array()) else {
        return items;
    };
    for row in rows {
        push_api_result(
            &mut items,
            row.get("title").and_then(|v| v.as_str()).unwrap_or(""),
            row.get("url").and_then(|v| v.as_str()).unwrap_or(""),
            row.get("excerpt").and_then(|v| v.as_str()).unwrap_or(""),
            item_date(row),
        );
        if items.len() >= MAX_RESULTS {
            break;
        }
    }
    items
}

fn push_api_result(
    items: &mut Vec<DuckDuckGoSearchItem>,
    raw_title: &str,
    raw_url: &str,
    raw_desc: &str,
    date: Option<String>,
) {
    if items.len() >= MAX_RESULTS {
        return;
    }
    let title = clean_html_entities(raw_title);
    let description = clean_html_entities(raw_desc);
    let url = clean_duckduckgo_url(raw_url);
    if title.is_empty() || url.is_empty() || !url.starts_with("http") {
        return;
    }
    if is_ad_url(&url) {
        return;
    }
    items.push(DuckDuckGoSearchItem {
        position: items.len() + 1,
        title,
        url: url.clone(),
        description,
        domain: extract_domain(&url),
        published_date: date.clone(),
        modified_date: None,
    });
}

fn is_ad_url(url: &str) -> bool {
    url.contains("duckduckgo.com/y.js")
        || url.contains("ad_provider")
        || url.contains("bing.com/aclick")
}

fn item_date(row: &serde_json::Value) -> Option<String> {
    if let Some(n) = row.get("date").and_then(|v| v.as_i64()).or_else(|| {
        row.get("date")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok())
    }) {
        return epoch_to_rfc3339(n);
    }
    if let Some(da) = row.get("da") {
        if let Some(n) = da.as_i64() {
            return epoch_to_rfc3339(n);
        }
        if let Some(s) = da.as_str() {
            let s = s.trim();
            let has_digit = s.chars().any(|c| c.is_ascii_digit());
            if !s.is_empty()
                && !s.contains("://")
                && has_digit
                && (s.contains('-') || s.contains('/'))
            {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn epoch_to_rfc3339(secs: i64) -> Option<String> {
    Utc.timestamp_opt(secs, 0).single().map(|d| d.to_rfc3339())
}

fn extract_balanced_after(text: &str, marker: &str, open: char, close: char) -> Option<String> {
    let pos = text.find(marker)? + marker.len();
    let start = text[pos..].find(open)? + pos;
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for idx in start..bytes.len() {
        let b = bytes[idx];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        if b == b'"' {
            in_str = true;
            continue;
        }
        if b == open as u8 {
            depth += 1;
        } else if b == close as u8 {
            depth -= 1;
            if depth == 0 {
                return Some(text[start..=idx].to_string());
            }
        }
    }
    None
}

async fn fetch_duckduckgo_post(
    client: &Client,
    request: &DuckDuckGoSearchRequest,
) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    let df = df_param(&request.time_range);
    let form: &[(&str, &str)] = match df {
        Some(d) => &[("q", request.query.as_str()), ("kl", "fr-fr"), ("df", d)],
        None => &[("q", request.query.as_str()), ("kl", "fr-fr")],
    };

    let response = client
        .post("https://html.duckduckgo.com/html/")
        .header("User-Agent", DDG_UA)
        .header("Referer", "https://duckduckgo.com/")
        .header("Origin", "https://duckduckgo.com")
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8",
        )
        .header("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.8")
        .header("Sec-Fetch-Dest", "document")
        .header("Sec-Fetch-Mode", "navigate")
        .header("Sec-Fetch-Site", "same-origin")
        .header("Sec-Fetch-User", "?1")
        .header("Upgrade-Insecure-Requests", "1")
        .form(form)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| web_tool_error(format!("DuckDuckGo HTML request failed: {}", e)))?;

    check_duckduckgo_html_response(response, "DuckDuckGo HTML").await
}

async fn fetch_duckduckgo_lite(
    client: &Client,
    request: &DuckDuckGoSearchRequest,
) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    let mut url = format!(
        "https://lite.duckduckgo.com/lite/?q={}&kl=fr-fr",
        urlencoding::encode(&request.query)
    );
    if let Some(df) = df_param(&request.time_range) {
        url.push_str(&format!("&df={}", df));
    }

    let response = client
        .get(url)
        .header("User-Agent", DDG_UA)
        .header("Referer", "https://duckduckgo.com/")
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.8")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| web_tool_error(format!("DuckDuckGo Lite request failed: {}", e)))?;

    check_duckduckgo_html_response(response, "DuckDuckGo Lite").await
}

async fn check_duckduckgo_html_response(
    response: reqwest::Response,
    label: &str,
) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    let status = response.status();
    if status.as_u16() == 403 || status.as_u16() == 429 {
        return Err(web_tool_error(format!(
            "{} HTTP {} (rate limited)",
            label,
            status.as_u16()
        )));
    }
    if status.as_u16() == 202 {
        return Err(web_tool_error(format!(
            "{} anti-bot challenge (HTTP 202)",
            label
        )));
    }
    if !status.is_success() {
        return Err(web_tool_error(format!("{} HTTP error: {}", label, status)));
    }

    let html = crate::web::read_body_capped(response, 2 * 1024 * 1024)
        .await
        .ok_or_else(|| web_tool_error(format!("{} read failed", label)))?;
    let lower = html.to_lowercase();
    eprintln!("[SEARCH] {} HTML length: {} bytes", label, html.len());

    if lower.contains("captcha")
        || lower.contains("are you a robot")
        || lower.contains("checking your browser")
    {
        return Err(web_tool_error(format!("{} CAPTCHA required", label)));
    }
    if lower.contains("anomaly.js")
        || lower.contains("challenge-form")
        || lower.contains("ddg.deep.initialize")
        || lower.contains("window.execdeep")
        || lower.contains("let jsa")
    {
        return Err(web_tool_error(format!(
            "{} anti-bot JS challenge detected",
            label
        )));
    }

    let items = if label.contains("Lite") {
        parse_duckduckgo_lite_html(&html)?
    } else {
        parse_duckduckgo_html(&html)?
    };

    if items.is_empty() {
        let has_result_markup = lower.contains("result__a")
            || lower.contains("result-link")
            || lower.contains("result__title")
            || lower.contains("links_main")
            || lower.contains("web-result");
        let declared_empty = lower.contains("no-results")
            || lower.contains("no results")
            || lower.contains("did not match")
            || lower.contains("aucun résultat");
        if !has_result_markup && !declared_empty {
            return Err(web_tool_error(format!(
                "{} returned unrecognized HTML (no result markers)",
                label
            )));
        }
    }

    Ok(items)
}

fn parse_duckduckgo_html(html: &str) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    let mut results = Vec::new();
    let title_url_pattern =
        regex::Regex::new(r#"<a[^>]*class="result__a"[^>]*href="([^"]*)"[^>]*>(.*?)</a>"#).unwrap();
    let desc_pattern =
        regex::Regex::new(r#"<a[^>]*class="result__snippet"[^>]*>(.*?)</a>"#).unwrap();

    for caps in title_url_pattern.captures_iter(html) {
        let raw_url = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let raw_title = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        if raw_url.contains("duckduckgo.com/y.js") || raw_url.contains("ad_provider") {
            continue;
        }

        let title = clean_html_entities(raw_title);
        let url = clean_duckduckgo_url(raw_url);
        if url.is_empty() || !url.starts_with("http") {
            continue;
        }

        let start_pos = caps.get(0).map(|m| m.start()).unwrap_or(0);
        let end_pos = html.len().min(start_pos + 4000);
        let search_area = &html[start_pos..end_pos];
        let description = desc_pattern
            .captures(search_area)
            .and_then(|c| c.get(1))
            .map(|m| clean_html_entities(m.as_str()))
            .unwrap_or_default();
        let published_date = extract_class_text(search_area, "result__date");
        let modified_date = extract_class_text(search_area, "result__modified")
            .or_else(|| extract_class_text(search_area, "result__extras__date"));

        results.push(DuckDuckGoSearchItem {
            position: results.len() + 1,
            title,
            url: url.clone(),
            description,
            domain: extract_domain(&url),
            published_date,
            modified_date,
        });
        if results.len() >= MAX_RESULTS {
            break;
        }
    }

    eprintln!("[SEARCH] DuckDuckGo: Found {} results", results.len());
    Ok(results)
}

fn parse_duckduckgo_lite_html(html: &str) -> Result<Vec<DuckDuckGoSearchItem>, WebToolError> {
    let mut results = Vec::new();
    let title_url_pattern =
        regex::Regex::new(r#"<a[^>]*class="result-link"[^>]*href="([^"]*)"[^>]*>(.*?)</a>"#)
            .unwrap();
    let title_url_pattern_alt =
        regex::Regex::new(r#"<b><a[^>]*href="([^"]*)"[^>]*>(.*?)</a></b>"#).unwrap();
    let desc_pattern = regex::Regex::new(r#"<td[^>]*valign="top"[^>]*>(.*?)</td>"#).unwrap();

    for caps in title_url_pattern
        .captures_iter(html)
        .chain(title_url_pattern_alt.captures_iter(html))
    {
        let raw_url = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let raw_title = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        if raw_url.contains("duckduckgo.com/y.js") || raw_url.contains("ad_provider") {
            continue;
        }
        let title = clean_html_entities(raw_title);
        let url = clean_duckduckgo_url(raw_url);
        if url.is_empty() || !url.starts_with("http") {
            continue;
        }
        let start_pos = caps.get(0).map(|m| m.start()).unwrap_or(0);
        let end_pos = html.len().min(start_pos + 2500);
        let search_area = &html[start_pos..end_pos];
        let description = desc_pattern
            .captures(search_area)
            .and_then(|c| c.get(1))
            .map(|m| clean_html_entities(m.as_str()))
            .unwrap_or_default();
        results.push(DuckDuckGoSearchItem {
            position: results.len() + 1,
            title,
            url: url.clone(),
            description,
            domain: extract_domain(&url),
            published_date: extract_class_text(search_area, "result__date"),
            modified_date: extract_class_text(search_area, "result__modified"),
        });
        if results.len() >= MAX_RESULTS {
            break;
        }
    }

    eprintln!("[SEARCH] DuckDuckGo Lite: Found {} results", results.len());
    Ok(results)
}

fn extract_class_text(html: &str, class: &str) -> Option<String> {
    let pattern = format!(
        r#"(?s)<[^>]*class="[^"]*{}[^"]*"[^>]*>(.*?)</[^>]+>"#,
        regex::escape(class)
    );
    let re = regex::Regex::new(&pattern).ok()?;
    re.captures(html)
        .and_then(|c| c.get(1))
        .map(|m| clean_html_entities(m.as_str()))
        .filter(|s| !s.is_empty())
}

fn clean_html_entities(text: &str) -> String {
    let text = regex::Regex::new(r"<[^>]+>").unwrap().replace_all(text, "");
    let text = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    text.trim().to_string()
}

fn clean_duckduckgo_url(url: &str) -> String {
    let mut u = url.trim().to_string();
    if u.starts_with("//") {
        u = format!("https:{}", u);
    }
    if let Some(pos) = u.find("uddg=") {
        let encoded = &u[pos + 5..];
        let encoded = encoded.split('&').next().unwrap_or(encoded);
        if let Ok(decoded) = urlencoding::decode(encoded) {
            return decoded.to_string();
        }
    }
    u
}

fn extract_domain(url: &str) -> String {
    if let Some(parsed) = url::Url::parse(url).ok() {
        parsed.host_str().unwrap_or("unknown").to_string()
    } else {
        "unknown".to_string()
    }
}

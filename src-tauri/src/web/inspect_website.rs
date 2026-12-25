// Website inspection implementation using RDAP, Wayback Machine, and HTML metadata
use crate::web::cache::WebCache;
use crate::web::types::{
    AvailabilityStatus, DomainInfo, EditorialSignals, HistoryInfo, InspectWebsiteRequest,
    PageMetadata, SecurityInfo, WebToolError, WebsiteInspection,
};
use anyhow::Result;
use chrono::Utc;
use reqwest::Client;

pub async fn inspect_website(
    request: InspectWebsiteRequest,
    cache: &WebCache,
) -> Result<Vec<WebsiteInspection>, WebToolError> {
    let mut results = Vec::new();

    for url in &request.urls {
        let inspection = inspect_single_url(url, &request, cache).await?;
        results.push(inspection);
    }

    Ok(results)
}

async fn inspect_single_url(
    url: &str,
    request: &InspectWebsiteRequest,
    cache: &WebCache,
) -> Result<WebsiteInspection, WebToolError> {
    let now = Utc::now();

    if crate::web::is_blocked_fetch_url(url) {
        return Err(WebToolError {
            tool: "inspect_website".to_string(),
            message: format!("URL blocked by fetch policy: {}", url),
            details: None,
        });
    }
    let domain = extract_domain(url);

    let domain_info = if request.include_domain_info {
        get_domain_info(&domain, cache).await
    } else {
        None
    };

    let security_info = get_security_info(url).await;

    let page_metadata = if request.include_page_metadata {
        get_page_metadata(url, cache).await
    } else {
        None
    };

    let history_info = get_history_info(&domain, cache).await;

    let editorial_signals = if request.include_reputation_signals {
        get_editorial_signals(url).await
    } else {
        None
    };

    // Determine availability before moving
    let domain_metadata_available = domain_info
        .as_ref()
        .map(|_| "available")
        .unwrap_or("unavailable")
        .to_string();
    let page_metadata_available = page_metadata
        .as_ref()
        .map(|_| "available")
        .unwrap_or("unavailable")
        .to_string();
    let historical_data_available = history_info
        .as_ref()
        .map(|_| "available")
        .unwrap_or("unavailable")
        .to_string();

    Ok(WebsiteInspection {
        url: url.to_string(),
        inspection_timestamp: now,
        inspection_timezone: "UTC".to_string(),
        current_date: now.format("%Y-%m-%d").to_string(),
        current_day: now.format("%A").to_string(),
        domain: domain_info,
        security: security_info,
        page: page_metadata,
        history: history_info,
        editorial_signals: editorial_signals,
        availability: AvailabilityStatus {
            domain_metadata: domain_metadata_available,
            page_metadata: page_metadata_available,
            historical_data: historical_data_available,
        },
    })
}

fn extract_domain(url: &str) -> String {
    if let Ok(parsed) = url::Url::parse(url) {
        parsed.host_str().unwrap_or("unknown").to_string()
    } else {
        "unknown".to_string()
    }
}

async fn get_domain_info(domain: &str, cache: &WebCache) -> Option<DomainInfo> {
    // Check cache first
    if let Some(cached) = cache.get_domain(domain).await {
        return Some(cached);
    }

    let client = crate::web::fetch_client();

    // Try RDAP (modern WHOIS replacement)
    let rdap_url = format!("https://rdap.org/domain/{}", domain);

    let creation_date = match client
        .get(&rdap_url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {
            if let Ok(json) = response.json::<serde_json::Value>().await {
                extract_registration_date(&json)
            } else {
                None
            }
        }
        _ => None,
    };

    // Calculate domain age if we have creation date
    let domain_age_days = creation_date.as_ref().and_then(|date_str| {
        if let Ok(dt) = chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
            let now = Utc::now().naive_utc().date();
            Some((now - dt).num_days())
        } else {
            None
        }
    });

    let info = DomainInfo {
        name: domain.to_string(),
        creation_date,
        domain_age_days,
        registrar: None, // Would need more complex RDAP parsing
        country: None,
        hosting_provider: None,
        dns: None, // DNS requires trust-dns which conflicts with SQLite
    };

    // Cache the result
    cache.set_domain(domain.to_string(), info.clone()).await;

    Some(info)
}

fn extract_registration_date(json: &serde_json::Value) -> Option<String> {
    // RDAP response has events array with "registration" event
    if let Some(events) = json.get("events").and_then(|e| e.as_array()) {
        for event in events {
            if let Some(event_type) = event.get("eventActor").and_then(|a| a.as_str()) {
                if event_type == "registration" || event_type == "created" {
                    if let Some(date) = event.get("eventDate").and_then(|d| d.as_str()) {
                        // RDAP dates are ISO 8601, extract YYYY-MM-DD
                        return Some(date[..10].to_string());
                    }
                }
            }
        }
    }
    None
}

async fn get_security_info(url: &str) -> Option<SecurityInfo> {
    let client = crate::web::fetch_client();

    // Check if URL is HTTPS
    let https = url.starts_with("https://");

    // Try to fetch the page to check TLS validity and redirects
    let response = client
        .get(url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .ok()?;

    let tls_valid = Some(response.status().is_success());
    let redirect_chain = vec![]; // Would need to follow redirects to build chain

    Some(SecurityInfo {
        https,
        tls_valid,
        redirects_to_https: false, // Would need to check if HTTP redirects to HTTPS
        redirect_chain,
        tls_expiry_date: None, // Would need certificate inspection
    })
}

async fn get_page_metadata(url: &str, cache: &WebCache) -> Option<PageMetadata> {
    // Check cache first
    if let Some(cached) = cache.get_page(url).await {
        return Some(cached);
    }

    let client = crate::web::fetch_client();

    // Fetch HTML head only for metadata
    let response = client
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .ok()?;

    let html = crate::web::read_body_capped(response, 1024 * 1024).await?;

    let metadata = PageMetadata {
        title: extract_title(&html),
        description: extract_meta_content(&html, "description"),
        author: extract_meta_content(&html, "author"),
        publisher: extract_meta_property(&html, "og:site_name")
            .or_else(|| extract_meta_content(&html, "publisher")),
        language: extract_html_lang(&html),
        published_date: extract_meta_date_published(&html),
        modified_date: extract_meta_date_modified(&html),
        canonical_url: extract_link_rel(&html, "canonical"),
        site_name: extract_meta_property(&html, "og:site_name"),
        og_image: extract_meta_property(&html, "og:image"),
    };

    // Cache the result
    cache.set_page(url.to_string(), metadata.clone()).await;

    Some(metadata)
}

fn extract_title(html: &str) -> Option<String> {
    let title_regex = regex::Regex::new(r"<title>(.*?)</title>").unwrap();
    title_regex
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| clean_html_entities(m.as_str()))
        .filter(|s| !s.is_empty())
}

fn extract_meta_content(html: &str, name: &str) -> Option<String> {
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

fn extract_html_lang(html: &str) -> Option<String> {
    let lang_regex = regex::Regex::new(r#"<html[^>]*lang=["']([^"']*)["']"#).unwrap();
    lang_regex
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

fn extract_meta_date_published(html: &str) -> Option<String> {
    extract_meta_content(html, "article:published_time")
        .or_else(|| extract_meta_property(html, "article:published_time"))
        .or_else(|| extract_meta_content(html, "datePublished"))
        .or_else(|| extract_meta_content(html, "pubdate"))
}

fn extract_meta_date_modified(html: &str) -> Option<String> {
    extract_meta_content(html, "article:modified_time")
        .or_else(|| extract_meta_property(html, "article:modified_time"))
        .or_else(|| extract_meta_content(html, "dateModified"))
}

fn extract_link_rel(html: &str, rel: &str) -> Option<String> {
    let pattern = format!(
        r#"<link[^>]*rel=["']{}["'][^>]*href=["']([^"']*)["']"#,
        regex::escape(rel)
    );
    let link_regex = regex::Regex::new(&pattern).ok()?;
    link_regex
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| clean_html_entities(m.as_str()))
        .filter(|s| !s.is_empty())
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

async fn get_history_info(domain: &str, cache: &WebCache) -> Option<HistoryInfo> {
    // Check cache first
    if let Some(cached) = cache.get_history(domain).await {
        return Some(cached);
    }

    let client = crate::web::fetch_client();

    // Query Wayback Machine CDX API
    let cdx_url = format!(
        "https://web.archive.org/cdx/search/cdx?url={}&output=json&fl=timestamp&limit=1",
        domain
    );

    let (first_capture, last_capture, capture_count) = match client
        .get(&cdx_url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {
            if let Ok(json) = response.json::<serde_json::Value>().await {
                let first = extract_first_timestamp(&json);
                let last = extract_last_timestamp(&json);
                let count = extract_capture_count(&json);
                (first, last, count)
            } else {
                (None, None, None)
            }
        }
        _ => (None, None, None),
    };

    let history = HistoryInfo {
        first_wayback_capture: first_capture,
        last_wayback_capture: last_capture,
        capture_count,
    };

    // Cache the result
    cache.set_history(domain.to_string(), history.clone()).await;

    Some(history)
}

fn extract_first_timestamp(json: &serde_json::Value) -> Option<String> {
    if let Some(array) = json.as_array() {
        // First element is the column names, second is the first result
        if array.len() > 1 {
            if let Some(result) = array.get(1) {
                if let Some(timestamp) = result.get(0).and_then(|t| t.as_str()) {
                    // Convert YYYYMMDDHHMMSS to YYYY-MM-DD
                    if timestamp.len() >= 8 {
                        return Some(format!(
                            "{}-{}-{}",
                            &timestamp[0..4],
                            &timestamp[4..6],
                            &timestamp[6..8]
                        ));
                    }
                }
            }
        }
    }
    None
}

fn extract_last_timestamp(json: &serde_json::Value) -> Option<String> {
    if let Some(array) = json.as_array() {
        if array.len() > 1 {
            if let Some(result) = array.last() {
                if let Some(timestamp) = result.get(0).and_then(|t| t.as_str()) {
                    if timestamp.len() >= 8 {
                        return Some(format!(
                            "{}-{}-{}",
                            &timestamp[0..4],
                            &timestamp[4..6],
                            &timestamp[6..8]
                        ));
                    }
                }
            }
        }
    }
    None
}

fn extract_capture_count(json: &serde_json::Value) -> Option<usize> {
    if let Some(array) = json.as_array() {
        // Subtract 1 for the header row
        if array.len() > 0 {
            Some(array.len() - 1)
        } else {
            None
        }
    } else {
        None
    }
}

async fn get_editorial_signals(url: &str) -> Option<EditorialSignals> {
    let client = crate::web::fetch_client();

    // Fetch HTML to check for editorial pages
    let response = client
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .ok()?;

    let html = crate::web::read_body_capped(response, 1024 * 1024).await?;

    // Check for common editorial page links
    let about_page = extract_link_rel(&html, "about");
    let contact_page = extract_link_rel(&html, "contact");
    let legal_page = extract_link_rel(&html, "legal").or_else(|| extract_link_rel(&html, "terms"));

    // Check for author
    let author_identified = extract_meta_content(&html, "author").is_some();

    // Check for organization
    let organization_identified = extract_meta_property(&html, "og:site_name").is_some();

    // Check for references (very basic: look for "cite" or "reference" in text)
    let has_references =
        html.to_lowercase().contains("reference") || html.to_lowercase().contains("cite");

    // Determine site type (very basic heuristic)
    let site_type = if html.to_lowercase().contains("blog") {
        Some("blog".to_string())
    } else if html.to_lowercase().contains("news") {
        Some("news".to_string())
    } else if html.to_lowercase().contains("wiki") {
        Some("wiki".to_string())
    } else {
        None
    };

    Some(EditorialSignals {
        about_page,
        contact_page,
        legal_page,
        editorial_policy: None, // Would need more specific detection
        author_identified,
        organization_identified,
        has_references,
        site_type,
    })
}

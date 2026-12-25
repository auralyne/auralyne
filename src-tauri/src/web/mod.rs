// Web tools module - DuckDuckGo Search, Website Inspection, Webpage Extraction
pub mod cache;
pub mod duckduckgo_search;
pub mod inspect_website;
pub mod open_webpage;
pub mod read_webpage_section;
pub mod types;

pub use cache::*;

/// SSRF guard for model-driven fetches. Blocks the classic cloud
/// metadata endpoint and link-local targets; loopback/private addresses
/// stay allowed because fetching a local dev server is a legitimate
/// agent task. Applied before every outbound request — note redirects
/// are followed by reqwest, so a public URL bouncing to a blocked
/// target is still fetched once; the response content is what matters
/// and stays gated at the tool layer.
pub(crate) fn is_blocked_fetch_url(url: &str) -> bool {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return true; // non-HTTP schemes (file://, gopher://…) never fetched
    }
    let host = url
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_matches(|c| c == '[' || c == ']')
        .to_lowercase();
    if host.is_empty() {
        return true;
    }
    // Cloud instance-metadata endpoints — the canonical SSRF target.
    if host == "169.254.169.254"
        || host == "metadata.google.internal"
        || host.ends_with(".metadata.google.internal")
    {
        return true;
    }
    // Link-local IPv4 literal (169.254.0.0/16) and unspecified address.
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let o = ip.octets();
        if o[0] == 169 && o[1] == 254 || o == [0, 0, 0, 0] {
            return true;
        }
    }
    if let Ok(ip6) = host.parse::<std::net::Ipv6Addr>() {
        if ip6.is_unspecified() {
            return true;
        }
    }
    false
}

/// HTTP client for model-driven fetches: the SSRF guard is re-checked on
/// EVERY redirect hop, so a public URL answering 302 to a metadata or
/// link-local target is never followed. `Client::new()` follows
/// redirects blindly — never use it for tool fetches.
pub(crate) fn fetch_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if is_blocked_fetch_url(attempt.url().as_str()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Read a response body as text, stopping after `max_bytes`. `.text()`
/// downloads the whole body first — a huge page could exhaust memory on
/// a metadata-only fetch. Returns None on a stream error.
pub(crate) async fn read_body_capped(
    resp: reqwest::Response,
    max_bytes: usize,
) -> Option<String> {
    use futures_util::StreamExt;
    let mut buf: Vec<u8> = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.ok()?;
        let room = max_bytes.saturating_sub(buf.len());
        if room == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..chunk.len().min(room)]);
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

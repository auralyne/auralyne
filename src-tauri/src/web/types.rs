// Web tools data structures
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// --- DuckDuckGo Search ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuckDuckGoSearchRequest {
    pub query: String,
    #[serde(default)]
    pub time_range: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuckDuckGoSearchResult {
    pub query: String,
    #[serde(default)]
    pub current_date: String,
    #[serde(default)]
    pub current_year: i32,
    #[serde(default)]
    pub searched_at: String,
    pub results: Vec<DuckDuckGoSearchItem>,
    pub total_results: usize,
    pub search_time_ms: Option<u64>,
    pub blocked: bool,
    pub captcha_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuckDuckGoSearchItem {
    pub position: usize,
    pub title: String,
    pub url: String,
    pub description: String,
    pub domain: String,
    #[serde(default)]
    pub published_date: Option<String>,
    #[serde(default)]
    pub modified_date: Option<String>,
}

// --- Website Inspection ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectWebsiteRequest {
    pub urls: Vec<String>,
    pub include_domain_info: bool,
    pub include_page_metadata: bool,
    pub include_reputation_signals: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebsiteInspection {
    pub url: String,
    pub inspection_timestamp: DateTime<Utc>,
    pub inspection_timezone: String,
    pub current_date: String,
    pub current_day: String,
    pub domain: Option<DomainInfo>,
    pub security: Option<SecurityInfo>,
    pub page: Option<PageMetadata>,
    pub history: Option<HistoryInfo>,
    pub editorial_signals: Option<EditorialSignals>,
    pub availability: AvailabilityStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomainInfo {
    pub name: String,
    pub creation_date: Option<String>,
    pub domain_age_days: Option<i64>,
    pub registrar: Option<String>,
    pub country: Option<String>,
    pub hosting_provider: Option<String>,
    pub dns: Option<DnsInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsInfo {
    pub a_records: Vec<String>,
    pub aaaa_records: Vec<String>,
    pub mx_records: Vec<String>,
    pub nameservers: Vec<String>,
    pub txt_records: Vec<String>,
    pub dnssec: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityInfo {
    pub https: bool,
    pub tls_valid: Option<bool>,
    pub redirects_to_https: bool,
    pub redirect_chain: Vec<String>,
    pub tls_expiry_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub language: Option<String>,
    pub published_date: Option<String>,
    pub modified_date: Option<String>,
    pub canonical_url: Option<String>,
    pub site_name: Option<String>,
    pub og_image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryInfo {
    pub first_wayback_capture: Option<String>,
    pub last_wayback_capture: Option<String>,
    pub capture_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorialSignals {
    pub about_page: Option<String>,
    pub contact_page: Option<String>,
    pub legal_page: Option<String>,
    pub editorial_policy: Option<String>,
    pub author_identified: bool,
    pub organization_identified: bool,
    pub has_references: bool,
    pub site_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvailabilityStatus {
    pub domain_metadata: String,
    pub page_metadata: String,
    pub historical_data: String,
}

// --- Webpage Extraction ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenWebpageRequest {
    pub urls: Vec<String>,
    pub include_metadata: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebpageContent {
    pub url: String,
    pub document_id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub published_date: Option<String>,
    pub modified_date: Option<String>,
    pub content: String,
    pub content_length: usize,
    pub sections: Vec<WebpageSection>,
    pub extraction_status: String,
    #[serde(default)]
    pub quality_score: u8,
    #[serde(default)]
    pub usable_chars: usize,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebpageSection {
    pub section_id: String,
    pub title: Option<String>,
    pub content: String,
    pub offset: usize,
    pub length: usize,
}

// --- Webpage Section Reading ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadWebpageSectionRequest {
    pub document_id: String,
    pub section_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebpageSectionResponse {
    pub document_id: String,
    pub section_id: String,
    pub section: WebpageSection,
}

// --- Error Types ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebToolError {
    pub tool: String,
    pub message: String,
    pub details: Option<String>,
}

impl std::fmt::Display for WebToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.tool, self.message)
    }
}

impl std::error::Error for WebToolError {}

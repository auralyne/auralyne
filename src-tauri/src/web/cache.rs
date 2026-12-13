// Simple in-memory cache for web tools with TTL
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{Mutex, RwLock};

const SEARCH_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1200);
const SEARCH_CACHE_TTL_MINUTES: i64 = 15;

#[derive(Clone, Serialize, Deserialize)]
struct CacheEntry<T> {
    data: T,
    expires_at: DateTime<Utc>,
}

pub struct WebCache {
    // Domain metadata cache (24h TTL)
    domain_cache: Arc<RwLock<HashMap<String, CacheEntry<super::types::DomainInfo>>>>,

    // Page metadata cache (1h TTL)
    page_cache: Arc<RwLock<HashMap<String, CacheEntry<super::types::PageMetadata>>>>,

    // History info cache (24h TTL)
    history_cache: Arc<RwLock<HashMap<String, CacheEntry<super::types::HistoryInfo>>>>,

    // Webpage content cache (1h TTL)
    content_cache: Arc<RwLock<HashMap<String, CacheEntry<super::types::WebpageContent>>>>,

    // Search results cache (15min TTL)
    search_cache: Arc<RwLock<HashMap<String, CacheEntry<super::types::DuckDuckGoSearchResult>>>>,
    search_lock: Arc<Mutex<()>>,
    last_search_at: Arc<RwLock<Option<Instant>>>,
}

impl WebCache {
    pub fn new() -> Self {
        Self {
            domain_cache: Arc::new(RwLock::new(HashMap::new())),
            page_cache: Arc::new(RwLock::new(HashMap::new())),
            history_cache: Arc::new(RwLock::new(HashMap::new())),
            content_cache: Arc::new(RwLock::new(HashMap::new())),
            search_cache: Arc::new(RwLock::new(HashMap::new())),
            search_lock: Arc::new(Mutex::new(())),
            last_search_at: Arc::new(RwLock::new(None)),
        }
    }

    /// Get domain info from cache
    pub async fn get_domain(&self, domain: &str) -> Option<super::types::DomainInfo> {
        let cache = self.domain_cache.read().await;
        if let Some(entry) = cache.get(domain) {
            if entry.expires_at > Utc::now() {
                return Some(entry.data.clone());
            }
        }
        None
    }

    /// Set domain info in cache (24h TTL)
    pub async fn set_domain(&self, domain: String, info: super::types::DomainInfo) {
        let mut cache = self.domain_cache.write().await;
        let expires_at = Utc::now() + Duration::hours(24);
        cache.insert(
            domain,
            CacheEntry {
                data: info,
                expires_at,
            },
        );
    }

    /// Get page metadata from cache
    pub async fn get_page(&self, url: &str) -> Option<super::types::PageMetadata> {
        let cache = self.page_cache.read().await;
        if let Some(entry) = cache.get(url) {
            if entry.expires_at > Utc::now() {
                return Some(entry.data.clone());
            }
        }
        None
    }

    /// Set page metadata in cache (1h TTL)
    pub async fn set_page(&self, url: String, metadata: super::types::PageMetadata) {
        let mut cache = self.page_cache.write().await;
        let expires_at = Utc::now() + Duration::hours(1);
        cache.insert(
            url,
            CacheEntry {
                data: metadata,
                expires_at,
            },
        );
    }

    /// Get history info from cache
    pub async fn get_history(&self, domain: &str) -> Option<super::types::HistoryInfo> {
        let cache = self.history_cache.read().await;
        if let Some(entry) = cache.get(domain) {
            if entry.expires_at > Utc::now() {
                return Some(entry.data.clone());
            }
        }
        None
    }

    /// Set history info in cache (24h TTL)
    pub async fn set_history(&self, domain: String, info: super::types::HistoryInfo) {
        let mut cache = self.history_cache.write().await;
        let expires_at = Utc::now() + Duration::hours(24);
        cache.insert(
            domain,
            CacheEntry {
                data: info,
                expires_at,
            },
        );
    }

    /// Get webpage content from cache
    pub async fn get_content(&self, document_id: &str) -> Option<super::types::WebpageContent> {
        let cache = self.content_cache.read().await;
        if let Some(entry) = cache.get(document_id) {
            if entry.expires_at > Utc::now() {
                return Some(entry.data.clone());
            }
        }
        None
    }

    /// Set webpage content in cache (1h TTL)
    pub async fn set_content(&self, document_id: String, content: super::types::WebpageContent) {
        let mut cache = self.content_cache.write().await;
        let expires_at = Utc::now() + Duration::hours(1);
        cache.insert(
            document_id,
            CacheEntry {
                data: content,
                expires_at,
            },
        );
    }

    /// Get search results from cache
    pub async fn get_search(&self, key: &str) -> Option<super::types::DuckDuckGoSearchResult> {
        let cache = self.search_cache.read().await;
        if let Some(entry) = cache.get(key) {
            if entry.expires_at > Utc::now() {
                return Some(entry.data.clone());
            }
        }
        None
    }

    /// Set search results in cache (15min TTL)
    pub async fn set_search(&self, key: String, result: super::types::DuckDuckGoSearchResult) {
        let mut cache = self.search_cache.write().await;
        let expires_at = Utc::now() + Duration::minutes(SEARCH_CACHE_TTL_MINUTES);
        cache.insert(
            key,
            CacheEntry {
                data: result,
                expires_at,
            },
        );
    }

    /// Acquire the single-flight search lock
    pub async fn acquire_search(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.search_lock.lock().await
    }

    /// Enforce a minimum delay between DuckDuckGo requests
    pub async fn wait_search_slot(&self) {
        let wait = {
            let mut last = self.last_search_at.write().await;
            let now = Instant::now();
            let prev = *last;
            let wait = prev
                .map(|p| SEARCH_MIN_INTERVAL.saturating_sub(now.duration_since(p)))
                .unwrap_or_default();
            *last = Some(now);
            wait
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }

}

impl Default for WebCache {
    fn default() -> Self {
        Self::new()
    }
}

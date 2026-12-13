// Web tools commands - Tauri command handlers for web operations
use crate::core::AppState;
use crate::web::{
    duckduckgo_search, inspect_website, open_webpage, read_webpage_section,
    types::{
        DuckDuckGoSearchRequest, InspectWebsiteRequest, OpenWebpageRequest,
        ReadWebpageSectionRequest,
    },
};
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn duckduckgo_search(
    query: String,
    time_range: Option<String>,
    mode: Option<String>,
    state: State<'_, AppState>,
) -> Result<crate::web::types::DuckDuckGoSearchResult, String> {
    println!(
        "[WEB] duckduckgo_search called with query: {}, time_range: {:?}, mode: {:?}",
        query, time_range, mode
    );

    let request = DuckDuckGoSearchRequest {
        query,
        time_range,
        mode,
    };

    // Get web cache from app state
    let cache = Arc::clone(&state.web_cache);
    let cache = cache.lock().await;

    match duckduckgo_search::duckduckgo_search(request, &cache).await {
        Ok(result) => {
            println!(
                "[WEB] duckduckgo_search completed: {} results",
                result.total_results
            );
            Ok(result)
        }
        Err(e) => {
            eprintln!("[WEB] duckduckgo_search failed: {}", e.message);
            Err(e.message)
        }
    }
}

#[tauri::command]
pub async fn inspect_website(
    urls: Vec<String>,
    include_domain_info: bool,
    include_page_metadata: bool,
    include_reputation_signals: bool,
    state: State<'_, AppState>,
) -> Result<Vec<crate::web::types::WebsiteInspection>, String> {
    println!("[WEB] inspect_website called for {} URLs", urls.len());

    let request = InspectWebsiteRequest {
        urls,
        include_domain_info,
        include_page_metadata,
        include_reputation_signals,
    };

    // Get web cache from app state
    let cache = Arc::clone(&state.web_cache);
    let cache = cache.lock().await;

    match inspect_website::inspect_website(request, &*cache).await {
        Ok(results) => {
            println!(
                "[WEB] inspect_website completed: {} inspections",
                results.len()
            );
            Ok(results)
        }
        Err(e) => {
            eprintln!("[WEB] inspect_website failed: {}", e.message);
            Err(e.message)
        }
    }
}

#[tauri::command]
pub async fn open_webpage(
    urls: Vec<String>,
    include_metadata: bool,
    state: State<'_, AppState>,
) -> Result<Vec<crate::web::types::WebpageContent>, String> {
    println!("[WEB] open_webpage called for {} URLs", urls.len());

    let request = OpenWebpageRequest {
        urls,
        include_metadata,
    };

    // Get web cache from app state
    let cache = Arc::clone(&state.web_cache);
    let cache = cache.lock().await;

    match open_webpage::open_webpage(request, &*cache).await {
        Ok(results) => {
            println!("[WEB] open_webpage completed: {} pages", results.len());
            Ok(results)
        }
        Err(e) => {
            eprintln!("[WEB] open_webpage failed: {}", e.message);
            Err(e.message)
        }
    }
}

#[tauri::command]
pub async fn read_webpage_section(
    document_id: String,
    section_id: String,
    state: State<'_, AppState>,
) -> Result<crate::web::types::WebpageSectionResponse, String> {
    println!(
        "[WEB] read_webpage_section called for document: {}, section: {}",
        document_id, section_id
    );

    let request = ReadWebpageSectionRequest {
        document_id,
        section_id,
    };

    // Get web cache from app state
    let cache = Arc::clone(&state.web_cache);
    let cache = cache.lock().await;

    match read_webpage_section::read_webpage_section(request, &*cache).await {
        Ok(result) => {
            println!("[WEB] read_webpage_section completed");
            Ok(result)
        }
        Err(e) => {
            eprintln!("[WEB] read_webpage_section failed: {}", e.message);
            Err(e.message)
        }
    }
}

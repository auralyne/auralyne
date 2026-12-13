// Webpage section reading implementation
use crate::web::cache::WebCache;
use crate::web::types::{ReadWebpageSectionRequest, WebToolError, WebpageSectionResponse};

pub async fn read_webpage_section(
    request: ReadWebpageSectionRequest,
    cache: &WebCache,
) -> Result<WebpageSectionResponse, WebToolError> {
    // Retrieve the document from cache
    let document = cache
        .get_content(&request.document_id)
        .await
        .ok_or_else(|| WebToolError {
            tool: "read_webpage_section".to_string(),
            message: format!("Document not found in cache: {}", request.document_id),
            details: None,
        })?;

    // Find the requested section
    let section = document
        .sections
        .iter()
        .find(|s| s.section_id == request.section_id)
        .ok_or_else(|| WebToolError {
            tool: "read_webpage_section".to_string(),
            message: format!("Section not found: {}", request.section_id),
            details: None,
        })?;

    Ok(WebpageSectionResponse {
        document_id: request.document_id,
        section_id: request.section_id,
        section: section.clone(),
    })
}

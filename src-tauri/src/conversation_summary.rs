// Conversation Summary - Structured summary generation and management
use serde::{Deserialize, Serialize};

/// Structured conversation summary
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationSummary {
    /// Summary version (incremental)
    pub version: u32,

    /// Primary objectives of the conversation
    pub objectives: Vec<String>,

    /// Key facts with exact values
    pub key_facts: Vec<KeyFact>,

    /// Decisions made during conversation
    pub decisions: Vec<Decision>,

    /// Constraints explicitly requested
    pub constraints: Vec<Constraint>,

    /// Ongoing tasks
    pub ongoing_tasks: Vec<Task>,

    /// Unresolved questions
    pub unresolved_questions: Vec<String>,

    /// Information user explicitly asked to keep
    pub user_requests_to_keep: Vec<String>,

    /// Message range covered by this summary
    pub message_range: MessageRange,

    /// Estimated token count
    pub tokens_estimate: usize,

    /// Creation timestamp
    pub created_at: String,
}

/// Key fact with provenance
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyFact {
    pub fact: String,
    pub value: String,
    pub provenance: String,
    pub confidence: f32,
}

/// Decision with context
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Decision {
    pub decision: String,
    pub rationale: String,
    pub context: String,
    pub timestamp: String,
}

/// Constraint with source and priority
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Constraint {
    pub constraint: String,
    pub source: String,   // "user", "model", "inferred"
    pub priority: String, // "high", "medium", "low"
}

/// Ongoing task
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub description: String,
    pub status: String, // "pending", "in_progress", "blocked"
    pub dependencies: Vec<String>,
}

/// Message range covered by summary
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageRange {
    pub start_id: i64,
    pub end_id: i64,
    pub message_count: usize,
}

impl ConversationSummary {
    /// Create a new empty summary
    pub fn new(version: u32, message_range: MessageRange) -> Self {
        Self {
            version,
            objectives: Vec::new(),
            key_facts: Vec::new(),
            decisions: Vec::new(),
            constraints: Vec::new(),
            ongoing_tasks: Vec::new(),
            unresolved_questions: Vec::new(),
            user_requests_to_keep: Vec::new(),
            message_range,
            tokens_estimate: 0,
            created_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    /// Check if summary is valid (not empty)
    pub fn is_valid(&self) -> bool {
        !self.objectives.is_empty()
            || !self.key_facts.is_empty()
            || !self.decisions.is_empty()
            || !self.ongoing_tasks.is_empty()
            || !self.unresolved_questions.is_empty()
    }

    /// Format summary for prompt injection
    pub fn format_for_prompt(&self) -> String {
        let mut output = String::new();

        if !self.objectives.is_empty() {
            output.push_str("OBJECTIVES:\n");
            for obj in &self.objectives {
                output.push_str(&format!("- {}\n", obj));
            }
            output.push('\n');
        }

        if !self.key_facts.is_empty() {
            output.push_str("KEY FACTS:\n");
            for fact in &self.key_facts {
                output.push_str(&format!(
                    "- {}: {} (confidence: {:.2})\n",
                    fact.fact, fact.value, fact.confidence
                ));
            }
            output.push('\n');
        }

        if !self.decisions.is_empty() {
            output.push_str("DECISIONS:\n");
            for decision in &self.decisions {
                output.push_str(&format!(
                    "- {} (rationale: {})\n",
                    decision.decision, decision.rationale
                ));
            }
            output.push('\n');
        }

        if !self.constraints.is_empty() {
            output.push_str("CONSTRAINTS:\n");
            for constraint in &self.constraints {
                output.push_str(&format!(
                    "- [{}] {}\n",
                    constraint.priority, constraint.constraint
                ));
            }
            output.push('\n');
        }

        if !self.ongoing_tasks.is_empty() {
            output.push_str("ONGOING TASKS:\n");
            for task in &self.ongoing_tasks {
                output.push_str(&format!("- [{}] {}\n", task.status, task.description));
            }
            output.push('\n');
        }

        if !self.unresolved_questions.is_empty() {
            output.push_str("UNRESOLVED QUESTIONS:\n");
            for question in &self.unresolved_questions {
                output.push_str(&format!("- {}\n", question));
            }
            output.push('\n');
        }

        if !self.user_requests_to_keep.is_empty() {
            output.push_str("USER REQUESTS TO KEEP:\n");
            for request in &self.user_requests_to_keep {
                output.push_str(&format!("- {}\n", request));
            }
        }

        output
    }
}

/// Generate summary automatically using heuristics (no AI)
/// This extracts key information from messages without using the model
pub fn generate_summary_automatically(
    messages: &[serde_json::Value],
    existing_summary: Option<&ConversationSummary>,
    message_range: MessageRange,
) -> ConversationSummary {
    let mut summary = if let Some(prev) = existing_summary {
        // Start with previous summary and increment version
        ConversationSummary {
            version: prev.version + 1,
            objectives: prev.objectives.clone(),
            key_facts: prev.key_facts.clone(),
            decisions: prev.decisions.clone(),
            constraints: prev.constraints.clone(),
            ongoing_tasks: prev.ongoing_tasks.clone(),
            unresolved_questions: prev.unresolved_questions.clone(),
            user_requests_to_keep: prev.user_requests_to_keep.clone(),
            message_range: message_range.clone(),
            tokens_estimate: 0,
            created_at: chrono::Utc::now().to_rfc3339(),
        }
    } else {
        ConversationSummary::new(1, message_range.clone())
    };

    // Extract information from messages
    for msg in messages {
        let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");
        let content = msg.get("content").and_then(|c| c.as_str()).unwrap_or("");

        match role {
            "user" => {
                // Extract objectives from user questions
                extract_objectives(content, &mut summary);
                // Extract explicit requests to keep
                extract_user_requests(content, &mut summary);
                // Extract constraints
                extract_constraints(content, &mut summary);
            }
            "assistant" => {
                // Extract decisions from assistant responses
                extract_decisions(content, &mut summary);
                // Extract ongoing tasks
                extract_tasks(content, &mut summary);
            }
            "tool" => {
                // Extract key facts from tool results
                extract_facts_from_tool(content, &mut summary);
            }
            _ => {}
        }
    }

    // Remove duplicates
    deduplicate_summary(&mut summary);

    // Estimate tokens
    summary.tokens_estimate = estimate_summary_tokens(&summary);

    summary
}

/// Extract objectives from user message
fn extract_objectives(content: &str, summary: &mut ConversationSummary) {
    let content_lower = content.to_lowercase();
    
    // Look for question patterns
    if content_lower.contains("comment") || content_lower.contains("explain") || 
       content_lower.contains("what") || content_lower.contains("how") ||
       content_lower.contains("why") || content_lower.contains("help") {
        // Extract the question as objective
        let objective = content.trim();
        if objective.len() > 10 && objective.len() < 200 {
            if !summary.objectives.contains(&objective.to_string()) {
                summary.objectives.push(objective.to_string());
            }
        }
    }
}

/// Extract explicit user requests to keep
fn extract_user_requests(content: &str, summary: &mut ConversationSummary) {
    let content_lower = content.to_lowercase();
    
    // Look for explicit requests
    let request_patterns = [
        "remember", "keep in mind", "don't forget", "important", "note that",
        "make sure", "ensure", "always", "never", "must", "should"
    ];
    
    for pattern in request_patterns {
        if content_lower.contains(pattern) {
            let request = content.trim();
            if request.len() > 10 && request.len() < 300 {
                if !summary.user_requests_to_keep.contains(&request.to_string()) {
                    summary.user_requests_to_keep.push(request.to_string());
                }
            }
            break; // Only extract one request per message
        }
    }
}

/// Extract constraints from user message
fn extract_constraints(content: &str, summary: &mut ConversationSummary) {
    let content_lower = content.to_lowercase();
    
    // Look for constraint patterns
    let constraint_patterns = [
        "must", "should", "cannot", "can't", "don't", "do not", "never", "always",
        "only", "except", "unless", "require", "need to", "have to"
    ];
    
    for pattern in constraint_patterns {
        if content_lower.contains(pattern) {
            // Extract sentence containing the constraint
            let sentences: Vec<&str> = content.split('.').collect();
            for sentence in sentences {
                if sentence.to_lowercase().contains(pattern) {
                    let constraint = sentence.trim();
                    if constraint.len() > 5 && constraint.len() < 200 {
                        // Determine priority based on strength
                        let priority = if content_lower.contains("must") || content_lower.contains("never") {
                            "high"
                        } else if content_lower.contains("should") || content_lower.contains("always") {
                            "medium"
                        } else {
                            "low"
                        };
                        
                        let constraint_obj = Constraint {
                            constraint: constraint.to_string(),
                            source: "user".to_string(),
                            priority: priority.to_string(),
                        };
                        
                        // Check for duplicates
                        if !summary.constraints.iter().any(|c| c.constraint == constraint_obj.constraint) {
                            summary.constraints.push(constraint_obj);
                        }
                    }
                }
            }
        }
    }
}

/// Extract decisions from assistant response
fn extract_decisions(content: &str, summary: &mut ConversationSummary) {
    let content_lower = content.to_lowercase();
    
    // Look for decision patterns
    let decision_patterns = [
        "i will", "i'll", "let's", "we should", "i recommend", "i suggest",
        "the best approach", "i propose", "i decided", "i choose"
    ];
    
    for pattern in decision_patterns {
        if content_lower.contains(pattern) {
            // Extract sentence containing the decision
            let sentences: Vec<&str> = content.split('.').collect();
            for sentence in sentences {
                if sentence.to_lowercase().contains(pattern) {
                    let decision = sentence.trim();
                    if decision.len() > 10 && decision.len() < 300 {
                        let decision_obj = Decision {
                            decision: decision.to_string(),
                            rationale: "Extracted from assistant response".to_string(),
                            context: "Conversation context".to_string(),
                            timestamp: chrono::Utc::now().to_rfc3339(),
                        };
                        
                        if !summary.decisions.iter().any(|d| d.decision == decision_obj.decision) {
                            summary.decisions.push(decision_obj);
                        }
                    }
                }
            }
        }
    }
}

/// Extract ongoing tasks from assistant response
fn extract_tasks(content: &str, summary: &mut ConversationSummary) {
    let content_lower = content.to_lowercase();
    
    // Look for task patterns
    let task_patterns = [
        "i need to", "i will need to", "next step", "todo", "task",
        "i should", "i must", "remaining", "pending", "in progress"
    ];
    
    for pattern in task_patterns {
        if content_lower.contains(pattern) {
            // Extract sentence containing the task
            let sentences: Vec<&str> = content.split('.').collect();
            for sentence in sentences {
                if sentence.to_lowercase().contains(pattern) {
                    let task_desc = sentence.trim();
                    if task_desc.len() > 10 && task_desc.len() < 200 {
                        let task = Task {
                            description: task_desc.to_string(),
                            status: "pending".to_string(),
                            dependencies: Vec::new(),
                        };
                        
                        if !summary.ongoing_tasks.iter().any(|t| t.description == task.description) {
                            summary.ongoing_tasks.push(task);
                        }
                    }
                }
            }
        }
    }
}

/// Extract key facts from tool results
fn extract_facts_from_tool(content: &str, summary: &mut ConversationSummary) {
    // Extract file paths, IDs, numbers, etc.
    let mut fact_count = 0;
    
    // Look for file paths
    let path_patterns = ["src/", "C:\\", "/", ".rs", ".py", ".js", ".ts"];
    for pattern in path_patterns {
        if content.contains(pattern) {
            // Extract surrounding context
            if let Some(pos) = content.find(pattern) {
                let mut start = pos.saturating_sub(50);
                let mut end = (pos + 100).min(content.len());
                while start > 0 && !content.is_char_boundary(start) {
                    start -= 1;
                }
                while end < content.len() && !content.is_char_boundary(end) {
                    end += 1;
                }
                let context = &content[start..end];
                
                let fact = KeyFact {
                    fact: format!("File path reference"),
                    value: context.trim().to_string(),
                    provenance: "tool result".to_string(),
                    confidence: 0.7,
                };
                
                if !summary.key_facts.iter().any(|f| f.value == fact.value) {
                    summary.key_facts.push(fact);
                    fact_count += 1;
                    if fact_count >= 3 { break; } // Limit facts per tool result
                }
            }
        }
    }
    
    // Look for numbers/IDs
    let numbers: Vec<&str> = content.split_whitespace()
        .filter(|word| word.chars().all(|c| c.is_numeric() || c == '-' || c == '_'))
        .take(3)
        .collect();
    
    for num in numbers {
        if num.len() > 2 {
            let fact = KeyFact {
                fact: "Numeric identifier".to_string(),
                value: num.to_string(),
                provenance: "tool result".to_string(),
                confidence: 0.6,
            };
            
            if !summary.key_facts.iter().any(|f| f.value == fact.value) {
                summary.key_facts.push(fact);
            }
        }
    }
}

/// Remove duplicates from summary
fn deduplicate_summary(summary: &mut ConversationSummary) {
    // Deduplicate objectives
    summary.objectives.dedup();
    
    // Deduplicate key facts by value
    let mut seen_facts = std::collections::HashSet::new();
    summary.key_facts.retain(|fact| seen_facts.insert(fact.value.clone()));
    
    // Deduplicate decisions
    let mut seen_decisions = std::collections::HashSet::new();
    summary.decisions.retain(|decision| seen_decisions.insert(decision.decision.clone()));
    
    // Deduplicate constraints
    let mut seen_constraints = std::collections::HashSet::new();
    summary.constraints.retain(|constraint| seen_constraints.insert(constraint.constraint.clone()));
    
    // Deduplicate tasks
    let mut seen_tasks = std::collections::HashSet::new();
    summary.ongoing_tasks.retain(|task| seen_tasks.insert(task.description.clone()));
    
    // Deduplicate questions
    summary.unresolved_questions.dedup();
    
    // Deduplicate user requests
    summary.user_requests_to_keep.dedup();
}

/// Estimate token count for summary
fn estimate_summary_tokens(summary: &ConversationSummary) -> usize {
    let json_str = serde_json::to_string(summary).unwrap_or_default();
    // Rough estimate: ~4 chars per token
    (json_str.len() + 3) / 4
}



/// Validate summary JSON structure
pub fn validate_summary(summary: &ConversationSummary) -> Result<(), String> {
    // Check that summary is not empty
    if !summary.is_valid() {
        return Err("Summary is empty - must contain at least one meaningful field".to_string());
    }

    // Validate key facts have values
    for fact in &summary.key_facts {
        if fact.value.is_empty() {
            return Err(format!("Key fact '{}' has empty value", fact.fact));
        }
        if fact.confidence < 0.0 || fact.confidence > 1.0 {
            return Err(format!(
                "Key fact '{}' has invalid confidence: {}",
                fact.fact, fact.confidence
            ));
        }
    }

    // Validate decisions have rationale
    for decision in &summary.decisions {
        if decision.rationale.is_empty() {
            return Err(format!(
                "Decision '{}' has empty rationale",
                decision.decision
            ));
        }
    }

    // Validate constraints have valid priority
    for constraint in &summary.constraints {
        if !["high", "medium", "low"].contains(&constraint.priority.as_str()) {
            return Err(format!(
                "Constraint '{}' has invalid priority: {}",
                constraint.constraint, constraint.priority
            ));
        }
    }

    // Validate tasks have valid status
    for task in &summary.ongoing_tasks {
        if !["pending", "in_progress", "blocked"].contains(&task.status.as_str()) {
            return Err(format!(
                "Task '{}' has invalid status: {}",
                task.description, task.status
            ));
        }
    }

    Ok(())
}


/// Generate summary prompt for llama-server
#[cfg(test)]
pub fn build_summary_prompt(
    old_messages: &[serde_json::Value],
    existing_summary: Option<&ConversationSummary>,
) -> String {
    let messages_text = format_messages_for_summary(old_messages);

    if let Some(prev_summary) = existing_summary {
        format!(
            "You are tasked with updating a conversation summary incrementally.\n\n\
             PREVIOUS SUMMARY:\n{}\n\n\
             NEW MESSAGES TO INCORPORATE:\n{}\n\n\
             INSTRUCTIONS:\n\
             - Update the summary to include information from the new messages\n\
             - Preserve information from the previous summary unless contradicted\n\
             - Do NOT lose key facts, decisions, constraints, or values\n\
             - Use the EXACT SAME JSON structure as the previous summary\n\
             - Return ONLY valid JSON, no additional text\n\
             - Prioritize: objectives, key facts (with exact values), decisions, constraints, ongoing tasks, unresolved questions\n\n\
             JSON structure:\n\
             {{\n\
               \"objectives\": [\"string\"],\n\
               \"key_facts\": [{{\"fact\": \"string\", \"value\": \"string\", \"provenance\": \"string\", \"confidence\": 0.0-1.0}}],\n\
               \"decisions\": [{{\"decision\": \"string\", \"rationale\": \"string\", \"context\": \"string\", \"timestamp\": \"string\"}}],\n\
               \"constraints\": [{{\"constraint\": \"string\", \"source\": \"string\", \"priority\": \"string\"}}],\n\
               \"ongoing_tasks\": [{{\"description\": \"string\", \"status\": \"string\", \"dependencies\": [\"string\"]}}],\n\
               \"unresolved_questions\": [\"string\"],\n\
               \"user_requests_to_keep\": [\"string\"]\n\
             }}",
            serde_json::to_string_pretty(prev_summary).unwrap_or_default(),
            messages_text
        )
    } else {
        format!(
            "You are tasked with creating a structured summary of a conversation.\n\n\
             MESSAGES TO SUMMARIZE:\n{}\n\n\
             INSTRUCTIONS:\n\
             - Create a JSON summary preserving critical information\n\
             - Prioritize: objectives, key facts (with exact values like IDs, paths), decisions, constraints, ongoing tasks, unresolved questions\n\
             - Include any information the user explicitly asked to keep\n\
             - Return ONLY valid JSON, no additional text\n\
             - JSON structure:\n\
             {{\n\
               \"objectives\": [\"string\"],\n\
               \"key_facts\": [{{\"fact\": \"string\", \"value\": \"string\", \"provenance\": \"string\", \"confidence\": 0.0-1.0}}],\n\
               \"decisions\": [{{\"decision\": \"string\", \"rationale\": \"string\", \"context\": \"string\", \"timestamp\": \"string\"}}],\n\
               \"constraints\": [{{\"constraint\": \"string\", \"source\": \"string\", \"priority\": \"string\"}}],\n\
               \"ongoing_tasks\": [{{\"description\": \"string\", \"status\": \"string\", \"dependencies\": [\"string\"]}}],\n\
               \"unresolved_questions\": [\"string\"],\n\
               \"user_requests_to_keep\": [\"string\"]\n\
             }}",
            messages_text
        )
    }
}

/// Format messages for summary generation
#[cfg(test)]
fn format_messages_for_summary(messages: &[serde_json::Value]) -> String {
    let mut output = String::new();

    for (i, msg) in messages.iter().enumerate() {
        let role = msg
            .get("role")
            .and_then(|r| r.as_str())
            .unwrap_or("unknown");
        let content = msg.get("content").and_then(|c| c.as_str()).unwrap_or("");

        output.push_str(&format!("[{}] {}: {}\n", i, role, content));

        // Include tool calls if present
        if let Some(tool_calls) = msg.get("tool_calls").and_then(|tc| tc.as_array()) {
            for tc in tool_calls {
                if let Some(name) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                    output.push_str(&format!("  - Tool call: {}\n", name));
                }
            }
        }

        // Include tool_call_id for tool messages
        if let Some(tool_call_id) = msg.get("tool_call_id").and_then(|v| v.as_str()) {
            output.push_str(&format!("  - Tool result for: {}\n", tool_call_id));
        }
    }

    output
}

/// Parse summary from JSON string
#[cfg(test)]
pub fn parse_summary(json_str: &str) -> Result<ConversationSummary, String> {
    // Try to extract JSON from the response (might have extra text)
    let json_start = json_str.find('{').ok_or("No JSON found in response")?;
    let json_end = json_str.rfind('}').ok_or("No JSON end found in response")?;

    if json_end <= json_start {
        return Err("Invalid JSON structure".to_string());
    }

    let json_content = &json_str[json_start..=json_end];

    serde_json::from_str(json_content).map_err(|e| format!("Failed to parse summary JSON: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_summary_creation() {
        let range = MessageRange {
            start_id: 1,
            end_id: 10,
            message_count: 10,
        };

        let summary = ConversationSummary::new(1, range);
        assert_eq!(summary.version, 1);
        assert!(!summary.is_valid()); // Empty summary should not be valid
    }

    #[test]
    fn test_summary_validation() {
        let range = MessageRange {
            start_id: 1,
            end_id: 10,
            message_count: 10,
        };

        let mut summary = ConversationSummary::new(1, range);
        summary.objectives.push("Test objective".to_string());

        assert!(summary.is_valid());
        assert!(validate_summary(&summary).is_ok());
    }

    #[test]
    fn test_summary_formatting() {
        let range = MessageRange {
            start_id: 1,
            end_id: 10,
            message_count: 10,
        };

        let mut summary = ConversationSummary::new(1, range);
        summary.objectives.push("Build a feature".to_string());
        summary.key_facts.push(KeyFact {
            fact: "API endpoint".to_string(),
            value: "/api/v1/users".to_string(),
            provenance: "user request".to_string(),
            confidence: 0.9,
        });

        let formatted = summary.format_for_prompt();
        assert!(formatted.contains("OBJECTIVES:"));
        assert!(formatted.contains("KEY FACTS:"));
        assert!(formatted.contains("Build a feature"));
        assert!(formatted.contains("/api/v1/users"));
    }

    #[test]
    fn test_parse_summary() {
        let json_str = r#"{
            "version": 1,
            "objectives": ["Test"],
            "key_facts": [{"fact": "test", "value": "value", "provenance": "test", "confidence": 0.8}],
            "decisions": [],
            "constraints": [],
            "ongoing_tasks": [],
            "unresolved_questions": [],
            "user_requests_to_keep": [],
            "message_range": {"start_id": 1, "end_id": 10, "message_count": 10},
            "tokens_estimate": 100,
            "created_at": "2024-01-01T00:00:00Z"
        }"#;

        let summary = parse_summary(json_str).unwrap();
        assert_eq!(summary.version, 1);
        assert_eq!(summary.objectives.len(), 1);
        assert_eq!(summary.key_facts.len(), 1);
    }

    #[test]
    fn test_build_summary_prompt() {
        let messages = vec![
            json!({"role": "user", "content": "Hello"}),
            json!({"role": "assistant", "content": "Hi there"}),
        ];

        let prompt = build_summary_prompt(&messages, None);
        assert!(prompt.contains("creating a structured summary"));
        assert!(prompt.contains("Hello"));
        assert!(prompt.contains("Hi there"));
    }
}

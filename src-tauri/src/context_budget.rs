// Context Budget Manager - Dynamic context budget calculation and management
use serde::{Deserialize, Serialize};

/// Configuration for context budget calculation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextBudgetConfig {
    /// Safety margin as percentage of total context (e.g., 10 = 10%)
    pub safety_margin_percent: u8,
    /// Reserve tokens for output generation
    pub reserve_for_output: usize,
    /// Threshold percentage for triggering compaction (e.g., 75 = 75%)
    pub compaction_threshold_percent: u8,
}

impl Default for ContextBudgetConfig {
    fn default() -> Self {
        Self {
            safety_margin_percent: 10,
            reserve_for_output: 2048,
            compaction_threshold_percent: 75,
        }
    }
}

/// Calculated context budget for a specific model and prompt
#[derive(Debug, Clone)]
pub struct ContextBudget {
    /// Total context size of the model (e.g., 8192, 32768)
    pub model_context_size: usize,
    /// Tokens used by system prompt
    pub system_prompt_tokens: usize,
    /// Tokens used by tool definitions
    pub tools_definition_tokens: usize,
    /// Estimated tokens for chat template overhead
    pub template_tokens: usize,
    /// Total overhead (system + tools + template)
    pub total_overhead: usize,
    /// Budget available for message history
    pub available_for_history: usize,
    /// Threshold for triggering compaction
    pub compaction_threshold: usize,
    /// Configuration used
    pub config: ContextBudgetConfig,
}

impl ContextBudget {
    /// Calculate context budget for a model and prompt components
    ///
    /// # Arguments
    /// * `model_context_size` - Total context size of the model
    /// * `system_prompt_tokens` - Tokens in the system prompt (exact count from llama-server)
    /// * `tools_definition_tokens` - Tokens in tool definitions (exact count from llama-server)
    /// * `template_tokens` - Estimated tokens for chat template overhead
    /// * `config` - Configuration for safety margins and thresholds
    pub fn calculate(
        model_context_size: usize,
        system_prompt_tokens: usize,
        tools_definition_tokens: usize,
        template_tokens: usize,
        config: ContextBudgetConfig,
    ) -> Self {
        let total_overhead = system_prompt_tokens + tools_definition_tokens + template_tokens;
        let safety_margin =
            (model_context_size as f64 * config.safety_margin_percent as f64 / 100.0) as usize;

        let available_for_history = model_context_size
            .saturating_sub(total_overhead)
            .saturating_sub(config.reserve_for_output)
            .saturating_sub(safety_margin);

        let compaction_threshold = (available_for_history as f64
            * config.compaction_threshold_percent as f64
            / 100.0) as usize;

        Self {
            model_context_size,
            system_prompt_tokens,
            tools_definition_tokens,
            template_tokens,
            total_overhead,
            available_for_history,
            compaction_threshold,
            config,
        }
    }

    /// Check if current message history exceeds the compaction threshold
    ///
    /// # Arguments
    /// * `history_tokens` - Exact token count of message history (from llama-server)
    pub fn needs_compaction(&self, history_tokens: usize) -> bool {
        history_tokens > self.compaction_threshold
    }

    /// Get available space after accounting for current history
    pub fn remaining_space(&self, history_tokens: usize) -> usize {
        self.available_for_history.saturating_sub(history_tokens)
    }

    /// Log budget information for debugging
    pub fn log_budget(&self, history_tokens: usize) {
        println!(
            "[CONTEXT BUDGET] Model context: {} tokens",
            self.model_context_size
        );
        println!(
            "[CONTEXT BUDGET] System prompt: {} tokens",
            self.system_prompt_tokens
        );
        println!(
            "[CONTEXT BUDGET] Tools definitions: {} tokens",
            self.tools_definition_tokens
        );
        println!(
            "[CONTEXT BUDGET] Template overhead: {} tokens",
            self.template_tokens
        );
        println!(
            "[CONTEXT BUDGET] Total overhead: {} tokens",
            self.total_overhead
        );
        println!(
            "[CONTEXT BUDGET] Reserve for output: {} tokens",
            self.config.reserve_for_output
        );
        println!(
            "[CONTEXT BUDGET] Safety margin: {} tokens",
            (self.model_context_size as f64 * self.config.safety_margin_percent as f64 / 100.0)
                as usize
        );
        println!(
            "[CONTEXT BUDGET] Available for history: {} tokens",
            self.available_for_history
        );
        println!(
            "[CONTEXT BUDGET] Compaction threshold: {} tokens",
            self.compaction_threshold
        );
        println!(
            "[CONTEXT BUDGET] Current history: {} tokens",
            history_tokens
        );
        println!(
            "[CONTEXT BUDGET] Remaining space: {} tokens",
            self.remaining_space(history_tokens)
        );
        println!(
            "[CONTEXT BUDGET] Needs compaction: {}",
            self.needs_compaction(history_tokens)
        );
    }
}

/// Helper functions for grouping messages into turns
pub mod message_grouping {
    use serde_json::Value;
    use std::collections::HashMap;

    /// Result of splitting messages into recent and old turns
    pub struct SplitResult {
        /// Recent messages that should be kept intact
        pub recent_messages: Vec<Value>,
        /// Old messages that can be compacted (read by tests)
        #[allow(dead_code)]
        pub old_messages: Vec<Value>,
    }

    /// Group messages into conversation turns
    /// A turn starts with "user" and includes all subsequent messages until the next "user"
    /// Never splits assistant messages from their tool results
    ///
    /// # Arguments
    /// * `messages` - Messages excluding system prompt
    ///
    /// # Returns
    /// Vector of turns, where each turn is a vector of messages
    pub fn group_into_turns(messages: &[Value]) -> Vec<Vec<Value>> {
        let mut turns: Vec<Vec<Value>> = Vec::new();
        let mut current_turn: Vec<Value> = Vec::new();

        for msg in messages {
            let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");

            match role {
                "user" => {
                    // New turn starts with user message
                    if !current_turn.is_empty() {
                        turns.push(std::mem::take(&mut current_turn));
                    }
                    current_turn.push(msg.clone());
                }
                "assistant" => {
                    // Assistant messages belong to current turn
                    current_turn.push(msg.clone());
                }
                "tool" => {
                    // Tool messages belong to current turn (they follow assistant)
                    current_turn.push(msg.clone());
                }
                "system" => {
                    // System messages outside initial system prompt are rare
                    // Treat as part of current turn
                    current_turn.push(msg.clone());
                }
                _ => {
                    // Unknown role, treat as part of current turn
                    current_turn.push(msg.clone());
                }
            }
        }

        // Add final turn
        if !current_turn.is_empty() {
            turns.push(current_turn);
        }

        turns
    }

    /// Split messages into recent and old turns
    ///
    /// # Arguments
    /// * `messages` - Messages excluding system prompt
    /// * `keep_recent_turns` - Number of recent turns to keep intact
    ///
    /// # Returns
    /// SplitResult with recent and old messages
    pub fn split_recent_old_turns(messages: &[Value], keep_recent_turns: usize) -> SplitResult {
        let turns = group_into_turns(messages);

        if turns.len() <= keep_recent_turns {
            // All messages are recent
            return SplitResult {
                recent_messages: messages.to_vec(),
                old_messages: Vec::new(),
            };
        }

        // Split at the boundary
        let split_index = turns.len() - keep_recent_turns;

        // Collect old messages (from beginning to split_index)
        let mut old_messages = Vec::new();
        for i in 0..split_index {
            old_messages.extend(turns[i].iter().cloned());
        }

        // Collect recent messages (from split_index to end)
        let mut recent_messages = Vec::new();
        for i in split_index..turns.len() {
            recent_messages.extend(turns[i].iter().cloned());
        }

        SplitResult {
            recent_messages,
            old_messages,
        }
    }

    /// Validate that messages maintain tool call coherence
    ///
    /// # Arguments
    /// * `messages` - Messages to validate
    ///
    /// # Returns
    /// Ok(()) if valid, Err(message) if invalid
    pub fn validate_tool_coherence(messages: &[Value]) -> Result<(), String> {
        let mut pending_tool_calls: HashMap<String, Vec<String>> = HashMap::new();

        for (i, msg) in messages.iter().enumerate() {
            let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");

            match role {
                "assistant" => {
                    // Check for tool_calls in assistant message
                    if let Some(tool_calls) = msg.get("tool_calls").and_then(|tc| tc.as_array()) {
                        for tc in tool_calls {
                            if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                                pending_tool_calls.insert(id.to_string(), vec![i.to_string()]);
                            }
                        }
                    }
                }
                "tool" => {
                    // Check that tool message has matching tool_call_id
                    let tool_call_id = msg.get("tool_call_id").and_then(|tcid| tcid.as_str());
                    if let Some(tcid) = tool_call_id {
                        if !pending_tool_calls.contains_key(tcid) {
                            return Err(format!(
                                "Tool message at index {} has tool_call_id '{}' but no matching assistant tool_call",
                                i, tcid
                            ));
                        }
                        pending_tool_calls.remove(tcid);
                    } else {
                        return Err(format!("Tool message at index {} missing tool_call_id", i));
                    }
                }
                _ => {}
            }
        }

        // Check for unfulfilled tool calls
        if !pending_tool_calls.is_empty() {
            return Err(format!(
                "Assistant messages have tool_calls without matching tool results: {:?}",
                pending_tool_calls.keys().collect::<Vec<_>>()
            ));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_context_budget_calculation() {
        let config = ContextBudgetConfig::default();
        let budget = ContextBudget::calculate(
            8192, // model context size
            1000, // system prompt tokens
            500,  // tools definition tokens
            200,  // template tokens
            config,
        );

        assert_eq!(budget.model_context_size, 8192);
        assert_eq!(budget.total_overhead, 1700);
        assert_eq!(budget.available_for_history, 8192 - 1700 - 2048 - 819);
        assert_eq!(
            budget.compaction_threshold,
            (budget.available_for_history as f64 * 0.75) as usize
        );
    }

    #[test]
    fn test_needs_compaction() {
        let config = ContextBudgetConfig::default();
        let budget = ContextBudget::calculate(8192, 1000, 500, 200, config);

        assert!(!budget.needs_compaction(1000));
        assert!(budget.needs_compaction(budget.compaction_threshold + 1));
    }

    #[test]
    fn test_group_into_turns() {
        let messages = vec![
            json!({"role": "user", "content": "Hello"}),
            json!({"role": "assistant", "content": "Hi there"}),
            json!({"role": "user", "content": "How are you?"}),
            json!({"role": "assistant", "content": "I'm good", "tool_calls": [{"id": "1", "type": "function", "function": {"name": "test"}}]}),
            json!({"role": "tool", "content": "Tool result", "tool_call_id": "1"}),
        ];

        let turns = message_grouping::group_into_turns(&messages);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].len(), 2); // user + assistant
        assert_eq!(turns[1].len(), 3); // user + assistant + tool
    }

    #[test]
    fn test_split_recent_old_turns() {
        let messages = vec![
            json!({"role": "user", "content": "Q1"}),
            json!({"role": "assistant", "content": "A1"}),
            json!({"role": "user", "content": "Q2"}),
            json!({"role": "assistant", "content": "A2"}),
            json!({"role": "user", "content": "Q3"}),
            json!({"role": "assistant", "content": "A3"}),
        ];

        let result = message_grouping::split_recent_old_turns(&messages, 2);
        // With 3 turns and keep_recent=2, we should have 1 old turn (2 messages) and 2 recent turns (4 messages)
        assert_eq!(result.old_messages.len(), 2); // Q1, A1
        assert_eq!(result.recent_messages.len(), 4); // Q2, A2, Q3, A3
    }

    #[test]
    fn test_validate_tool_coherence() {
        let valid_messages = vec![
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "1", "type": "function", "function": {"name": "test"}}]}),
            json!({"role": "tool", "content": "result", "tool_call_id": "1"}),
        ];
        assert!(message_grouping::validate_tool_coherence(&valid_messages).is_ok());

        let invalid_messages =
            vec![json!({"role": "tool", "content": "result", "tool_call_id": "1"})];
        assert!(message_grouping::validate_tool_coherence(&invalid_messages).is_err());
    }

    #[test]
    fn test_split_preserves_tool_coherence() {
        // Test that splitting doesn't break tool call/result pairs
        let messages = vec![
            json!({"role": "user", "content": "Q1"}),
            json!({"role": "assistant", "content": "A1", "tool_calls": [{"id": "1", "type": "function", "function": {"name": "test"}}]}),
            json!({"role": "tool", "content": "result1", "tool_call_id": "1"}),
            json!({"role": "assistant", "content": "A1 continued"}),
            json!({"role": "user", "content": "Q2"}),
            json!({"role": "assistant", "content": "A2", "tool_calls": [{"id": "2", "type": "function", "function": {"name": "test2"}}]}),
            json!({"role": "tool", "content": "result2", "tool_call_id": "2"}),
            json!({"role": "assistant", "content": "A2 continued"}),
            json!({"role": "user", "content": "Q3"}),
            json!({"role": "assistant", "content": "A3"}),
        ];

        let result = message_grouping::split_recent_old_turns(&messages, 1);

        // Validate that both recent and old messages maintain coherence
        assert!(message_grouping::validate_tool_coherence(&result.recent_messages).is_ok());
        assert!(message_grouping::validate_tool_coherence(&result.old_messages).is_ok());

        // Verify recent messages contain Q3 turn
        assert_eq!(result.recent_messages.len(), 2); // Q3, A3
    }

    #[test]
    fn test_budget_with_edge_cases() {
        // Test with very small context
        let config = ContextBudgetConfig::default();
        let budget = ContextBudget::calculate(1024, 500, 200, 100, config);

        assert!(budget.available_for_history < 1024);
        // With very small context, the calculation may result in negative or zero values
        // This is expected behavior - the system should handle it gracefully
        println!(
            "Small context: available={}, threshold={}",
            budget.available_for_history, budget.compaction_threshold
        );
    }

    #[test]
    fn test_budget_with_large_context() {
        // Test with very large context
        let config = ContextBudgetConfig::default();
        let budget = ContextBudget::calculate(131072, 2000, 1000, 500, config);

        assert!(budget.available_for_history > 100000);
        assert!(budget.compaction_threshold > 70000);
    }

    #[test]
    fn test_group_into_turns_with_multiple_tools() {
        let messages = vec![
            json!({"role": "user", "content": "Q"}),
            json!({"role": "assistant", "content": "", "tool_calls": [
                {"id": "1", "type": "function", "function": {"name": "tool1"}},
                {"id": "2", "type": "function", "function": {"name": "tool2"}}
            ]}),
            json!({"role": "tool", "content": "result1", "tool_call_id": "1"}),
            json!({"role": "tool", "content": "result2", "tool_call_id": "2"}),
            json!({"role": "assistant", "content": "Final answer"}),
        ];

        let turns = message_grouping::group_into_turns(&messages);
        assert_eq!(turns.len(), 1); // Single turn
        assert_eq!(turns[0].len(), 5); // user + assistant + 2 tools + assistant
    }

    #[test]
    fn test_split_with_system_prompt() {
        // System prompt should not be included in conversational messages
        let messages = vec![
            json!({"role": "system", "content": "System prompt"}),
            json!({"role": "user", "content": "Q1"}),
            json!({"role": "assistant", "content": "A1"}),
            json!({"role": "user", "content": "Q2"}),
            json!({"role": "assistant", "content": "A2"}),
        ];

        // Skip system prompt (index 0)
        let conversational = &messages[1..];
        let result = message_grouping::split_recent_old_turns(conversational, 1);

        assert_eq!(result.old_messages.len(), 2); // Q1, A1
        assert_eq!(result.recent_messages.len(), 2); // Q2, A2
    }

    #[test]
    fn test_empty_messages() {
        let messages: Vec<serde_json::Value> = vec![];
        let result = message_grouping::split_recent_old_turns(&messages, 3);

        assert!(result.old_messages.is_empty());
        assert!(result.recent_messages.is_empty());
    }

    #[test]
    fn test_single_turn() {
        let messages = vec![
            json!({"role": "user", "content": "Only question"}),
            json!({"role": "assistant", "content": "Only answer"}),
        ];

        let result = message_grouping::split_recent_old_turns(&messages, 3);

        // With only 1 turn and keep_recent=3, all should be recent
        assert!(result.old_messages.is_empty());
        assert_eq!(result.recent_messages.len(), 2);
    }

    #[test]
    fn test_tool_coherence_with_missing_result() {
        let invalid_messages = vec![
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "1", "type": "function", "function": {"name": "test"}}]}),
            // Missing tool result
        ];

        assert!(message_grouping::validate_tool_coherence(&invalid_messages).is_err());
    }

    #[test]
    fn test_tool_coherence_with_extra_result() {
        let invalid_messages = vec![
            json!({"role": "tool", "content": "result", "tool_call_id": "1"}),
            // No matching assistant tool_call
        ];

        assert!(message_grouping::validate_tool_coherence(&invalid_messages).is_err());
    }

    #[test]
    fn test_budget_logging() {
        let config = ContextBudgetConfig::default();
        let budget = ContextBudget::calculate(8192, 1000, 500, 200, config);

        // This should not panic
        budget.log_budget(5000);
    }

    #[test]
    fn test_remaining_space() {
        let config = ContextBudgetConfig::default();
        let budget = ContextBudget::calculate(8192, 1000, 500, 200, config);

        assert_eq!(budget.remaining_space(0), budget.available_for_history);
        assert_eq!(budget.remaining_space(budget.available_for_history), 0);
        assert_eq!(
            budget.remaining_space(budget.available_for_history + 100),
            0
        ); // saturating
    }

    #[test]
    fn test_compaction_threshold_logic() {
        let config = ContextBudgetConfig::default();
        let budget = ContextBudget::calculate(8192, 1000, 500, 200, config);

        // Test that compaction triggers at the right threshold
        let just_below = budget.compaction_threshold - 1;
        let at_threshold = budget.compaction_threshold;
        let above = budget.compaction_threshold + 1;

        assert!(!budget.needs_compaction(just_below));
        assert!(!budget.needs_compaction(at_threshold)); // At threshold does NOT trigger (uses > not >=)
        assert!(budget.needs_compaction(above));
    }

    #[test]
    fn test_budget_calculation_with_zero_overhead() {
        let config = ContextBudgetConfig::default();
        let budget = ContextBudget::calculate(8192, 0, 0, 0, config);

        assert_eq!(budget.total_overhead, 0);
        let expected_available = 8192 - 2048 - (8192 * 10 / 100);
        assert_eq!(budget.available_for_history, expected_available);
    }

    #[test]
    fn test_long_conversation_compaction() {
        // Create a long conversation with 10 turns
        let mut messages = Vec::new();
        for i in 0..10 {
            messages.push(json!({"role": "user", "content": format!("Question {}", i+1)}));
            messages.push(json!({"role": "assistant", "content": format!("Answer {}", i+1)}));
        }

        // Split keeping 3 recent turns
        let result = message_grouping::split_recent_old_turns(&messages, 3);

        // Should have 7 old messages (turns 1-7: user+assistant each) and 6 recent messages (turns 8-10)
        assert_eq!(result.old_messages.len(), 14); // 7 turns * 2 messages
        assert_eq!(result.recent_messages.len(), 6); // 3 turns * 2 messages

        // Validate coherence
        assert!(message_grouping::validate_tool_coherence(&result.old_messages).is_ok());
        assert!(message_grouping::validate_tool_coherence(&result.recent_messages).is_ok());
    }

    #[test]
    fn test_conversation_with_tools_long() {
        // Test compaction with long conversation including tool calls
        let mut messages = Vec::new();
        for i in 0..5 {
            messages.push(json!({"role": "user", "content": format!("Question {}", i+1)}));
            messages.push(json!({"role": "assistant", "content": "", "tool_calls": [{"id": format!("{}", i+1), "type": "function", "function": {"name": "test"}}]}));
            messages.push(json!({"role": "tool", "content": format!("Result {}", i+1), "tool_call_id": format!("{}", i+1)}));
            messages.push(json!({"role": "assistant", "content": format!("Answer {}", i+1)}));
        }

        // Split keeping 2 recent turns
        let result = message_grouping::split_recent_old_turns(&messages, 2);

        // Validate coherence in both parts
        assert!(message_grouping::validate_tool_coherence(&result.old_messages).is_ok());
        assert!(message_grouping::validate_tool_coherence(&result.recent_messages).is_ok());
    }
}

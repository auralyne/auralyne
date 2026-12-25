// Adaptive Conversation Compaction - conversational cycle grouping and selection.
//
// A "cycle" is one full user/assistant interaction: the user message, every
// assistant message carrying tool calls, every tool result, and the final
// assistant answer. Compaction selects whole cycles newest-first until the
// real token budget is exhausted, so tool call/result pairs are never split
// and failed calls are never silently dropped.
//
// The database always keeps the full history; this module only decides which
// cycles are replayed into the next prompt.

use serde_json::Value;
use std::collections::HashSet;

/// One conversational cycle and whether it finished cleanly.
pub struct ConversationCycle {
    /// Chat-format messages (OpenAI roles) belonging to this cycle, in order.
    pub messages: Vec<Value>,
    /// `false` when the cycle still has unanswered tool calls (interrupted
    /// generation). Incomplete cycles must never be dropped by compaction.
    pub complete: bool,
}

/// Group flat chat messages into conversational cycles.
/// A new cycle starts at each `user` message; everything else (assistant,
/// tool, system notes) belongs to the current cycle. Messages before the
/// first user message form a leading cycle of their own.
pub fn group_cycles(messages: &[Value]) -> Vec<ConversationCycle> {
    let mut groups: Vec<Vec<Value>> = Vec::new();
    let mut current: Vec<Value> = Vec::new();

    for msg in messages {
        let is_user = msg.get("role").and_then(|r| r.as_str()) == Some("user");
        if is_user && !current.is_empty() {
            groups.push(std::mem::take(&mut current));
        }
        current.push(msg.clone());
    }
    if !current.is_empty() {
        groups.push(current);
    }

    groups
        .into_iter()
        .map(|msgs| {
            let complete = unanswered_tool_call_ids(&msgs).is_empty();
            ConversationCycle {
                messages: msgs,
                complete,
            }
        })
        .collect()
}

/// IDs of tool calls declared by assistant messages that have no matching
/// `tool` result message inside this message list.
pub fn unanswered_tool_call_ids(messages: &[Value]) -> HashSet<String> {
    let mut declared: HashSet<String> = HashSet::new();
    let mut answered: HashSet<String> = HashSet::new();

    for msg in messages {
        match msg.get("role").and_then(|r| r.as_str()) {
            Some("assistant") => {
                if let Some(tool_calls) = msg.get("tool_calls").and_then(|t| t.as_array()) {
                    for call in tool_calls {
                        if let Some(id) = call.get("id").and_then(|v| v.as_str()) {
                            declared.insert(id.to_string());
                        }
                    }
                }
            }
            Some("tool") => {
                if let Some(id) = msg.get("tool_call_id").and_then(|v| v.as_str()) {
                    answered.insert(id.to_string());
                }
            }
            _ => {}
        }
    }

    declared.difference(&answered).cloned().collect()
}

/// Remove `reasoning_content` from assistant messages. Reasoning is technical
/// model output, not conversation content; dropping it from older cycles frees
/// a large share of the context budget.
pub fn strip_reasoning_content(messages: &[Value]) -> Vec<Value> {
    messages
        .iter()
        .map(|msg| {
            let mut m = msg.clone();
            if m.get("role").and_then(|r| r.as_str()) == Some("assistant") {
                if let Some(obj) = m.as_object_mut() {
                    obj.remove("reasoning_content");
                }
            }
            m
        })
        .collect()
}

/// Truncate oversized `tool` message contents, keeping head and tail so the
/// model retains the beginning and the end (edit confirmations, backup
/// notices) of each result.
pub fn truncate_tool_results(messages: &[Value], max_chars: usize) -> Vec<Value> {
    const MARKER: &str = "\n[... tool result truncated to fit context ...]\n";
    messages
        .iter()
        .map(|msg| {
            let mut m = msg.clone();
            if m.get("role").and_then(|r| r.as_str()) != Some("tool") {
                return m;
            }
            let content = match m.get("content").and_then(|c| c.as_str()) {
                Some(c) => c.to_string(),
                None => return m,
            };
            if content.len() <= max_chars {
                return m;
            }
            let budget = max_chars.saturating_sub(MARKER.len()).max(64);
            let head = budget * 3 / 5;
            let tail = budget - head;
            let head_end = content
                .char_indices()
                .take(head)
                .last()
                .map(|(i, c)| i + c.len_utf8())
                .unwrap_or(0);
            let tail_start = content
                .char_indices()
                .rev()
                .take(tail)
                .last()
                .map(|(i, _)| i)
                .unwrap_or(content.len());
            if tail_start <= head_end {
                return m;
            }
            m["content"] = Value::String(format!(
                "{}{}{}",
                &content[..head_end],
                MARKER,
                &content[tail_start..]
            ));
            m
        })
        .collect()
}

/// Shrink oversized string values inside tool_call arguments, in place.
/// `write_file`/`edit_file` payloads embed whole file contents: in long
/// sessions they are the single biggest token sink of a cycle, and cycle
/// reduction that only touches tool RESULTS leaves them untouched. Only long
/// string VALUES are shortened (head + tail kept); ids, names and the JSON
/// structure are preserved so tool coherence is unaffected. Returns true if
/// anything changed. `arguments` is usually a JSON-encoded string; it is
/// parsed so the big values inside can be found, then re-serialized.
pub fn truncate_tool_call_arguments_in_place(messages: &mut [Value], max_chars: usize) -> bool {
    fn shrink(text: &str, max_chars: usize) -> Option<String> {
        if text.len() <= max_chars {
            return None;
        }
        const MARKER: &str = "\n[... argument truncated to fit context ...]\n";
        let budget = max_chars.saturating_sub(MARKER.len()).max(64);
        let head = budget * 3 / 5;
        let tail = budget - head;
        let head_end = text
            .char_indices()
            .take(head)
            .last()
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(0);
        let tail_start = text
            .char_indices()
            .rev()
            .take(tail)
            .last()
            .map(|(i, _)| i)
            .unwrap_or(text.len());
        if tail_start <= head_end {
            return None;
        }
        Some(format!(
            "{}{}{}",
            &text[..head_end],
            MARKER,
            &text[tail_start..]
        ))
    }

    fn walk(value: &mut Value, max_chars: usize, changed: &mut bool) {
        match value {
            Value::String(s) => {
                if let Some(shrunk) = shrink(s, max_chars) {
                    *s = shrunk;
                    *changed = true;
                }
            }
            Value::Object(map) => {
                for v in map.values_mut() {
                    walk(v, max_chars, changed);
                }
            }
            Value::Array(arr) => {
                for v in arr.iter_mut() {
                    walk(v, max_chars, changed);
                }
            }
            _ => {}
        }
    }

    let mut changed = false;
    for msg in messages.iter_mut() {
        if msg.get("role").and_then(|r| r.as_str()) != Some("assistant") {
            continue;
        }
        let Some(tool_calls) = msg.get_mut("tool_calls").and_then(|t| t.as_array_mut()) else {
            continue;
        };
        for call in tool_calls.iter_mut() {
            let Some(args) = call.pointer_mut("/function/arguments") else {
                continue;
            };
            if let Some(raw) = args.as_str() {
                if let Ok(mut parsed) = serde_json::from_str::<Value>(raw) {
                    let mut inner = false;
                    walk(&mut parsed, max_chars, &mut inner);
                    if inner {
                        if let Ok(s) = serde_json::to_string(&parsed) {
                            *args = Value::String(s);
                            changed = true;
                        }
                    }
                }
            } else {
                walk(args, max_chars, &mut changed);
            }
        }
    }
    changed
}

/// Reduction levels applied to a cycle that does not fit the budget:
///   0 = identity
///   1 = strip reasoning_content
///   2 = level 1 + tool results truncated to 4000 chars
///   3 = level 1 + tool results truncated to 1500 chars
///   4 = level 1 + tool results truncated to 600 chars
///   5 = level 4 + tool call arguments truncated to 1200 chars per value
///   6 = level 5 + tool results truncated to 300 chars + arguments to 400
///   7 = level 6 + tool call arguments emptied entirely ("{}")
///   8 = collapse all but the last 12 tool exchanges, then level 7
///   9 = collapse all but the last 4 tool exchanges, then level 7
///  10 = collapse all but the last exchange, then level 7
/// Tool call ids, names and pairing are never touched.
pub fn reduce_cycle(messages: &[Value], level: u8) -> Vec<Value> {
    let mut out = messages.to_vec();
    if level >= 8 {
        let keep = match level {
            8 => 12,
            9 => 4,
            _ => 1,
        };
        out = collapse_old_exchanges(&out, keep);
    }
    if level >= 1 {
        out = strip_reasoning_content(&out);
    }
    let max_chars = match level {
        2 => 4000,
        3 => 1500,
        4 | 5 => 600,
        6..=10 => 300,
        _ => usize::MAX,
    };
    if level >= 2 {
        out = truncate_tool_results(&out, max_chars);
    }
    if level >= 5 {
        truncate_tool_call_arguments_in_place(&mut out, if level >= 6 { 400 } else { 1200 });
    }
    if level >= 7 {
        empty_tool_call_arguments_in_place(&mut out);
    }
    out
}

/// Collapse all but the `keep` most recent tool-call exchange groups in a
/// message list into a single assistant note. An exchange group is an
/// assistant message carrying `tool_calls` plus its consecutive `tool`
/// replies; dropping whole groups is the only reduction that scales when a
/// single cycle contains dozens of tool iterations (truncating contents
/// still leaves one tool_call JSON envelope per iteration).
///
/// Messages outside exchange groups (user, system, plain assistant texts)
/// before the first group are preserved, and everything from the first kept
/// group onward is preserved verbatim — so tool pairing and the final
/// answer stay coherent. "Other" messages interleaved between dropped
/// groups are dropped with them. The database history is untouched; this
/// only shrinks the prompt-side copy.
pub fn collapse_old_exchanges(messages: &[Value], keep: usize) -> Vec<Value> {
    // Locate closed exchange groups: assistant with tool_calls followed by
    // at least one consecutive tool reply. A pending call (no replies yet)
    // is never collapsed.
    let mut groups: Vec<(usize, usize)> = Vec::new(); // [start, end)
    let mut i = 0;
    while i < messages.len() {
        let is_call = messages[i].get("role").and_then(|r| r.as_str()) == Some("assistant")
            && messages[i]
                .get("tool_calls")
                .and_then(|t| t.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
        if !is_call {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        let mut replies = 0;
        while i < messages.len()
            && messages[i].get("role").and_then(|r| r.as_str()) == Some("tool")
        {
            replies += 1;
            i += 1;
        }
        if replies > 0 {
            groups.push((start, i));
        }
    }

    if groups.len() <= keep {
        return messages.to_vec();
    }

    let dropped = groups.len() - keep;
    // Start of the first KEPT group; everything in
    // [first_group_start, drop_until) belongs to the collapsed span.
    let drop_until = if keep > 0 {
        groups[groups.len() - keep].0
    } else {
        groups.last().map(|g| g.1).unwrap_or(0)
    };
    let first_group_start = groups[0].0;

    let mut out: Vec<Value> = messages[..first_group_start].to_vec();
    // Role MUST be "user", never "assistant": an assistant-role marker
    // teaches the model to imitate it — observed in production where the
    // model literally replied with the marker text and it got persisted
    // as a real assistant message. A bracketed user note is the same
    // convention as the appended datetime context.
    out.push(serde_json::json!({
        "role": "user",
        "content": format!(
            "[Context note — not a user request, do not reply to or repeat this: {} earlier tool call exchange(s) were omitted to fit the context window. Their results remain in the conversation history; continue from the most recent tool results.]",
            dropped
        )
    }));
    out.extend(messages[drop_until.min(messages.len())..].iter().cloned());
    out
}

/// Replace every tool_call argument payload with an empty object. Used only
/// at the strongest reduction level: for OLD cycles the arguments (whole
/// file contents etc.) carry no information the model needs to continue -
/// the tool results already say what happened. Ids and names are preserved.
fn empty_tool_call_arguments_in_place(messages: &mut [Value]) {
    for msg in messages.iter_mut() {
        if msg.get("role").and_then(|r| r.as_str()) != Some("assistant") {
            continue;
        }
        let Some(tool_calls) = msg.get_mut("tool_calls").and_then(|t| t.as_array_mut()) else {
            continue;
        };
        for call in tool_calls.iter_mut() {
            let Some(args) = call.pointer_mut("/function/arguments") else {
                continue;
            };
            *args = if args.is_string() {
                Value::String("{}".to_string())
            } else {
                Value::Object(serde_json::Map::new())
            };
        }
    }
}


/// Greedy newest-to-oldest cycle selection.
///
/// `costs[i]` is the token cost of cycle `i` at its chosen representation,
/// `mandatory[i]` marks cycles that must be kept (the newest cycle and any
/// incomplete cycle). A cycle is kept while it fits in the remaining budget;
/// mandatory cycles are kept even when they exceed it (caller applies
/// reductions beforehand whenever possible).
///
/// Returns one flag per cycle, in original order.
#[cfg(test)]
pub fn select_within_budget(costs: &[usize], mandatory: &[bool], budget: usize) -> Vec<bool> {
    let mut keep = vec![false; costs.len()];
    let mut used = 0usize;
    for i in (0..costs.len()).rev() {
        let is_mandatory = mandatory.get(i).copied().unwrap_or(false);
        if used.saturating_add(costs[i]) <= budget || is_mandatory {
            keep[i] = true;
            used = used.saturating_add(costs[i]);
        }
    }
    keep
}


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn user(text: &str) -> Value {
        json!({"role": "user", "content": text})
    }

    fn assistant(text: &str) -> Value {
        json!({"role": "assistant", "content": text})
    }

    fn assistant_with_calls(calls: &[(&str, &str)]) -> Value {
        let tool_calls: Vec<Value> = calls
            .iter()
            .map(|(id, name)| {
                json!({
                    "id": id,
                    "type": "function",
                    "function": {"name": name, "arguments": "{}"}
                })
            })
            .collect();
        json!({"role": "assistant", "content": "", "tool_calls": tool_calls})
    }

    fn tool_result(id: &str, content: &str) -> Value {
        json!({"role": "tool", "tool_call_id": id, "content": content})
    }

    #[test]
    fn test_group_cycles_plain_conversation() {
        let messages = vec![
            user("Q1"),
            assistant("A1"),
            user("Q2"),
            assistant("A2"),
        ];
        let cycles = group_cycles(&messages);
        assert_eq!(cycles.len(), 2);
        assert!(cycles.iter().all(|c| c.complete));
        assert_eq!(cycles[0].messages.len(), 2);
        assert_eq!(cycles[1].messages.len(), 2);
    }

    #[test]
    fn test_group_cycles_with_tool_calls() {
        let messages = vec![
            user("analyse le projet"),
            assistant_with_calls(&[("call_1", "list_files"), ("call_2", "read_file")]),
            tool_result("call_1", "file1.rs\nfile2.rs"),
            tool_result("call_2", "fn main() {}"),
            assistant("Voici l'analyse"),
            user("suite"),
            assistant("ok"),
        ];
        let cycles = group_cycles(&messages);
        assert_eq!(cycles.len(), 2);
        assert_eq!(cycles[0].messages.len(), 5);
        assert!(cycles[0].complete);
        assert!(cycles[1].complete);
    }

    #[test]
    fn test_incomplete_cycle_detected() {
        // Generation interrupted after tool calls, before results.
        let messages = vec![
            user("Q1"),
            assistant("A1"),
            user("Q2"),
            assistant_with_calls(&[("call_9", "read_file")]),
            // no tool result for call_9
            user("Q3"),
            assistant("A3"),
        ];
        let cycles = group_cycles(&messages);
        assert_eq!(cycles.len(), 3);
        assert!(cycles[0].complete);
        // cycle 1 = user Q2 + assistant with unanswered call -> incomplete
        assert!(!cycles[1].complete);
        assert_eq!(
            unanswered_tool_call_ids(&cycles[1].messages),
            HashSet::from(["call_9".to_string()])
        );
        assert!(cycles[2].complete);
    }

    #[test]
    fn test_failed_tool_call_preserved() {
        // A failed tool call is just a tool message starting with "Error";
        // grouping must keep it inside its cycle.
        let messages = vec![
            user("Q"),
            assistant_with_calls(&[("c1", "run_command")]),
            tool_result("c1", "Error: command failed with exit code 1"),
            assistant("La commande a échoué"),
        ];
        let cycles = group_cycles(&messages);
        assert_eq!(cycles.len(), 1);
        assert!(cycles[0].complete);
        assert_eq!(cycles[0].messages.len(), 4);
        assert!(cycles[0]
            .messages
            .iter()
            .any(|m| m.get("content").and_then(|c| c.as_str())
                == Some("Error: command failed with exit code 1")));
    }

    #[test]
    fn test_strip_reasoning_content() {
        let messages = vec![
            json!({"role": "assistant", "content": "A", "reasoning_content": "long thinking..."}),
            json!({"role": "user", "content": "Q"}),
        ];
        let stripped = strip_reasoning_content(&messages);
        assert!(stripped[0].get("reasoning_content").is_none());
        assert!(stripped[1].get("reasoning_content").is_none());
        assert_eq!(
            stripped[0].get("content").and_then(|c| c.as_str()),
            Some("A")
        );
    }

    #[test]
    fn test_truncate_tool_results_keeps_head_and_tail() {
        let long = format!("HEAD{}TAIL", "x".repeat(10000));
        let messages = vec![tool_result("c1", &long), assistant("done")];
        let truncated = truncate_tool_results(&messages, 500);
        let content = truncated[0].get("content").and_then(|c| c.as_str()).unwrap();
        assert!(content.len() < long.len());
        assert!(content.contains("truncated to fit context"));
        assert!(content.starts_with("HEAD"));
        assert!(content.ends_with("TAIL"));
        // Assistant message untouched
        assert_eq!(
            truncated[1].get("content").and_then(|c| c.as_str()),
            Some("done")
        );
    }

    #[test]
    fn test_reduce_cycle_levels() {
        let big_result = "y".repeat(20000);
        let messages = vec![
            user("Q"),
            json!({"role": "assistant", "content": "", "reasoning_content": "think",
                   "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "read_file", "arguments": "{}"}}]}),
            tool_result("c1", &big_result),
            assistant("A"),
        ];
        let l0 = reduce_cycle(&messages, 0);
        let l1 = reduce_cycle(&messages, 1);
        let l4 = reduce_cycle(&messages, 4);
        // level 0 keeps everything
        assert!(l0[1].get("reasoning_content").is_some());
        // level 1 strips reasoning
        assert!(l1[1].get("reasoning_content").is_none());
        // level 4 truncates the tool result
        let c4 = l4[2].get("content").and_then(|c| c.as_str()).unwrap();
        assert!(c4.len() < big_result.len());
        // tool_call id pairing preserved at every level
        for lvl in [l0, l1, l4] {
            assert_eq!(
                lvl[1].pointer("/tool_calls/0/id").and_then(|v| v.as_str()),
                Some("c1")
            );
            assert_eq!(
                lvl[2].get("tool_call_id").and_then(|v| v.as_str()),
                Some("c1")
            );
        }
    }

    #[test]
    fn test_collapse_old_exchanges() {
        // user + 5 exchanges + final answer; keep 2 -> 3 groups collapsed.
        let mut messages = vec![user("Q")];
        for i in 0..5 {
            let id = format!("c{}", i);
            messages.push(assistant_with_calls(&[(&id, "run_command")]));
            messages.push(tool_result(&id, "ok"));
        }
        messages.push(assistant("done"));

        let collapsed = collapse_old_exchanges(&messages, 2);
        // prefix user + note + 2*(assistant+tool) + final = 7 messages
        assert_eq!(collapsed.len(), 7);
        assert_eq!(
            collapsed[0].get("content").and_then(|c| c.as_str()),
            Some("Q")
        );
        assert!(collapsed[1]
            .get("content")
            .and_then(|c| c.as_str())
            .unwrap()
            .contains("3 earlier tool call exchange(s)"));
        // Kept exchanges preserve ids c3, c4 and the final answer.
        assert_eq!(
            collapsed[2].pointer("/tool_calls/0/id").and_then(|v| v.as_str()),
            Some("c3")
        );
        assert_eq!(
            collapsed[6].get("content").and_then(|c| c.as_str()),
            Some("done")
        );
        // Nothing to collapse when groups <= keep.
        assert_eq!(collapse_old_exchanges(&messages, 10).len(), messages.len());
    }

    #[test]
    fn test_select_within_budget_varies_with_budget() {
        // 6 cycles of cost 100 each.
        let costs = vec![100; 6];
        let mandatory = vec![false, false, false, false, false, true];

        // Budget 250 -> last (mandatory) + 1 more = 2 cycles kept
        let keep = select_within_budget(&costs, &mandatory, 250);
        assert_eq!(keep.iter().filter(|k| **k).count(), 2);
        assert!(keep[5]);

        // Budget 550 -> last + 4 more = 5 cycles kept
        let keep = select_within_budget(&costs, &mandatory, 550);
        assert_eq!(keep.iter().filter(|k| **k).count(), 5);

        // Budget 10000 -> all kept
        let keep = select_within_budget(&costs, &mandatory, 10000);
        assert!(keep.iter().all(|k| *k));

        // Tiny budget -> only mandatory cycle kept
        let keep = select_within_budget(&costs, &mandatory, 10);
        assert_eq!(keep.iter().filter(|k| **k).count(), 1);
        assert!(keep[5]);
    }

    #[test]
    fn test_select_keeps_incomplete_cycles() {
        let costs = vec![100, 100, 100];
        let mandatory = vec![false, true, true]; // cycle 1 incomplete + last
        let keep = select_within_budget(&costs, &mandatory, 150);
        assert!(keep[1]);
        assert!(keep[2]);
        assert!(!keep[0]);
    }

    #[test]
    fn test_oversized_single_cycle() {
        // One giant cycle (cost 9000) + small last cycle.
        let costs = vec![9000, 50];
        let mandatory = vec![false, true];
        // Budget 1000: giant dropped, last kept.
        let keep = select_within_budget(&costs, &mandatory, 1000);
        assert!(!keep[0]);
        assert!(keep[1]);
        // If the giant is mandatory (incomplete), it stays despite budget.
        let mandatory2 = vec![true, true];
        let keep2 = select_within_budget(&costs, &mandatory2, 1000);
        assert!(keep2[0]);
        assert!(keep2[1]);
    }

    #[test]
    fn test_kept_cycles_preserve_tool_coherence() {
        // Simulate selection output and validate with the existing checker.
        let messages = vec![
            user("Q1"),
            assistant_with_calls(&[("a", "read_file"), ("b", "edit_file")]),
            tool_result("a", "content"),
            tool_result("b", "Error: permission denied"),
            assistant("done"),
            user("Q2"),
            assistant("A2"),
        ];
        let cycles = group_cycles(&messages);
        let costs: Vec<usize> = cycles.iter().map(|c| c.messages.len() * 10).collect();
        let mandatory: Vec<bool> = cycles.iter().map(|c| !c.complete).collect();
        // Force keep everything
        let keep = select_within_budget(&costs, &mandatory, 10000);
        let mut kept_messages = Vec::new();
        for (i, k) in keep.iter().enumerate() {
            if *k {
                kept_messages.extend(cycles[i].messages.iter().cloned());
            }
        }
        assert!(crate::context_budget::message_grouping::validate_tool_coherence(
            &kept_messages
        )
        .is_ok());
        // Every declared call has its result, errors included
        assert_eq!(unanswered_tool_call_ids(&kept_messages).len(), 0);
    }

    #[test]
    fn test_leading_messages_without_user() {
        // History starting mid-cycle (e.g. after a previous compaction).
        let messages = vec![
            assistant("suite de la réponse précédente"),
            user("Q"),
            assistant("A"),
        ];
        let cycles = group_cycles(&messages);
        assert_eq!(cycles.len(), 2);
        assert_eq!(cycles[0].messages.len(), 1);
        assert!(cycles[0].complete);
    }
}

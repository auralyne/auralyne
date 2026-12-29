//! Protocol-agnostic streaming accumulator.
//!
//! Each provider protocol parses its own SSE payloads into `NormalizedEvent`s;
//! this module reproduces the exact semantics of the llama.cpp streaming loop
//! in `core/client/generate.rs`: thinking episodes (EPISODE_n markers),
//! repetition-loop guard, tool-call accumulation by index, generation stats,
//! cancellation and `GenerationEndReason` mapping.

use anyhow::Result;
use futures_util::Stream;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex as TokioMutex;

use crate::core::{
    GenerationEndReason, GenerationStats, StreamingToolCall,
};

/// One normalized streaming event, whatever the wire protocol.
#[derive(Debug)]
pub enum NormalizedEvent {
    /// Visible answer text delta.
    Content(String),
    /// Reasoning/thinking delta (displayed in the Thinking zone).
    Reasoning(String),
    /// Partial tool call: `index` groups deltas of one call; `id`/`name`
    /// arrive once (or per-delta for providers that resend them),
    /// `args_delta` is a JSON fragment appended to `arguments`.
    ToolCallDelta {
        index: i32,
        id: Option<String>,
        name: Option<String>,
        args_delta: Option<String>,
    },
    /// Provider signalled a terminal state (maps to GenerationEndReason).
    Finish(GenerationEndReason),
    /// Final usage/cost statistics when the provider reports them.
    Usage(Box<StreamUsage>),
    /// Provider-level error payload mid-stream.
    Error(String),
}

/// Max silence tolerated mid-stream. Providers (especially free tiers)
/// occasionally stall a connection without closing it; without this guard
/// the UI would wait forever. Generous enough for slow prefill on large
/// contexts, short enough to surface a real error instead of a hang.
const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(90);

/// Usage statistics normalized across providers.
#[derive(Debug, Clone, Default)]
pub struct StreamUsage {
    pub prompt_tokens: i32,
    pub generated_tokens: i32,
    pub tokens_per_second: f64,
    pub prefill_tokens_per_second: f64,
    pub prompt_eval_time_ms: f64,
    pub eval_time_ms: f64,
    pub total_time_ms: f64,
}

/// Consume a stream of normalized events and produce the same tuple
/// `LlamaClient::generate_stream` returns.
#[allow(clippy::too_many_arguments)]
pub async fn consume_events<S, F>(
    events: S,
    generation_cancelled: &Arc<TokioMutex<bool>>,
    callback: F,
    starting_episode_id: u32,
    starting_last_was_reasoning: bool,
    window: Option<&tauri::Window>,
    stats: &Arc<TokioMutex<Option<GenerationStats>>>,
) -> Result<(
    String,
    Option<String>,
    Vec<StreamingToolCall>,
    u32,
    bool,
    GenerationEndReason,
)>
where
    S: Stream<Item = Result<NormalizedEvent>> + Unpin,
    F: Fn(String, bool),
{
    futures_util::pin_mut!(events);

    let mut full_content = String::new();
    let mut full_reasoning = String::new();
    let mut content_chunks = 0usize;
    let mut reasoning_chunks = 0usize;

    let mut end_reason = GenerationEndReason::Normal;
    let mut current_episode_id: u32 = starting_episode_id;
    let mut last_was_reasoning = starting_last_was_reasoning;
    let mut reasoning_episodes: HashMap<u32, String> = HashMap::new();
    let mut has_content_since_last_reasoning = false;

    let mut tool_calls: HashMap<i32, StreamingToolCall> = HashMap::new();
    let mut tool_call_stream_announced = false;

    let mut abort_stream = false;
    let mut last_loop_check = 0usize;

    // Decode-speed measurement: providers rarely report tok/s, so measure
    // wall time between the first visible token and the usage event.
    let stream_start = Instant::now();
    let mut first_token_at: Option<Instant> = None;
    let mark_first_token = |first_token_at: &mut Option<Instant>| {
        if first_token_at.is_none() {
            *first_token_at = Some(Instant::now());
        }
    };

    use futures_util::StreamExt;
    loop {
        let next = match tokio::time::timeout(STREAM_IDLE_TIMEOUT, events.next()).await {
            Ok(n) => n,
            Err(_) => {
                println!(
                    "[STREAM] Provider stream stalled: no data for {}s",
                    STREAM_IDLE_TIMEOUT.as_secs()
                );
                end_reason = GenerationEndReason::Error(format!(
                    "Le fournisseur ne répond plus — aucune donnée reçue pendant {}s. Réessaie ou change de modèle.",
                    STREAM_IDLE_TIMEOUT.as_secs()
                ));
                break;
            }
        };
        let Some(event_result) = next else { break };
        if *generation_cancelled.lock().await {
            println!("[CANCEL] API generation cancelled by user, aborting stream");
            end_reason = GenerationEndReason::Cancelled;
            break;
        }
        let event = match event_result {
            Ok(e) => e,
            Err(e) => {
                // Stream-level transport error: keep whatever was already
                // streamed and report it, like the local path does.
                end_reason = GenerationEndReason::Error(e.to_string());
                break;
            }
        };
        match event {
            NormalizedEvent::Content(content) => {
                if content.is_empty() {
                    continue;
                }
                mark_first_token(&mut first_token_at);
                content_chunks += 1;
                // Accumulate first, then move `content` into the callback —
                // avoids a full String clone per streamed token.
                full_content.push_str(&content);
                callback(content, false);
                last_was_reasoning = false;
                has_content_since_last_reasoning = true;
                if full_content.len() >= last_loop_check + 300 {
                    last_loop_check = full_content.len();
                    if let Some(cut) =
                        crate::core::client::generate::repetition_loop_cut(&full_content)
                    {
                        println!(
                            "[STREAM] Repetition loop detected; truncating content at byte {}",
                            cut
                        );
                        full_content.truncate(cut);
                        end_reason = GenerationEndReason::Error(
                            "repetitive loop detected - generation stopped".to_string(),
                        );
                        abort_stream = true;
                    }
                }
            }
            NormalizedEvent::Reasoning(reasoning) => {
                if reasoning.is_empty() {
                    continue;
                }
                mark_first_token(&mut first_token_at);
                // Same episode rules as the llama.cpp path.
                if !last_was_reasoning {
                    current_episode_id += 1;
                    reasoning_episodes.insert(current_episode_id, String::new());
                    has_content_since_last_reasoning = false;
                } else if has_content_since_last_reasoning {
                    current_episode_id += 1;
                    reasoning_episodes.insert(current_episode_id, String::new());
                    has_content_since_last_reasoning = false;
                }
                if !reasoning_episodes.contains_key(&current_episode_id) {
                    reasoning_episodes.insert(current_episode_id, String::new());
                }
                reasoning_chunks += 1;
                let episode_marker = format!("EPISODE_{}:{}", current_episode_id, reasoning);
                callback(episode_marker, true);
                if let Some(ep) = reasoning_episodes.get_mut(&current_episode_id) {
                    ep.push_str(&reasoning);
                }
                full_reasoning.push_str(&reasoning);
                last_was_reasoning = true;
            }
            NormalizedEvent::ToolCallDelta {
                index,
                id,
                name,
                args_delta,
            } => {
                mark_first_token(&mut first_token_at);
                if !tool_call_stream_announced {
                    tool_call_stream_announced = true;
                    if let Some(w) = window {
                        let _ = w.emit("tool_call_streaming", ());
                    }
                }
                let entry = tool_calls.entry(index).or_insert_with(|| {
                    StreamingToolCall::new(
                        id.clone().unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4())),
                        index,
                        String::new(),
                    )
                });
                if let Some(id) = id {
                    entry.id = id;
                }
                if let Some(name) = name {
                    entry.name = name;
                }
                if let Some(args) = args_delta {
                    entry.arguments.push_str(&args);
                }
            }
            NormalizedEvent::Finish(reason) => {
                end_reason = reason;
            }
            NormalizedEvent::Usage(mut usage) => {
                // Providers rarely report tok/s — derive it from the decode
                // window (first token → usage event) when they don't.
                if usage.tokens_per_second <= 0.0 && usage.generated_tokens > 0 {
                    let decode_secs = first_token_at
                        .map(|t| t.elapsed().as_secs_f64())
                        .unwrap_or_else(|| stream_start.elapsed().as_secs_f64());
                    if decode_secs > 0.1 {
                        usage.tokens_per_second =
                            usage.generated_tokens as f64 / decode_secs;
                    }
                }
                *stats.lock().await = Some(GenerationStats {
                    generated_tokens: usage.generated_tokens,
                    prompt_tokens: usage.prompt_tokens,
                    tokens_per_second: usage.tokens_per_second,
                    prefill_tokens_per_second: usage.prefill_tokens_per_second,
                    prompt_eval_time_ms: usage.prompt_eval_time_ms,
                    eval_time_ms: usage.eval_time_ms,
                    total_time_ms: usage.total_time_ms,
                    draft_n: 0,
                    draft_n_accepted: 0,
                });
            }
            NormalizedEvent::Error(msg) => {
                println!("[STREAM] Provider error event: {}", msg);
                end_reason = GenerationEndReason::Error(msg);
                abort_stream = true;
            }
        }
        if abort_stream {
            break;
        }
    }

    println!("[Thinking] API reasoning chunks: {}, content chunks: {}", reasoning_chunks, content_chunks);
    println!("[Thinking] API reasoning length: {}, content length: {}", full_reasoning.len(), full_content.len());

    let reasoning_result = if reasoning_episodes.is_empty() {
        None
    } else {
        let mut episodes_str = String::new();
        // Deterministic order by episode id.
        let mut ids: Vec<u32> = reasoning_episodes.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            if let Some(content) = reasoning_episodes.get(&id) {
                if !episodes_str.is_empty() {
                    episodes_str.push_str("|||");
                }
                episodes_str.push_str(&format!("EPISODE_{}:{}", id, content));
            }
        }
        Some(episodes_str)
    };

    // HashMap::into_values() order is random — sort by index so tool calls
    // execute in the order the model emitted them (same as generate.rs).
    let mut collected_tool_calls: Vec<StreamingToolCall> =
        tool_calls.into_values().collect();
    collected_tool_calls.sort_by_key(|c| c.index);
    if !collected_tool_calls.is_empty() {
        end_reason = GenerationEndReason::ToolCall;
    }

    println!("[STREAM] API generation ended with reason: {:?}", end_reason);

    Ok((
        full_content,
        reasoning_result,
        collected_tool_calls,
        current_episode_id,
        last_was_reasoning,
        end_reason,
    ))
}

/// Shared SSE `data:` line framing: buffers raw bytes across TCP chunk
/// boundaries and yields complete `data:` payloads (skipping comments,
/// `event:` lines and the `[DONE]` sentinel which ends the stream).
/// Returns the payload string, or `None` at end-of-stream.
pub struct SseFramer {
    buf: Vec<u8>,
    done: bool,
}

impl SseFramer {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            done: false,
        }
    }

    /// Feed raw bytes; returns all complete `data:` payloads found.
    /// `saw_done` flips true once `[DONE]` (or stream end) is reached.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(chunk);
        // SSE events are small JSON payloads — an unterminated line past
        // this size means a broken/malicious stream; stop buffering it.
        const MAX_LINE: usize = 8 * 1024 * 1024;
        if self.buf.len() > MAX_LINE && !self.buf.contains(&b'\n') {
            self.done = true;
            self.buf.clear();
            return Vec::new();
        }
        let mut out = Vec::new();
        // Scan with an offset and drain once at the end: draining per line
        // memmoves the whole remaining buffer for every SSE line.
        let mut start = 0usize;
        while let Some(rel) = self.buf[start..].iter().position(|&b| b == b'\n') {
            let nl = start + rel;
            let line = String::from_utf8_lossy(&self.buf[start..=nl]);
            let line = line.trim_end();
            if let Some(payload) = line.strip_prefix("data:") {
                let payload = payload.trim_start();
                if payload == "[DONE]" {
                    self.done = true;
                } else if !payload.is_empty() {
                    out.push(payload.to_string());
                }
            }
            // `event:` lines, comments (`:`), empty lines: ignored here —
            // protocol decoders that need event types parse the raw line
            // via `feed_raw` instead.
            start = nl + 1;
        }
        self.buf.drain(..start);
        out
    }

    /// Variant that also yields `event:` types for protocols that need
    /// them (Anthropic). Returns (event_name, data_payload) pairs; event
    /// name is empty for unnamed data lines.
    pub fn feed_named(&mut self, chunk: &[u8]) -> Vec<(String, String)> {
        self.buf.extend_from_slice(chunk);
        const MAX_LINE: usize = 8 * 1024 * 1024;
        if self.buf.len() > MAX_LINE && !self.buf.contains(&b'\n') {
            self.done = true;
            self.buf.clear();
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut start = 0usize;
        while let Some(rel) = self.buf[start..].iter().position(|&b| b == b'\n') {
            let nl = start + rel;
            let line = String::from_utf8_lossy(&self.buf[start..=nl]);
            let line = line.trim_end();
            if let Some(ev) = line.strip_prefix("event:") {
                // Stash pending event name — handled by caller keeping state.
                // Simpler: emit a marker tuple with empty payload.
                out.push((format!("__event__:{}", ev.trim()), String::new()));
            } else if let Some(payload) = line.strip_prefix("data:") {
                let payload = payload.trim_start();
                if payload == "[DONE]" {
                    self.done = true;
                } else if !payload.is_empty() {
                    out.push((String::new(), payload.to_string()));
                }
            }
            start = nl + 1;
        }
        self.buf.drain(..start);
        out
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Flush any unterminated trailing line at end of stream.
    pub fn finish(&mut self) -> Vec<String> {
        if self.buf.is_empty() {
            return Vec::new();
        }
        let raw = std::mem::take(&mut self.buf);
        let line = String::from_utf8_lossy(&raw);
        let line = line.trim_end();
        if let Some(payload) = line.strip_prefix("data:") {
            let payload = payload.trim_start();
            if payload != "[DONE]" && !payload.is_empty() {
                return vec![payload.to_string()];
            }
        }
        Vec::new()
    }
}

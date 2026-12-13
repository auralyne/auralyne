
/// Pending `ask_user` waits: request_id -> oneshot sender resolved when the
/// frontend submits the user's answer via `submit_ask_user_answer`.
pub(crate) static ASK_USER_WAITERS: std::sync::OnceLock<
    std::sync::Mutex<
        std::collections::HashMap<String, tokio::sync::oneshot::Sender<String>>,
    >,
> = std::sync::OnceLock::new();

pub(crate) fn ask_user_waiters(
) -> &'static std::sync::Mutex<
    std::collections::HashMap<String, tokio::sync::oneshot::Sender<String>>,
> {
    ASK_USER_WAITERS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Maximum number of `ask_user` questions allowed back-to-back. The streak
/// resets when any other tool executes or when a new generation starts, so
/// the model can still ask questions across separate steps of a task.
pub(crate) const MAX_ASK_USER_STREAK: usize = 3;

/// Per-conversation count of consecutive `ask_user` calls.
pub(crate) static ASK_USER_STREAKS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<i64, usize>>,
> = std::sync::OnceLock::new();

pub(crate) fn ask_user_streaks() -> &'static std::sync::Mutex<std::collections::HashMap<i64, usize>> {
    ASK_USER_STREAKS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Tauri command: deliver the user's answer to a pending ask_user question.
/// Returns false when the request is unknown or already resolved.
#[tauri::command]
pub fn submit_ask_user_answer(request_id: String, answer: String) -> bool {
    let waiter = ask_user_waiters()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&request_id);
    match waiter {
        Some(tx) => tx.send(answer).is_ok(),
        None => false,
    }
}

/// Blocking `ask_user` implementation: emits `ask_user_request` so the UI can
/// render the question, then waits for the user's answer (up to 1h, or until
/// generation is cancelled). The answer becomes the tool result so the model
/// resumes with it - inference genuinely pauses while waiting.
pub(crate) async fn ask_user_blocking(
    args_json: Option<&serde_json::Value>,
    window: &tauri::Window,
    conv_id: i64,
    cancelled: &std::sync::Arc<tokio::sync::Mutex<bool>>,
) -> String {
    let question = args_json
        .and_then(|a| a.get("question"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if question.is_empty() {
        return "Error: ask_user requires a non-empty 'question' string".to_string();
    }

    // Enforce the consecutive-question cap before showing the card: once the
    // streak is exhausted the model gets a tool result telling it to proceed.
    {
        let mut streaks = ask_user_streaks()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let streak = streaks.entry(conv_id).or_insert(0);
        if *streak >= MAX_ASK_USER_STREAK {
            return "You have already asked the user 3 questions in a row. Do not ask any more questions - proceed with your best reasonable assumption, state it explicitly in your reply, and continue the task.".to_string();
        }
        *streak += 1;
    }

    let options: Vec<String> = args_json
        .and_then(|a| a.get("options").or_else(|| a.get("choices")))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .take(8)
                .collect()
        })
        .unwrap_or_default();

    let request_id = format!(
        "ask-{}-{}",
        conv_id,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let (tx, mut rx) = tokio::sync::oneshot::channel::<String>();
    ask_user_waiters()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(request_id.clone(), tx);

    let _ = window.emit(
        "ask_user_request",
        serde_json::json!({
            "request_id": request_id,
            "conversation_id": conv_id,
            "question": question,
            "options": options,
        }),
    );
    println!(
        "[ASK_USER] conv {} waiting for answer ({})",
        conv_id, request_id
    );

    // Poll the cancellation flag every 2s so Stop still works while waiting;
    // the overall timeout is generous because the user may be away.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3600);
    let answer = loop {
        match tokio::time::timeout(std::time::Duration::from_secs(2), &mut rx).await {
            Ok(Ok(a)) => break a,
            Ok(Err(_)) => break String::new(),
            Err(_) => {
                if *cancelled.lock().await || std::time::Instant::now() >= deadline {
                    break String::new();
                }
            }
        }
    };
    // On timeout/cancel the waiter may still be registered: drop it.
    ask_user_waiters()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&request_id);

    let answered = !answer.trim().is_empty();
    let _ = window.emit(
        "ask_user_resolved",
        serde_json::json!({
            "request_id": request_id,
            "conversation_id": conv_id,
            "answered": answered,
        }),
    );

    if answered {
        // Include the question in the result: terse answers like "3d" are
        // ambiguous when several ask_user exchanges happened in a row.
        format!("User answer to \"{}\": {}", question, answer.trim())
    } else {
        format!("The user did not answer the question \"{}\" (cancelled, skipped or timed out). \
         Proceed with your best reasonable assumption, state it explicitly in your reply, \
         and continue the task. Do not call ask_user again for the same question.", question)
    }
}

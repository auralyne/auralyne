use super::*;

/// A question the AI asked the user via the `ask_user` tool. Stored until the
/// user answers (UI pending) — the tool result meanwhile tells the model to
/// proceed with a stated assumption so generation never deadlocks.
#[derive(Clone, Debug, serde::Serialize)]
pub struct PendingQuestion {
    pub conv_id: i64,
    pub question: String,
    pub options: Vec<String>,
    pub asked_at: String,
}

pub(crate) static PENDING_QUESTIONS: std::sync::OnceLock<Mutex<HashMap<i64, PendingQuestion>>> =
    std::sync::OnceLock::new();

pub(crate) fn pending_questions() -> &'static Mutex<HashMap<i64, PendingQuestion>> {
    PENDING_QUESTIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn set_pending_question(conv_id: i64, question: &str, options: Vec<String>) {
    let entry = PendingQuestion {
        conv_id,
        question: question.to_string(),
        options,
        asked_at: chrono::Utc::now().to_rfc3339(),
    };
    pending_questions()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(conv_id, entry);
}

pub fn pending_question(conv_id: i64) -> Option<PendingQuestion> {
    pending_questions()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&conv_id)
        .cloned()
}

pub fn answer_pending_question(conv_id: i64, answer: &str) -> Option<PendingQuestion> {
    pending_questions()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&conv_id)
        .map(|mut q| {
            q.question = format!("{}\n\nUser answer: {}", q.question, answer);
            q
        })
}

/// Tauri command: return the question the AI is waiting on for a
/// conversation, if any. Frontend polls this to render the ask_user UI.
#[tauri::command]
pub fn get_pending_question(conv_id: i64) -> Option<PendingQuestion> {
    pending_question(conv_id)
}

/// Tauri command: submit the user's answer to a pending ask_user question.
/// Returns the resolved question (with the answer appended) so the caller
/// can confirm what was recorded.
#[tauri::command]
pub fn answer_ask_user_question(conv_id: i64, answer: String) -> Option<PendingQuestion> {
    answer_pending_question(conv_id, &answer)
}

/// Glob matcher supporting `*`, `?` (single segment) and `**` (any depth).
/// Comparison is case-insensitive (Windows paths).
pub(crate) fn glob_match(pattern: &str, text: &str) -> bool {
    let pat = pattern.replace('\\', "/").to_lowercase();
    let txt = text.replace('\\', "/").to_lowercase();
    let pat_segs: Vec<&str> = pat.split('/').collect();
    let txt_segs: Vec<&str> = txt.split('/').collect();
    glob_match_segments(&pat_segs, &txt_segs)
}

pub(crate) fn glob_match_segments(pat: &[&str], txt: &[&str]) -> bool {
    if pat.is_empty() {
        return txt.is_empty();
    }
    if pat[0] == "**" {
        // `**` matches zero or more whole segments.
        for skip in 0..=txt.len() {
            if glob_match_segments(&pat[1..], &txt[skip..]) {
                return true;
            }
        }
        return false;
    }
    if txt.is_empty() {
        return false;
    }
    glob_segment_match(pat[0], txt[0]) && glob_match_segments(&pat[1..], &txt[1..])
}

pub(crate) fn glob_segment_match(pat: &str, text: &str) -> bool {
    // Classic single-segment wildcard match for `*` and `?`.
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut i, mut j) = (0usize, 0usize);
    let (mut star, mut star_mark) = (usize::MAX, 0usize);
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || p[i] == t[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = i;
            star_mark = j;
            i += 1;
        } else if star != usize::MAX {
            i = star + 1;
            star_mark += 1;
            j = star_mark;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

/// Extract top-level symbols (functions, classes, ...) from source code.
/// Returns (1-based line number, kind, name) triples.
pub(crate) fn extract_symbols(content: &str, extension: &str) -> Vec<(usize, String, String)> {
    let pattern = match extension.to_lowercase().as_str() {
        "rs" => {
            r"(?m)^\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:async\s+)?(fn|struct|enum|trait|impl|mod|type|const|static)\s+([A-Za-z_]\w*)"
        }
        "py" | "pyi" => r"(?m)^\s*(?:async\s+)?(def|class)\s+([A-Za-z_]\w*)",
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => {
            r"(?m)^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?(function\*?|class|interface|type|enum|const|let)\s+([A-Za-z_$][\w$]*)"
        }
        "go" => r"(?m)^\s*(func(?:\s*\([^)]*\))?|type|var|const)\s+([A-Za-z_]\w*)",
        "java" | "kt" | "kts" | "scala" => {
            r"(?m)^\s*(?:(?:public|private|protected|static|final|abstract|suspend|override|inner|data|sealed|open|inline|value|annotation|extern|friend)\s+)*(class|interface|enum|object|fun|def|type|record|trait)\s+([A-Za-z_]\w*)"
        }
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" => {
            r"(?m)^\s*(?:template\s*<[^>\n]*>\s*)?(class|struct|enum(?:\s+class)?|union|typedef|#define)\s+([A-Za-z_]\w*)"
        }
        "php" => {
            r"(?m)^\s*(?:abstract\s+|final\s+)?(class|interface|trait|function|enum)\s+([A-Za-z_]\w*)"
        }
        "rb" => r"(?m)^\s*(def|class|module)\s+([A-Za-z_:][\w:!?=]*)",
        _ => {
            r"(?m)^\s*(fn|func|def|function|class|struct|interface|enum|trait|impl|mod|type|const|let|var|sub|package)\s+([A-Za-z_][\w]*)"
        }
    };
    let re = match regex::Regex::new(pattern) {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        if let Some(caps) = re.captures(line) {
            let kind = caps.get(1).map(|m| m.as_str()).unwrap_or("sym").to_string();
            let name = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            if !name.is_empty() {
                out.push((idx + 1, kind, name));
            }
        }
        if out.len() >= 400 {
            break;
        }
    }
    out
}

/// Live session state shared with tools so `about_auralyne` can report the
/// current mode/model/thinking without bloating the system prompt.
#[derive(Debug, Clone)]
pub struct SessionContext {
    pub operation_mode: OperationMode,
    pub model_name: String,
    pub thinking_enabled: bool,
    /// Image paths attached to the CURRENT user turn. The media tools
    /// fall back to these when the model forgets to pass
    /// `reference_images` (the paths are also listed in SESSION CONTEXT,
    /// but small models regularly drop them).
    pub turn_image_paths: Vec<String>,
}

impl Default for SessionContext {
    fn default() -> Self {
        Self {
            operation_mode: OperationMode::Ask,
            model_name: String::new(),
            thinking_enabled: false,
            turn_image_paths: Vec::new(),
        }
    }
}

/// Full knowledge base about Auralyne served by the `about_auralyne` tool.
pub(crate) const AURALYNE_KNOWLEDGE: &str = include_str!("../knowledge/auralyne.md");

/// Return only the knowledge-base sections whose heading matches `topic`
/// (case-insensitive substring). The preamble is always kept.
pub(crate) fn knowledge_sections_for_topic(md: &str, topic: &str) -> String {
    let mut parts = md.split("\n## ");
    let mut out = parts.next().unwrap_or("").to_string();
    for section in parts {
        let heading = section.lines().next().unwrap_or("").to_lowercase();
        if heading.contains(topic) {
            out.push_str("\n## ");
            out.push_str(section);
        }
    }
    out
}

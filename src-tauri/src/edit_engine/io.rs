use super::*;
use std::path::Path;

pub fn numbered_view(
    content: &str,
    path: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> Result<String, String> {
    let total = line_count(content);
    let hash = content_hash(content);

    if total == 0 {
        if start_line.is_some() || end_line.is_some() {
            return Err("File is empty (0 lines); no line range can be returned.".to_string());
        }
        return Ok(format!(
            "File: {}\nTotal lines: 0\nHash: {}\n\n(empty file)",
            path, hash
        ));
    }

    let s = start_line.unwrap_or(1);
    let e = end_line.unwrap_or(total);
    if s < 1 || e < s {
        return Err(format!(
            "Invalid line range {}-{}: file has {} line(s). Line numbers are 1-based and inclusive.",
            s, e, total
        ));
    }
    if s > total {
        return Err(format!(
            "Invalid line range {}-{}: file has only {} line(s). line_start must be <= {}.",
            s, e, total, total
        ));
    }
    let clamped = e > total;
    let e = e.min(total);

    let starts = line_starts(content);
    let width = total.to_string().len();
    let mut out = String::new();
    out.push_str(&format!("File: {}\n", path));
    out.push_str(&format!("Total lines: {}\n", total));
    out.push_str(&format!("Hash: {}\n", hash));
    out.push_str(&format!("Returned lines: {}-{} of {}\n", s, e, total));
    if clamped {
        out.push_str(&format!(
            "Note: requested line_end exceeded the file length and was clamped to {}.\n",
            total
        ));
    }
    out.push('\n');

    for n in s..=e {
        let line_start = starts[n - 1];
        let line_end = if n < total { starts[n] } else { content.len() };
        let text = strip_terminator(&content[line_start..line_end]);
        out.push_str(&format!("{:>width$} | {}\n", n, text, width = width));
    }
    Ok(out)
}

/// Reject paths that could escape the project root.
pub fn validate_relative_path(relative_path: &str) -> Result<(), String> {
    if relative_path.trim().is_empty() {
        return Err("Empty file path".to_string());
    }
    // Reject drive-letter/UNC paths on every OS: `C:\x` or `\\srv\x`
    // is only "absolute" on Windows, but must never be treated as
    // relative elsewhere either.
    let b = relative_path.as_bytes();
    if relative_path.starts_with('\\')
        || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
    {
        return Err(format!("Absolute paths are not allowed: {}", relative_path));
    }
    let path = Path::new(relative_path);
    if path.is_absolute() {
        return Err(format!("Absolute paths are not allowed: {}", relative_path));
    }
    for comp in path.components() {
        match comp {
            Component::ParentDir => {
                return Err(format!("Path escapes the project root: {}", relative_path))
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Absolute paths are not allowed: {}", relative_path))
            }
            _ => {}
        }
    }
    Ok(())
}


/// Resolve which project a tool call targets.
///
/// Candidate folders, in priority order:
/// 1. Projects explicitly attached to this conversation (conversation_projects).
/// 2. Projects shared by the conversation's workspace (workspace_projects),
///    deduplicated against the attached ones.
///
/// `project_arg` may be:
/// - `None`/empty: the single candidate. With several candidates an error
///   listing them is returned — never an arbitrary pick.
/// - A 1-based index ("1", "2", ...), a project id, or a project name
///   (case-insensitive exact match, then unique substring match).
pub fn resolve_project(
    db: &crate::core::Database,
    conv_id: i64,
    project_arg: Option<&str>,
) -> Result<crate::core::Project, String> {
    let mut projects = db
        .get_conversation_projects(conv_id)
        .map_err(|e| format!("Failed to get projects: {}", e))?;
    let mut is_workspace_shared = vec![false; projects.len()];

    // Workspace-shared folders are secondary candidates: they resolve the
    // project only when nothing attached matches, and they are deduplicated
    // against the conversation's own attachments.
    if let Ok(Some(ws)) = db.get_workspace_for_conversation(conv_id) {
        if let Ok(ws_projects) = db.get_workspace_projects(ws.id) {
            for p in ws_projects {
                if !projects.iter().any(|x| x.id == p.id) {
                    projects.push(p);
                    is_workspace_shared.push(true);
                }
            }
        }
    }

    if projects.is_empty() {
        // Wording matters: weak models read "conversation" here as
        // "no chat context" and hallucinate that they lost the thread.
        // Make explicit that only project files are missing.
        return Err(
            "No project is attached to this chat, so file tools have nothing to work on. \
             The conversation history is intact — you can still chat, answer questions \
             and use non-file tools. To use file tools, attach a project first."
                .to_string(),
        );
    }

    let describe = |list: &[crate::core::Project], shared: &[bool]| -> String {
        list.iter()
            .enumerate()
            .map(|(i, p)| {
                if shared.get(i).copied().unwrap_or(false) {
                    format!("{}. {} (workspace)", i + 1, p.name)
                } else {
                    format!("{}. {}", i + 1, p.name)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };

    let arg = project_arg.map(str::trim).filter(|s| !s.is_empty());
    let Some(arg) = arg else {
        if projects.len() == 1 {
            return Ok(projects.into_iter().next().unwrap());
        }
        return Err(format!(
            "Multiple projects are available: {}. Specify the 'project' parameter (project name or number) in your tool call.",
            describe(&projects, &is_workspace_shared)
        ));
    };

    if let Ok(idx) = arg.parse::<usize>() {
        if (1..=projects.len()).contains(&idx) {
            return Ok(projects[idx - 1].clone());
        }
    }
    if let Ok(id) = arg.parse::<i64>() {
        if let Some(p) = projects.iter().find(|p| p.id == id) {
            return Ok(p.clone());
        }
    }

    let lower = arg.to_lowercase();
    let exact: Vec<_> = projects
        .iter()
        .filter(|p| p.name.to_lowercase() == lower)
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0].clone());
    }
    let partial: Vec<_> = projects
        .iter()
        .filter(|p| p.name.to_lowercase().contains(&lower))
        .collect();
    if partial.len() == 1 {
        return Ok(partial[0].clone());
    }

    Err(format!(
        "No project matches '{}'. Available projects: {}",
        arg,
        describe(&projects, &is_workspace_shared)
    ))
}

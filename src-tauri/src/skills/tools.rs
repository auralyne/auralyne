//! Model-facing skill tools. The model only ever sees logical skill ids —
//! never filesystem paths.

use super::*;

/// Max skills returned by list_skills / search_skills in one call.
const MAX_LIST_RESULTS: usize = 60;

impl SkillManager {
    /// `list_skills` — compact catalog of enabled skills.
    pub fn tool_list(&self, db: &Database, query: Option<&str>) -> Result<String, String> {
        let mut skills = self.list_enabled(db).map_err(|e| e.to_string())?;
        if let Some(q) = query.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
            skills.retain(|s| skill_matches(s, &q));
        }
        if skills.is_empty() {
            return Ok("No skills found. Use the Skills page in Auralyne to import or create skills.".to_string());
        }
        let mut out = String::from("[Skills] Available skills (use read_skill to load instructions):\n");
        for s in skills.iter().take(MAX_LIST_RESULTS) {
            out.push_str(&format!(
                "- {} [{}] — {}\n",
                s.id,
                s.kind.as_str(),
                one_line(&s.description, 140)
            ));
        }
        if skills.len() > MAX_LIST_RESULTS {
            out.push_str(&format!("\n... {} more (refine with 'query').\n", skills.len() - MAX_LIST_RESULTS));
        }
        Ok(out)
    }

    /// `search_skills` — ranked search over id/name/description/tags.
    pub fn tool_search(&self, db: &Database, query: &str) -> Result<String, String> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Err("search_skills requires a non-empty query".to_string());
        }
        let skills = self.list_enabled(db).map_err(|e| e.to_string())?;
        let mut scored: Vec<(usize, &SkillSummary)> = skills
            .iter()
            .filter_map(|s| score_skill(s, &q).map(|sc| (sc, s)))
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        if scored.is_empty() {
            return Ok(format!("[Skills] No skill matches {:?}. Try list_skills to see everything.", query));
        }
        let mut out = format!("[Skills] {} match(es) for {:?}:\n", scored.len(), query);
        for (_, s) in scored.iter().take(MAX_LIST_RESULTS) {
            out.push_str(&format!(
                "- {} [{}] — {}\n",
                s.id,
                s.kind.as_str(),
                one_line(&s.description, 140)
            ));
        }
        out.push_str("\nUse get_skill_info for details, read_skill to load instructions, list_subskills to explore specializations.");
        Ok(out)
    }

    /// `get_skill_info` — metadata + file tree + subskills.
    pub fn tool_info(&self, db: &Database, skill_id: &str) -> Result<String, String> {
        let detail = self.get_detail(db, skill_id).map_err(|e| e.to_string())?;
        let s = &detail.summary;
        let mut out = format!(
            "[Skill: {}]\nname: {}\ndescription: {}\nversion: {}\nauthor: {}\ntags: {}\nkind: {}\n",
            s.id,
            s.name,
            s.description,
            if s.version.is_empty() { "-" } else { &s.version },
            if s.author.is_empty() { "-" } else { &s.author },
            if s.tags.is_empty() { "-".to_string() } else { s.tags.join(", ") },
            s.kind.as_str(),
        );
        if let Some(p) = &s.parent_id {
            out.push_str(&format!("parent: {}\n", p));
        }
        if !s.subskills.is_empty() {
            out.push_str(&format!("subskills: {}\n", s.subskills.join(", ")));
        }
        out.push_str(&format!(
            "files: {} ({} bytes)\n",
            s.file_count, s.size_bytes
        ));
        // Resource files (SKILL.md excluded, capped list).
        let resources: Vec<&String> = detail.files.iter().filter(|f| !f.eq_ignore_ascii_case("skill.md")).collect();
        if !resources.is_empty() {
            out.push_str("resources:\n");
            for f in resources.iter().take(30) {
                out.push_str(&format!("  - {}\n", f));
            }
            if resources.len() > 30 {
                out.push_str(&format!("  ... {} more\n", resources.len() - 30));
            }
        }
        out.push_str("\nRead the instructions with read_skill (optionally pass 'file' for a resource). Skills provide guidance only — they never grant tool permissions.");
        Ok(out)
    }

    /// `read_skill` — SKILL.md body, or a resource file when `file` is set.
    pub fn tool_read(&self, skill_id: &str, file: Option<&str>) -> Result<String, String> {
        match file {
            Some(f) if !f.trim().is_empty() => {
                let resolved = self.resolve_skill_id(skill_id).map_err(|e| e.to_string())?;
                let content = self.read_skill_file(&resolved, f).map_err(|e| e.to_string())?;
                Ok(format!(
                    "[Skill: {} — file: {}]\n{}",
                    resolved, f, content
                ))
            }
            _ => {
                let (resolved, body) = self.read_skill_body(skill_id).map_err(|e| e.to_string())?;
                let mut out = format!("[Skill: {} — instructions]\n{}", resolved, body);
                if body.contains("[... truncated") {
                    out.push_str("\n\n(If you need a resource file, call read_skill with 'file' set.)");
                }
                Ok(out)
            }
        }
    }

    /// `list_subskills` — direct children of a skill.
    pub fn tool_list_subskills(&self, skill_id: &str) -> Result<String, String> {
        let resolved = self.resolve_skill_id(skill_id).map_err(|e| e.to_string())?;
        let entries = self.catalog().map_err(|e| e.to_string())?;
        let children: Vec<&SkillEntry> = entries
            .iter()
            .filter(|e| {
                e.parent_id
                    .as_ref()
                    .map(|p| p == &resolved)
                    .unwrap_or(false)
            })
            .collect();
        if children.is_empty() {
            return Ok(format!("[Skills] '{}' has no sub-skills.", resolved));
        }
        let mut out = format!("[Skills] Sub-skills of '{}':\n", resolved);
        for c in children {
            out.push_str(&format!(
                "- {} — {}\n",
                c.id,
                one_line(&c.meta.description, 140)
            ));
        }
        out.push_str("Use read_subskill (or read_skill) to load a specialization.");
        Ok(out)
    }

    /// `read_subskill` — alias of read_skill for sub-skill ids.
    pub fn tool_read_subskill(&self, skill_id: &str) -> Result<String, String> {
        let (resolved, body) = self.read_skill_body(skill_id).map_err(|e| e.to_string())?;
        Ok(format!("[Sub-skill: {} — instructions]\n{}", resolved, body))
    }

    /// Installed, enabled skills relevant to an MCP connector id.
    /// Matching: exact tag == connector id, skill-id prefix
    /// (`docs-guidelines` ~ `docs`), or a >=4-char shared token
    /// (`creative-blender` ~ tag `blender`, `notion` ~ tag `notes`).
    /// Used to hint the model toward connector playbooks.
    pub fn skills_for_connector(
        &self,
        db: &Database,
        connector_id: &str,
    ) -> Vec<SkillSummary> {
        let cid = connector_id.trim().to_lowercase();
        if cid.is_empty() {
            return Vec::new();
        }
        self.list_enabled(db)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| connector_skill_match(&s.id, &s.tags, &cid))
            .collect()
    }
}

/// Shared matcher for SkillSummary and catalog entries (both expose
/// `id` + `tags`).
pub(crate) fn connector_skill_match(id: &str, tags: &[String], cid: &str) -> bool {
    let sid = id.to_lowercase();
    if sid == cid
        || sid.starts_with(&format!("{}-", cid))
        || sid.starts_with(&format!("{}/", cid))
    {
        return true;
    }
    tags.iter().any(|t| t.trim().eq_ignore_ascii_case(cid))
        || tags.iter().any(|t| {
            let t = t.trim().to_lowercase();
            t.len() >= 4 && cid.len() >= 4 && (cid.contains(&t) || t.contains(&cid))
        })
}

fn skill_matches(s: &SkillSummary, q: &str) -> bool {
    s.id.to_lowercase().contains(q)
        || s.name.to_lowercase().contains(q)
        || s.description.to_lowercase().contains(q)
        || s.tags.iter().any(|t| t.to_lowercase().contains(q))
}

fn score_skill(s: &SkillSummary, q: &str) -> Option<usize> {
    let id = s.id.to_lowercase();
    let name = s.name.to_lowercase();
    let desc = s.description.to_lowercase();
    let mut score = 0usize;
    if id == q {
        score += 100;
    } else if id.contains(q) {
        score += 50;
    }
    if name == q {
        score += 40;
    } else if name.contains(q) {
        score += 30;
    }
    if desc.contains(q) {
        score += 20;
    }
    if s.tags.iter().any(|t| t.to_lowercase().contains(q)) {
        score += 10;
    }
    if q.split_whitespace().all(|w| {
        id.contains(w) || name.contains(w) || desc.contains(w)
            || s.tags.iter().any(|t| t.to_lowercase().contains(w))
    }) && !q.is_empty()
    {
        score += 5;
    }
    if score > 0 {
        Some(score)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::connector_skill_match;

    fn tags(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn connector_match_cases() {
        // Exact tag == connector id (bundled blender-mcp skill).
        assert!(connector_skill_match("blender-mcp", &tags(&["blender", "creative-blender"]), "creative-blender"));
        // Token overlap: connector 'creative-blender' ~ tag 'blender'.
        assert!(connector_skill_match("other", &tags(&["blender"]), "creative-blender"));
        // Skill-id prefix: 'notion-guides' ~ connector 'notion'.
        assert!(connector_skill_match("notion-guides", &[], "notion"));
        assert!(connector_skill_match("notion/sub", &[], "notion"));
        // No match: unrelated.
        assert!(!connector_skill_match("sqlite-expert", &tags(&["sql", "db"]), "notion"));
        // Short tokens (<4) must not substring-match.
        assert!(!connector_skill_match("x", &tags(&["git"]), "digitalocean"));
    }
}

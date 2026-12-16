use super::*;
use crate::core::Database;

fn temp_manager() -> SkillManager {
    let dir = std::env::temp_dir().join(format!("sk_mgr_{}", uuid::Uuid::new_v4()));
    SkillManager::new(dir.join("skills")).unwrap()
}

fn test_db() -> Database {
    let path = std::env::temp_dir().join(format!("sk_db_{}.db", uuid::Uuid::new_v4()));
    Database::new(path).unwrap()
}

fn write_skill(root: &Path, id: &str, name: &str, desc: &str, body: &str) {
    let dir = root.join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!(
            "---\nname: {}\ndescription: {}\nversion: 1.0.0\nauthor: Test\ntags: [a, b]\n---\n\n{}\n",
            name, desc, body
        ),
    )
    .unwrap();
}

#[test]
fn builtin_core_materialized() {
    let mgr = temp_manager();
    let db = test_db();
    let skills = mgr.list_summaries(&db).unwrap();
    let core: Vec<_> = skills.iter().filter(|s| s.kind == SkillKind::Core).collect();
    assert_eq!(core.len(), 5);
    assert!(core.iter().any(|s| s.id == "core/general"));
    assert!(core.iter().any(|s| s.id == "core/coding"));
}

#[test]
fn scan_finds_main_and_subskills() {
    let mgr = temp_manager();
    let root = mgr.root().to_path_buf();
    write_skill(&root, "portfolio", "Portfolio", "Build portfolios", "# Portfolio\nDo things.");
    write_skill(&root, "portfolio/3d", "3D", "Three.js", "# 3D\nUse three.js.");
    write_skill(&root, "portfolio/minimalism", "Minimal", "Clean design", "# Minimal\nLess is more.");
    mgr.invalidate();

    let db = test_db();
    let skills = mgr.list_summaries(&db).unwrap();
    let main = skills.iter().find(|s| s.id == "portfolio").unwrap();
    assert_eq!(main.kind, SkillKind::Main);
    assert_eq!(main.subskills.len(), 2);
    let sub = skills.iter().find(|s| s.id == "portfolio/3d").unwrap();
    assert_eq!(sub.kind, SkillKind::Sub);
    assert_eq!(sub.parent_id.as_deref(), Some("portfolio"));
}

#[test]
fn resolve_skill_id_variants() {
    let mgr = temp_manager();
    let root = mgr.root().to_path_buf();
    write_skill(&root, "web-development", "Web Dev", "Web", "body");
    write_skill(&root, "game-development", "Game Dev", "Games", "body");
    mgr.invalidate();

    assert_eq!(mgr.resolve_skill_id("web-development").unwrap(), "web-development");
    assert_eq!(mgr.resolve_skill_id("WEB-DEVELOPMENT").unwrap(), "web-development");
    assert_eq!(mgr.resolve_skill_id("/web-development/").unwrap(), "web-development");
    assert!(mgr.resolve_skill_id("nonexistent").is_err());
}

#[test]
fn read_skill_body_strips_frontmatter() {
    let mgr = temp_manager();
    let root = mgr.root().to_path_buf();
    write_skill(&root, "demo", "Demo", "A demo", "# Demo Skill\n\nDo the demo thing.");
    mgr.invalidate();

    let (id, body) = mgr.read_skill_body("demo").unwrap();
    assert_eq!(id, "demo");
    assert!(body.contains("Do the demo thing."));
    assert!(!body.contains("name:"));
}

#[test]
fn resource_file_read_and_traversal_blocked() {
    let mgr = temp_manager();
    let root = mgr.root().to_path_buf();
    write_skill(&root, "demo", "Demo", "A demo", "body");
    let ref_dir = root.join("demo").join("references");
    fs::create_dir_all(&ref_dir).unwrap();
    fs::write(ref_dir.join("checklist.md"), "# Checklist\n- step 1").unwrap();
    mgr.invalidate();

    let content = mgr.read_skill_file("demo", "references/checklist.md").unwrap();
    assert!(content.contains("step 1"));
    assert!(mgr.read_skill_file("demo", "../other/SKILL.md").is_err());
    assert!(mgr.read_skill_file("demo", "references/../../escape.md").is_err());
}

#[test]
fn activate_deactivate_persists() {
    let mgr = temp_manager();
    let root = mgr.root().to_path_buf();
    write_skill(&root, "demo", "Demo", "A demo", "body");
    mgr.invalidate();
    let db = test_db();

    mgr.activate(&db, 42, "demo").unwrap();
    let active = mgr.active_ids(&db, 42).unwrap();
    assert_eq!(active, vec!["demo".to_string()]);

    // Context block contains the active skill body.
    let block = mgr.context_block(&db, 42);
    assert!(block.contains("Active skill"));
    assert!(block.contains("demo"));

    mgr.deactivate(&db, 42, "demo").unwrap();
    assert!(mgr.active_ids(&db, 42).unwrap().is_empty());
}

#[test]
fn disabled_skill_hidden_from_model() {
    let mgr = temp_manager();
    let root = mgr.root().to_path_buf();
    write_skill(&root, "secret-skill", "Secret", "Hidden", "body");
    mgr.invalidate();
    let db = test_db();

    mgr.set_enabled(&db, "secret-skill", false).unwrap();
    let enabled = mgr.list_enabled(&db).unwrap();
    assert!(!enabled.iter().any(|s| s.id == "secret-skill"));
    // But still listed for the UI.
    let all = mgr.list_summaries(&db).unwrap();
    let s = all.iter().find(|s| s.id == "secret-skill").unwrap();
    assert!(!s.enabled);
    // Cannot activate a disabled skill.
    assert!(mgr.activate(&db, 1, "secret-skill").is_err());
}

#[test]
fn create_update_delete_skill() {
    let mgr = temp_manager();
    let db = test_db();
    let content = "---\nname: Mine\ndescription: Custom\n---\n\n# Mine\n\nCustom instructions.";
    let id = mgr.create_skill(&db, "my-skill", content).unwrap();
    assert_eq!(id, "my-skill");
    assert!(mgr.root().join("my-skill/SKILL.md").exists());

    // Duplicate create fails.
    assert!(mgr.create_skill(&db, "my-skill", content).is_err());

    // Update works.
    mgr.update_skill("my-skill", &content.replace("Custom instructions", "Updated instructions")).unwrap();
    let (_, body) = mgr.read_skill_body("my-skill").unwrap();
    assert!(body.contains("Updated instructions"));

    // Delete moves to trash.
    mgr.delete_skill("my-skill").unwrap();
    assert!(!mgr.root().join("my-skill/SKILL.md").exists());
    assert!(mgr.resolve_skill_id("my-skill").is_err());
}

#[test]
fn subskill_creation() {
    let mgr = temp_manager();
    let db = test_db();
    let parent = "---\nname: Parent\ndescription: P\n---\n\n# Parent\n\nBody.";
    mgr.create_skill(&db, "parent", parent).unwrap();
    let sub = "---\nname: Sub\ndescription: S\n---\n\n# Sub\n\nSub body.";
    let id = mgr.create_skill(&db, "parent/sub", sub).unwrap();
    assert_eq!(id, "parent/sub");
    assert_eq!(mgr.resolve_skill_id("sub").unwrap(), "parent/sub");
}

#[test]
fn zip_import_roundtrip() {
    let mgr = temp_manager();
    let db = test_db();

    // Build a zip in memory: portfolio/SKILL.md + portfolio/3d/SKILL.md.
    let cursor = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(cursor);
    let opts = zip::write::SimpleFileOptions::default();
    use std::io::Write;
    zip.start_file("portfolio/SKILL.md", opts).unwrap();
    zip.write_all(b"---\nname: portfolio\ndescription: Portfolios\n---\n\n# Portfolio\n\nBuild it.").unwrap();
    zip.start_file("portfolio/3d/SKILL.md", opts).unwrap();
    zip.write_all(b"---\nname: 3d\ndescription: Three.js\n---\n\n# 3D\n\nUse three.js.").unwrap();
    zip.start_file("portfolio/3d/references/setup.md", opts).unwrap();
    zip.write_all(b"# Setup\n- install three").unwrap();
    // Traversal attempt must be skipped.
    zip.start_file("../evil.txt", opts).unwrap();
    zip.write_all(b"evil").unwrap();
    let bytes = zip.finish().unwrap().into_inner();

    let zip_path = std::env::temp_dir().join(format!("skill_test_{}.zip", uuid::Uuid::new_v4()));
    fs::write(&zip_path, &bytes).unwrap();

    let preview = mgr.preview_zip(zip_path.to_str().unwrap()).unwrap();
    assert_eq!(preview.candidates.len(), 1);
    let cand = &preview.candidates[0];
    assert_eq!(cand.id, "portfolio");
    assert_eq!(cand.subskills, vec!["3d".to_string()]);
    assert!(cand.files.iter().any(|f| f == "3d/SKILL.md"));
    assert!(cand.errors.is_empty());

    let installed = mgr.install_staged(&db, &preview.token, false).unwrap();
    assert_eq!(installed, vec!["portfolio".to_string()]);

    // Both skills now exist.
    let skills = mgr.list_summaries(&db).unwrap();
    assert!(skills.iter().any(|s| s.id == "portfolio"));
    assert!(skills.iter().any(|s| s.id == "portfolio/3d"));
    let (_, body) = mgr.read_skill_body("portfolio/3d").unwrap();
    assert!(body.contains("three.js"));

    let _ = fs::remove_file(&zip_path);
}

#[test]
fn frontmatter_parsing() {
    let meta = parse_frontmatter("name: test\ndescription: desc\ntags:\n  - a\n  - b\nunknown: x\n");
    assert_eq!(meta.name, "test");
    assert_eq!(meta.tags, vec!["a".to_string(), "b".to_string()]);

    let meta2 = parse_frontmatter("tags: [x, y]\nname: n");
    assert_eq!(meta2.tags, vec!["x".to_string(), "y".to_string()]);

    let raw = "---\nname: s\n---\n\nBody here.\n";
    let (fm, b) = split_frontmatter(raw);
    assert!(fm.is_some());
    assert!(b.contains("Body here."));

    let (fm2, _) = split_frontmatter("no frontmatter\n---\nnot fm");
    assert!(fm2.is_none());
}

#[test]
fn context_block_contains_core_and_catalog() {
    let mgr = temp_manager();
    let root = mgr.root().to_path_buf();
    write_skill(&root, "demo", "Demo", "A demo skill", "body");
    mgr.invalidate();
    let db = test_db();
    let block = mgr.context_block(&db, 1);
    assert!(block.contains("## Skills"));
    assert!(block.contains("core/general"));
    assert!(block.contains("Available skills"));
    assert!(block.contains("- demo"));
}

#[test]
fn builtin_main_skill_materialized_with_subskills() {
    let mgr = temp_manager();
    let db = test_db();
    let skills = mgr.list_summaries(&db).unwrap();
    let main = skills.iter().find(|s| s.id == "blender-mcp").expect("bundled blender-mcp missing");
    assert_eq!(main.kind, SkillKind::Main);
    assert_eq!(main.subskills.len(), 4);
    for sub in ["blender-mcp/modeling", "blender-mcp/scene-verify", "blender-mcp/materials-render", "blender-mcp/generation"] {
        let s = skills.iter().find(|s| s.id == sub).unwrap_or_else(|| panic!("missing {}", sub));
        assert_eq!(s.kind, SkillKind::Sub);
        assert_eq!(s.parent_id.as_deref(), Some("blender-mcp"));
    }
    // Connector matching: 'creative-blender' must resolve to the skill.
    let hits = mgr.skills_for_connector(&db, "creative-blender");
    assert!(hits.iter().any(|s| s.id == "blender-mcp"));
}

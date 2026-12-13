use super::*;
use crate::core::Database;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_vault() -> (PasteVault, PathBuf) {
        let dir = std::env::temp_dir().join(format!("pv_test_{}", uuid::Uuid::new_v4()));
        let vault = PasteVault::new(dir.clone()).unwrap();
        (vault, dir)
    }

    fn test_db() -> Database {
        let path = std::env::temp_dir().join(format!("pv_db_{}.db", uuid::Uuid::new_v4()));
        Database::new(path).unwrap()
    }

    #[test]
    fn save_and_get_roundtrip() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        let doc = vault.save(&db, Some(1), "hello\nworld\n").unwrap();
        assert_eq!(doc.status, "available");
        assert_eq!(doc.line_count, 2);
        assert_eq!(doc.character_count, 12);
        assert!(doc.pending);
        let fetched = vault.get(&db, &doc.id).unwrap().unwrap();
        assert_eq!(fetched.filename, doc.filename);
    }

    #[test]
    fn line_count_semantics() {
        assert_eq!(count_lines(""), 0);
        assert_eq!(count_lines("a"), 1);
        assert_eq!(count_lines("a\n"), 1);
        assert_eq!(count_lines("a\n\n"), 2);
        assert_eq!(count_lines("a\nb"), 2);
        assert_eq!(count_lines("a\nb\n"), 2);
    }

    #[test]
    fn attach_transitions_and_coverage() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        let doc = vault.save(&db, None, "l1\nl2\nl3\nl4\n").unwrap();
        let attached = vault.attach_to_message(&db, &doc.id, 7).unwrap();
        assert_eq!(attached.status, "unread");

        // Partial read.
        let out = vault.tool_read(&db, &doc.id, 7, Some(1), Some(2)).unwrap();
        assert!(out.contains("lines 1-2 of 4") || out.contains("1-2"));
        let (covered, total) = vault.coverage(&db, &doc.id, 7);
        assert_eq!((covered, total), (2, 4));
        let d = vault.get(&db, &doc.id).unwrap().unwrap();
        assert_eq!(d.status, "partially_read");

        // Overlapping read extends coverage.
        vault.tool_read(&db, &doc.id, 7, Some(2), Some(4)).unwrap();
        let (covered, _) = vault.coverage(&db, &doc.id, 7);
        assert_eq!(covered, 4);
        let d = vault.get(&db, &doc.id).unwrap().unwrap();
        assert_eq!(d.status, "fully_read");
        assert!(vault.is_fully_covered(&db, &doc.id, 7));
    }

    #[test]
    fn cross_conversation_access_denied() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        let doc = vault.save(&db, None, "secret\n").unwrap();
        vault.attach_to_message(&db, &doc.id, 1).unwrap();
        // Conversation 2 has no ref → tool read must fail.
        assert!(vault.tool_read(&db, &doc.id, 2, None, None).is_err());
        assert!(vault.tool_info(&db, &doc.id, 2).is_err());
        assert!(vault.tool_search(&db, &doc.id, 2, "secret", None).is_err());
        // Conversation 1 works.
        assert!(vault.tool_read(&db, &doc.id, 1, None, None).is_ok());
    }

    #[test]
    fn unknown_and_trashed_ids_fail() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        assert!(vault.get_accessible(&db, "nope", Some(1)).is_err());
        let doc = vault.save(&db, None, "x\n").unwrap();
        vault.attach_to_message(&db, &doc.id, 1).unwrap();
        vault.delete(&db, &doc.id, Some(1)).unwrap();
        let d = vault.get(&db, &doc.id).unwrap().unwrap();
        assert_eq!(d.status, "trashed");
        assert!(vault.tool_read(&db, &doc.id, 1, None, None).is_err());
    }

    #[test]
    fn corrupt_file_detected() {
        let (vault, dir) = temp_vault();
        let db = test_db();
        let doc = vault.save(&db, None, "original\n").unwrap();
        vault.attach_to_message(&db, &doc.id, 1).unwrap();
        // Corrupt the file on disk.
        let abs = dir.join(&doc.storage_path);
        fs::write(&abs, "tampered\n").unwrap();
        assert!(vault.tool_read(&db, &doc.id, 1, None, None).is_err());
    }

    #[test]
    fn expiration_moves_to_trash_and_restore_works() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        let doc = vault.save(&db, None, "data\n").unwrap();
        vault.attach_to_message(&db, &doc.id, 1).unwrap();
        // Force expiry in the past.
        {
            let conn = db.lock_conn();
            conn.execute(
                "UPDATE paste_documents SET expires_at = ?2 WHERE id = ?1",
                params![doc.id, "2000-01-01T00:00:00+00:00"],
            )
            .unwrap();
        }
        let n = vault.expire_overdue(&db).unwrap();
        assert_eq!(n, 1);
        let d = vault.get(&db, &doc.id).unwrap().unwrap();
        assert_eq!(d.status, "expired");
        assert!(vault.tool_read(&db, &doc.id, 1, None, None).is_err());

        vault.restore(&db, &doc.id).unwrap();
        let d = vault.get(&db, &doc.id).unwrap().unwrap();
        assert_eq!(d.status, "unread"); // has refs, no coverage
        assert!(vault.tool_read(&db, &doc.id, 1, None, None).is_ok());
    }

    #[test]
    fn search_finds_matches_without_reading() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        let doc = vault
            .save(&db, None, "alpha\nbeta ERROR here\ngamma\n")
            .unwrap();
        vault.attach_to_message(&db, &doc.id, 1).unwrap();
        let out = vault.tool_search(&db, &doc.id, 1, "error", None).unwrap();
        assert!(out.contains("2 |"));
        // Search must not count as a read.
        let (covered, _) = vault.coverage(&db, &doc.id, 1);
        assert_eq!(covered, 0);
    }

    #[test]
    fn empty_document_read() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        let doc = vault.save(&db, None, "").unwrap();
        vault.attach_to_message(&db, &doc.id, 1).unwrap();
        let out = vault.tool_read(&db, &doc.id, 1, None, None).unwrap();
        assert!(out.contains("empty document"));
    }

    #[test]
    fn unicode_content_preserved() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        let content = "héllo wörld 🌿\nligne deux\n";
        let doc = vault.save(&db, None, content).unwrap();
        vault.attach_to_message(&db, &doc.id, 1).unwrap();
        let out = vault
            .read_for_display(&db, &doc.id, Some(1), None, None)
            .unwrap();
        assert!(out.contains("héllo wörld 🌿"));
    }

    #[test]
    fn corrupted_paste_id_resolves() {
        let (vault, _dir) = temp_vault();
        let db = test_db();
        let doc = vault.save(&db, None, "data\n").unwrap();
        vault.attach_to_message(&db, &doc.id, 1).unwrap();

        // Truncated prefix (first 8 chars, like the filename suffix).
        let short = &doc.id[..8];
        assert_eq!(vault.resolve_id(&db, short, Some(1)).unwrap(), doc.id);
        // Missing dashes + a flipped hex digit mid-string.
        let compact: String = doc.id.chars().filter(|c| *c != '-').collect();
        let mut corrupted = compact.clone();
        let pos = corrupted.len() / 2;
        let replacement = if corrupted.as_bytes()[pos] == b'a' { 'b' } else { 'a' };
        corrupted.replace_range(pos..pos + 1, &replacement.to_string());
        assert_eq!(vault.resolve_id(&db, &corrupted, Some(1)).unwrap(), doc.id);
        // Khmer digits mixed into the id still resolve.
        let mut khmer = doc.id.clone();
        khmer.replace_range(10..11, "২"); // Khmer digit two → ASCII '2'
        assert_eq!(vault.resolve_id(&db, &khmer, Some(1)).unwrap(), doc.id);
        // Tool path end-to-end with a corrupted id records coverage on the
        // real document id.
        let out = vault.tool_read(&db, short, 1, None, None).unwrap();
        assert!(out.contains(&doc.id));
        let (covered, _) = vault.coverage(&db, &doc.id, 1);
        assert_eq!(covered, 1);
        // Garbage still fails.
        assert!(vault.resolve_id(&db, "zzzzzz", Some(1)).is_err());
    }

    #[test]
    fn ids_in_content_parsing() {
        let content = "text paste_id=\"abc-123\" more paste_id=\"def-456\" end";
        let ids = PasteVault::ids_in_content(content);
        assert_eq!(ids, vec!["abc-123".to_string(), "def-456".to_string()]);
    }
}


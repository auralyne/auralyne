use super::*;

    
    use std::env::temp_dir;

    pub(crate) fn tmpdir(tag: &str) -> PathBuf {
        let d = temp_dir().join(format!("auralyne_fs_test_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn meta(root: &Path) -> FileOpMeta {
        FileOpMeta {
            project_id: 1,
            project_root: root.to_string_lossy().to_string(),
            conversation_id: Some(1),
            tool_name: "test".into(),
            author: "ai".into(),
            reason: None,
        }
    }

    #[test]
    pub(crate) fn rejects_parent_traversal() {
        let root = tmpdir("trav");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        assert!(fs_
            .write_file(root.to_str().unwrap(), "../evil.txt", "x", &m, None)
            .is_err());
        assert!(fs_
            .write_file(root.to_str().unwrap(), "a/../../evil.txt", "x", &m, None)
            .is_err());
        assert!(fs_
            .write_file(root.to_str().unwrap(), "C:/Windows/x", "x", &m, None)
            .is_err());
        assert!(fs_
            .write_file(root.to_str().unwrap(), "/etc/passwd", "x", &m, None)
            .is_err());
        assert!(fs_
            .delete_path(root.to_str().unwrap(), "..\\..\\Windows", &m)
            .is_err());
    }

    #[test]
    pub(crate) fn write_creates_backup_and_history() {
        let root = tmpdir("write");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        let r = root.to_str().unwrap();

        fs_.write_file(r, "a.txt", "hello\n", &m, None).unwrap();
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "hello\n");

        // Second write must backup.
        let op2 = fs_.write_file(r, "a.txt", "world\n", &m, None).unwrap();
        let diff = fs_.get_diff(&op2).unwrap();
        assert!(diff
            .lines
            .iter()
            .any(|l| l.kind == "remove" && l.text == "hello"));
        assert!(diff
            .lines
            .iter()
            .any(|l| l.kind == "add" && l.text == "world"));

        let ops = fs_.list_operations(Some(1), None, 10).unwrap();
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0].operation, "write");
    }

    #[test]
    pub(crate) fn external_modification_warns_but_proceeds() {
        let root = tmpdir("extmod");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        let r = root.to_str().unwrap();

        fs_.write_file(r, "f.txt", "v1", &m, None).unwrap();
        let h1 = FileSafety::hash_bytes(b"v1");
        // External change: stale expected_hash must not block the write.
        fs::write(root.join("f.txt"), "v2-external").unwrap();
        let res = fs_.write_file(r, "f.txt", "v3", &m, Some(&h1));
        assert!(res.is_ok());
        assert_eq!(fs::read_to_string(root.join("f.txt")).unwrap(), "v3");
    }

    #[test]
    pub(crate) fn delete_goes_to_trash_and_restores() {
        let root = tmpdir("trash");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        let r = root.to_str().unwrap();

        fs_.write_file(r, "doomed.txt", " precious ", &m, None)
            .unwrap();
        let op = fs_.delete_path(r, "doomed.txt", &m).unwrap();
        assert!(!root.join("doomed.txt").exists());

        let trash = fs_.list_trash().unwrap();
        assert_eq!(trash.len(), 1);
        assert_eq!(trash[0].rel_path, "doomed.txt");

        fs_.restore_trash(&op).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("doomed.txt")).unwrap(),
            " precious "
        );
        assert!(fs_.list_trash().unwrap().is_empty());
    }

    #[test]
    pub(crate) fn undo_write_restores_before() {
        let root = tmpdir("undo");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        let r = root.to_str().unwrap();

        fs_.write_file(r, "u.txt", "first", &m, None).unwrap();
        let op = fs_.write_file(r, "u.txt", "second", &m, None).unwrap();
        fs_.undo_operation(&op, &m).unwrap();
        assert_eq!(fs::read_to_string(root.join("u.txt")).unwrap(), "first");
    }

    #[test]
    pub(crate) fn undo_create_removes_file() {
        let root = tmpdir("undocreate");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        let r = root.to_str().unwrap();

        let op = fs_.write_file(r, "new.txt", "data", &m, None).unwrap();
        fs_.undo_operation(&op, &m).unwrap();
        assert!(!root.join("new.txt").exists());
        // And it's in the trash — recoverable.
        assert_eq!(fs_.list_trash().unwrap().len(), 1);
    }

    #[test]
    pub(crate) fn symlink_escape_is_blocked() {
        let root = tmpdir("symlink");
        let outside = tmpdir("outside");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        let r = root.to_str().unwrap();

        // Try to create a symlink inside root pointing outside.
        #[cfg(windows)]
        {
            // Directory symlink needs privileges; junction doesn't.
            let link = root.join("escape");
            let _ = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(&link)
                .arg(&outside)
                .output();
            if link.exists() {
                let res = fs_.write_file(r, "escape/evil.txt", "x", &m, None);
                assert!(res.is_err(), "symlink/junction escape must be blocked");
            }
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, root.join("escape")).unwrap();
            let res = fs_.write_file(r, "escape/evil.txt", "x", &m, None);
            assert!(res.is_err());
        }
    }

    #[test]
    pub(crate) fn mkdir_and_delete_dir() {
        let root = tmpdir("mkdir");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        let r = root.to_str().unwrap();

        fs_.create_dir(r, "sub/dir", &m).unwrap();
        assert!(root.join("sub/dir").is_dir());
        // Duplicate fails.
        assert!(fs_.create_dir(r, "sub/dir", &m).is_err());

        fs_.write_file(r, "sub/dir/f.txt", "x", &m, None).unwrap();
        fs_.delete_path(r, "sub", &m).unwrap();
        assert!(!root.join("sub").exists());
        fs_.restore_trash(&fs_.list_trash().unwrap()[0].op_id)
            .unwrap();
        assert!(root.join("sub/dir/f.txt").exists());
    }

    #[test]
    pub(crate) fn history_survives_reopen() {
        let root = tmpdir("persist");
        let safety_dir = root.join("safety");
        {
            let fs_ = FileSafety::new(safety_dir.clone()).unwrap();
            let m = meta(&root);
            fs_.write_file(root.to_str().unwrap(), "p.txt", "data", &m, None)
                .unwrap();
        }
        // Reopen — history must persist.
        let fs2 = FileSafety::new(safety_dir).unwrap();
        let ops = fs2.list_operations(Some(1), None, 10).unwrap();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].rel_path, "p.txt");
    }

    #[test]
    pub(crate) fn command_risk_detection() {
        let root = tmpdir("risk");
        fs::create_dir_all(root.join("sub")).unwrap();
        let (risky, w) = FileSafety::analyze_command_risk(
            "del /s sub",
            &root.join("sub"),
            root.to_str().unwrap(),
        );
        assert!(risky);
        assert!(w.iter().any(|x| x.contains("Recursive")));

        let (risky2, _) =
            FileSafety::analyze_command_risk("cargo build", &root, root.to_str().unwrap());
        assert!(!risky2);
    }

    #[test]
    pub(crate) fn versions_list_and_restore_multiple_writes() {
        let root = tmpdir("versions");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let mut m = meta(&root);
        m.reason = Some("add feature X".into());
        let r = root.to_str().unwrap();

        // v0 -> v1 -> v2 -> v3 : each write snapshots the previous content.
        fs_.write_file(r, "v.txt", "v0", &m, None).unwrap();
        fs_.write_file(r, "v.txt", "v1", &m, None).unwrap();
        fs_.write_file(r, "v.txt", "v2", &m, None).unwrap();
        fs_.write_file(r, "v.txt", "v3", &m, None).unwrap();

        let versions = fs_.versions_for_path(r, "v.txt", Some(1)).unwrap();
        // 3 restorable versions (before v1, before v2, before v3), newest first.
        assert_eq!(versions.len(), 3);
        assert_eq!(versions[0].operation, "write");
        assert!(versions
            .iter()
            .all(|v| v.reason.as_deref() == Some("add feature X")));

        // Restore the OLDEST version explicitly -> content becomes "v0".
        let oldest = versions.last().unwrap().op_id.clone();
        fs_.restore_version(r, "v.txt", Some(&oldest), &m).unwrap();
        assert_eq!(fs::read_to_string(root.join("v.txt")).unwrap(), "v0");

        // The restore itself is listed as a version (reversible), and the
        // pre-restore content ("v3") can be brought back by its op id.
        let versions2 = fs_.versions_for_path(r, "v.txt", Some(1)).unwrap();
        assert!(versions2.iter().any(|v| v.operation == "restore"));
        let restore_op = versions2.iter().find(|v| v.operation == "restore").unwrap();
        fs_.restore_version(r, "v.txt", Some(&restore_op.op_id), &m)
            .unwrap();
        assert_eq!(fs::read_to_string(root.join("v.txt")).unwrap(), "v3");
    }

    #[test]
    pub(crate) fn restore_without_id_picks_newest_and_is_scoped() {
        let root = tmpdir("restore_scope");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m1 = FileOpMeta {
            conversation_id: Some(1),
            ..meta(&root)
        };
        let m2 = FileOpMeta {
            conversation_id: Some(2),
            ..meta(&root)
        };
        let r = root.to_str().unwrap();

        fs_.write_file(r, "s.txt", "a", &m1, None).unwrap();
        fs_.write_file(r, "s.txt", "b", &m1, None).unwrap();
        fs_.write_file(r, "s.txt", "c", &m2, None).unwrap();

        // Conversation 1 sees only its own versions (1 restorable: before "b").
        let v1 = fs_.versions_for_path(r, "s.txt", Some(1)).unwrap();
        assert_eq!(v1.len(), 1);
        // Conversation 2 sees its own (before "c" -> "b").
        let v2 = fs_.versions_for_path(r, "s.txt", Some(2)).unwrap();
        assert_eq!(v2.len(), 1);

        // Newest restore for conv 1 -> content "a".
        fs_.restore_version(r, "s.txt", None, &m1).unwrap();
        assert_eq!(fs::read_to_string(root.join("s.txt")).unwrap(), "a");

        // Wrong op id for this path is rejected.
        let foreign = v2[0].op_id.clone();
        assert!(fs_.restore_version(r, "s.txt", Some(&foreign), &m1).is_ok());
        // (op targets same path, so it is accepted; wrong-path check below)
        fs_.write_file(r, "other.txt", "x", &m1, None).unwrap();
        assert!(fs_
            .restore_version(r, "other.txt", Some(&foreign), &m1)
            .is_err());
    }

    #[test]
    pub(crate) fn backup_notice_mentions_version_id() {
        let root = tmpdir("notice");
        let fs_ = FileSafety::new(root.join("safety")).unwrap();
        let m = meta(&root);
        let r = root.to_str().unwrap();

        let op1 = fs_.write_file(r, "n.txt", "one", &m, None).unwrap();
        // First write created the file: no "before" snapshot -> no notice.
        assert!(fs_.backup_notice(&op1, "n.txt").is_empty());

        let op2 = fs_.write_file(r, "n.txt", "two", &m, None).unwrap();
        let notice = fs_.backup_notice(&op2, "n.txt");
        assert!(notice.contains("version_id="));
        assert!(notice.contains("restore_file_version"));
        assert!(notice.contains(&op2));
    }

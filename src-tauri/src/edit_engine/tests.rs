    use super::*;
    use serde_json::json;

    const SAMPLE: &str = "use std::fs;\n\nfn main() {\n    println!(\"Hello\");\n}\n\nfn goodbye() {\n    println!(\"Bye\");\n}\n";

    fn apply(content: &str, args: serde_json::Value) -> Result<EditOutcome, String> {
        apply_edit(content, &args)
    }

    #[test]
    fn replace_single_line() {
        let out = apply(
            SAMPLE,
            json!({"operation":"replace","old_string":"    println!(\"Hello\");","new_string":"    println!(\"Hi\");"}),
        )
        .unwrap();
        assert!(out.new_content.contains("println!(\"Hi\");"));
        assert!(!out.new_content.contains("println!(\"Hello\");"));
        assert_eq!(out.lines_added, 1);
        assert_eq!(out.lines_removed, 1);
        // Unrelated content byte-for-byte identical
        assert!(out.new_content.starts_with("use std::fs;\n\nfn main() {\n"));
        assert!(out
            .new_content
            .ends_with("fn goodbye() {\n    println!(\"Bye\");\n}\n"));
    }

    #[test]
    fn replace_whole_function() {
        let out = apply(
            SAMPLE,
            json!({"operation":"replace",
                   "old_string":"fn goodbye() {\n    println!(\"Bye\");\n}\n",
                   "new_string":"fn farewell() {\n    println!(\"Bye\");\n}\n"}),
        )
        .unwrap();
        assert!(out.new_content.contains("fn farewell()"));
        assert!(!out.new_content.contains("fn goodbye()"));
    }

    #[test]
    fn insert_between_functions() {
        let out = apply(
            SAMPLE,
            json!({"operation":"insert",
                   "anchor":"fn goodbye() {",
                   "position":"before",
                   "new_string":"fn middle() {\n    println!(\"Mid\");\n}\n\n"}),
        )
        .unwrap();
        let pos_mid = out.new_content.find("fn middle()").unwrap();
        let pos_bye = out.new_content.find("fn goodbye()").unwrap();
        assert!(pos_mid < pos_bye);
        assert!(out.new_content.contains("}\n\nfn middle()"));
    }

    #[test]
    fn insert_at_start_and_end() {
        let out = apply(
            SAMPLE,
            json!({"operation":"insert","at":"start","new_string":"// header\n"}),
        )
        .unwrap();
        assert!(out.new_content.starts_with("// header\nuse std::fs;"));
        let out = apply(
            SAMPLE,
            json!({"operation":"insert","at":"end","new_string":"// footer"}),
        )
        .unwrap();
        assert!(
            out.new_content.ends_with("}\n// footer\n")
                || out.new_content.ends_with("}\n// footer")
        );
    }

    #[test]
    fn insert_at_line() {
        // Insert before line 7 ("fn goodbye() {")
        let out = apply(
            SAMPLE,
            json!({"operation":"insert","line":7,"new_string":"// marker\n"}),
        )
        .unwrap();
        let lines: Vec<&str> = out.new_content.lines().collect();
        assert_eq!(lines[6], "// marker");
        assert_eq!(lines[7], "fn goodbye() {");
        // Append at total+1
        let total = line_count(SAMPLE);
        let out = apply(
            SAMPLE,
            json!({"operation":"insert","line":total+1,"new_string":"// tail\n"}),
        )
        .unwrap();
        assert!(out.new_content.trim_end().ends_with("// tail"));
        // Out of range
        assert!(apply(
            SAMPLE,
            json!({"operation":"insert","line":999,"new_string":"x"})
        )
        .is_err());
    }

    #[test]
    fn delete_exact_block() {
        let out = apply(
            SAMPLE,
            json!({"operation":"delete",
                   "old_string":"fn goodbye() {\n    println!(\"Bye\");\n}\n"}),
        )
        .unwrap();
        assert!(!out.new_content.contains("goodbye"));
        assert!(out.new_content.contains("fn main()"));
    }

    #[test]
    fn delete_line_range_validated() {
        let expected = "fn goodbye() {\n    println!(\"Bye\");\n}";
        let out = apply(
            SAMPLE,
            json!({"operation":"delete","start_line":7,"end_line":9,"expected_content":expected}),
        )
        .unwrap();
        assert!(!out.new_content.contains("goodbye"));
        assert!(out.new_content.trim_end().ends_with("}"));
    }

    #[test]
    fn replace_lines() {
        let out = apply(
            SAMPLE,
            json!({"operation":"replace_lines","start_line":3,"end_line":5,
                   "expected_content":"fn main() {\n    println!(\"Hello\");\n}",
                   "new_content":"fn main() {\n    println!(\"Hi\");\n    println!(\"Extra\");\n}"}),
        )
        .unwrap();
        assert!(out.new_content.contains("println!(\"Hi\");"));
        assert!(out.new_content.contains("println!(\"Extra\");"));
        assert!(!out.new_content.contains("println!(\"Hello\");"));
        assert_eq!(out.lines_added, 4);
        assert_eq!(out.lines_removed, 3);
    }

    #[test]
    fn multiple_identical_matches_error() {
        let content = "foo\nbar\nfoo\n";
        let err = apply(
            content,
            json!({"operation":"replace","old_string":"foo","new_string":"baz"}),
        )
        .unwrap_err();
        assert!(err.contains("2 locations"), "got: {}", err);
        // replace_all works
        let out = apply(
            content,
            json!({"operation":"replace","old_string":"foo","new_string":"baz","replace_all":true}),
        )
        .unwrap();
        assert_eq!(out.new_content, "baz\nbar\nbaz\n");
    }

    #[test]
    fn incorrect_line_numbers_error() {
        let err = apply(
            SAMPLE,
            json!({"operation":"replace_lines","start_line":50,"end_line":60,
                   "expected_content":"x","new_content":"y"}),
        )
        .unwrap_err();
        assert!(err.contains("Invalid line range"), "got: {}", err);
    }

    #[test]
    fn stale_expected_content_error() {
        let err = apply(
            SAMPLE,
            json!({"operation":"replace_lines","start_line":3,"end_line":5,
                   "expected_content":"fn main() {\n    println!(\"DIFFERENT\");\n}",
                   "new_content":"x"}),
        )
        .unwrap_err();
        assert!(err.contains("does not match"), "got: {}", err);
        assert!(err.contains("Actual content"));
    }

    #[test]
    fn tabs_and_nested_indentation_preserved() {
        let content = "fn f() {\n\tif x {\n\t\t\tdeep();\n\t}\n}\n";
        let out = apply(
            content,
            json!({"operation":"replace","old_string":"\t\t\tdeep();","new_string":"\t\t\tdeeper();"}),
        )
        .unwrap();
        assert!(out.new_content.contains("\t\t\tdeeper();"));
        assert!(out.new_content.contains("\tif x {"));
        assert!(!out.new_content.contains("    if x")); // no space conversion
    }

    #[test]
    fn crlf_file_preserved() {
        let content = "line1\r\nline2\r\nline3\r\n";
        // Model sends LF-only old_string; CRLF fallback must match.
        let out = apply(
            content,
            json!({"operation":"replace","old_string":"line2","new_string":"LINE2"}),
        )
        .unwrap();
        assert_eq!(out.new_content, "line1\r\nLINE2\r\nline3\r\n");
        // Multi-line new content gets CRLF.
        let out = apply(
            content,
            json!({"operation":"replace","old_string":"line2\nline3","new_string":"a\nb"}),
        )
        .unwrap();
        assert_eq!(out.new_content, "line1\r\na\r\nb\r\n");
    }

    #[test]
    fn empty_lines_numbered() {
        let view = numbered_view(SAMPLE, "test.rs", None, None).unwrap();
        assert!(view.contains("2 | \n") || view.contains("2 |")); // empty line 2
        assert!(view.contains("1 | use std::fs;"));
        assert!(view.contains("Total lines: 9"));
        assert!(view.contains("Hash: sha256:"));
        assert!(view.contains("Returned lines: 1-9 of 9"));
    }

    #[test]
    fn unicode_preserved() {
        let content = "// café ☕ naïve\nfn () {}\n";
        let out = apply(
            content,
            json!({"operation":"replace","old_string":"café","new_string":"thé"}),
        )
        .unwrap();
        assert!(out.new_content.contains("thé ☕ naïve"));
        assert!(out.new_content.contains(""));
    }

    #[test]
    fn large_file_edit() {
        let mut content = String::new();
        for i in 1..=10000 {
            content.push_str(&format!("line {}\n", i));
        }
        let out = apply(
            &content,
            json!({"operation":"replace","old_string":"line 5000","new_string":"LINE 5000"}),
        )
        .unwrap();
        assert!(out.new_content.contains("LINE 5000"));
        assert_eq!(out.total_lines, 10000);
    }

    #[test]
    fn hash_mismatch_warns_but_applies() {
        let hash = content_hash(SAMPLE);
        // A stale expected_hash no longer blocks the edit: it is flagged via
        // hash_stale and the exact old_string match remains the real guard.
        let stale = apply(
            SAMPLE,
            json!({"operation":"replace","old_string":"Hello","new_string":"Hi","expected_hash":"sha256:deadbeef"}),
        )
        .unwrap();
        assert!(stale.hash_stale);
        assert!(stale.new_content.contains("Hi"));
        let ok = apply(
            SAMPLE,
            json!({"operation":"replace","old_string":"Hello","new_string":"Hi","expected_hash":hash}),
        )
        .unwrap();
        assert!(ok.new_content.contains("Hi"));
        assert!(!ok.hash_stale);
        // Bare hex digest (model stripped the "sha256:" prefix) must also pass.
        let bare = hash.strip_prefix(HASH_PREFIX).unwrap().to_string();
        let ok_bare = apply(
            SAMPLE,
            json!({"operation":"replace","old_string":"Hello","new_string":"Hi","expected_hash":bare}),
        )
        .unwrap();
        assert!(ok_bare.new_content.contains("Hi"));
    }

    #[test]
    fn legacy_args_still_work() {
        let out = apply(SAMPLE, json!({"old_text":"Hello","new_text":"Hi"})).unwrap();
        assert!(out.new_content.contains("Hi"));
    }

    #[test]
    fn not_found_error_is_helpful() {
        let err = apply(
            SAMPLE,
            json!({"operation":"replace","old_string":"nonexistent","new_string":"x"}),
        )
        .unwrap_err();
        assert!(err.contains("not found"), "got: {}", err);
    }

    #[test]
    fn line_range_read_view() {
        let view = numbered_view(SAMPLE, "a.rs", Some(3), Some(5)).unwrap();
        assert!(view.contains("Returned lines: 3-5 of 9"));
        assert!(view.contains("3 | fn main() {"));
        assert!(view.contains("5 | }"));
        assert!(!view.contains("1 | use std::fs;"));
        assert!(numbered_view(SAMPLE, "a.rs", Some(50), None).is_err());
    }

    #[test]
    fn delete_whole_line_leaves_no_empty_line() {
        let content = "a\nb\nc\n";
        let out = apply(content, json!({"operation":"delete","old_string":"b"})).unwrap();
        assert_eq!(out.new_content, "a\nc\n");
    }

    #[test]
    fn path_validation() {
        assert!(validate_relative_path("src/main.rs").is_ok());
        assert!(validate_relative_path("../evil.rs").is_err());
        assert!(validate_relative_path(r"C:\abs.rs").is_err());
        assert!(validate_relative_path("").is_err());
        assert!(validate_relative_path("a/../../b").is_err());
    }

    #[test]
    fn bom_preserved() {
        let content = "\u{feff}fn main() {}\n";
        let out = apply(
            content,
            json!({"operation":"replace","old_string":"fn main() {}","new_string":"fn main() { /*x*/ }"}),
        )
        .unwrap();
        assert!(out.new_content.starts_with('\u{feff}'));
    }

    #[test]
    fn replace_accepts_expected_content_as_old_string() {
        // Model sends replace_lines-style args with operation="replace".
        let out = apply(
            SAMPLE,
            json!({"operation":"replace",
                   "expected_content":"fn goodbye() {\n    println!(\"Bye\");\n}",
                   "new_content":"fn farewell() {\n    println!(\"Bye\");\n}"}),
        )
        .unwrap();
        assert!(out.new_content.contains("fn farewell()"));
        assert!(!out.new_content.contains("fn goodbye()"));
    }

    #[test]
    fn replace_lines_derives_range_from_expected_content() {
        let out = apply(
            SAMPLE,
            json!({"operation":"replace_lines",
                   "expected_content":"fn goodbye() {\n    println!(\"Bye\");\n}",
                   "new_content":"fn farewell() {\n    println!(\"Bye\");\n}"}),
        )
        .unwrap();
        assert!(out.new_content.contains("fn farewell()"));
        assert!(!out.new_content.contains("fn goodbye()"));
    }

    #[test]
    fn delete_derives_range_from_expected_content() {
        let out = apply(
            SAMPLE,
            json!({"operation":"delete",
                   "expected_content":"fn goodbye() {\n    println!(\"Bye\");\n}"}),
        )
        .unwrap();
        assert!(!out.new_content.contains("goodbye"));
        assert!(out.new_content.contains("fn main()"));
    }

    #[test]
    fn derived_range_requires_unique_match() {
        let content = "dup\ndup\n";
        let err = apply(
            content,
            json!({"operation":"replace_lines","expected_content":"dup","new_content":"x"}),
        )
        .unwrap_err();
        assert!(err.contains("locations"), "got: {}", err);
    }

    #[test]
    fn replace_lines_bare_line_numbers() {
        // No expected_content: the exact requested lines are replaced.
        let out = apply(
            SAMPLE,
            json!({"operation":"replace_lines","start_line":7,"end_line":9,
                   "new_string":"fn farewell() {\n    println!(\"Bye\");\n}"}),
        )
        .unwrap();
        assert!(out.new_content.contains("fn farewell()"), "{}", out.new_content);
        assert!(!out.new_content.contains("fn goodbye()"));
    }

    #[test]
    fn replace_lines_snaps_clipped_multiline_call() {
        // Model only gave the inner lines of a multi-line call; the range
        // must expand to the whole statement instead of corrupting it.
        let content = "import bpy\n\nresult = compute(\n    alpha,\n    beta,\n    gamma,\n)\nnext = 1\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":4,"end_line":5,
                   "new_string":"    alpha2,\n    beta2,"}),
        )
        .unwrap();
        // The whole compute(...) statement (lines 3-7) was replaced.
        assert!(out.new_content.contains("    alpha2,\n    beta2,"), "{}", out.new_content);
        assert!(!out.new_content.contains("gamma"), "{}", out.new_content);
        assert!(out.new_content.contains("next = 1"));
        assert!(out.range_note.is_some(), "expected auto-expand note");
    }

    #[test]
    fn replace_lines_does_not_swallow_block_header() {
        // Replacing a line right after `if x:` must not pull the header in.
        let content = "def f():\n    if ready:\n        go()\n    done()\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":3,
                   "new_string":"        go_fast()"}),
        )
        .unwrap();
        assert!(out.new_content.contains("    if ready:"), "{}", out.new_content);
        assert!(out.new_content.contains("        go_fast()"));
        assert!(out.new_content.contains("    done()"));
    }

    #[test]
    fn delete_bare_line_range() {
        let out = apply(
            SAMPLE,
            json!({"operation":"delete","start_line":7,"end_line":9}),
        )
        .unwrap();
        assert!(!out.new_content.contains("goodbye"), "{}", out.new_content);
        assert!(out.new_content.contains("fn main()"));
    }

    #[test]
    fn operation_inferred_from_line_numbers() {
        // No 'operation' key: start_line + new_string → replace_lines.
        let out = apply(
            SAMPLE,
            json!({"start_line":7,"end_line":9,
                   "new_string":"fn farewell() {\n    println!(\"Bye\");\n}"}),
        )
        .unwrap();
        assert!(out.new_content.contains("fn farewell()"));
        // start_line without new text → delete.
        let out2 = apply(SAMPLE, json!({"start_line":7,"end_line":9})).unwrap();
        assert!(!out2.new_content.contains("goodbye"));
    }

    #[test]
    fn replace_punctuation_insensitive_fallback() {
        // old_string with dropped parens/commas still matches uniquely.
        let content = "def f():\n    result = compute(alpha, beta, gamma)\n    return result\n";
        let out = apply(
            content,
            json!({"operation":"replace",
                   "old_string":"    result = compute alpha beta gamma",
                   "new_string":"    result = compute(alpha, beta, delta)"}),
        )
        .unwrap();
        assert!(out.new_content.contains("compute(alpha, beta, delta)"), "{}", out.new_content);
    }

    #[test]
    fn replace_punct_fallback_requires_unique_match() {
        let content = "x = foo(a, b)\nx = foo(a, b)\n";
        let err = apply(
            content,
            json!({"operation":"replace",
                   "old_string":"x = foo a b",
                   "new_string":"x = foo(a, c)"}),
        )
        .unwrap_err();
        // Two punct-insensitive candidates → must not silently pick one.
        assert!(err.contains("locations"), "got: {}", err);
    }

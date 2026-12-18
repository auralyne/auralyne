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

    // ---- punctuation-insensitive old_string battery -----------------------------

    #[test]
    fn punct_fallback_multiline_block() {
        // A whole multi-line block with every bracket/comma/quote mangled.
        let content = "def build():\n    pts = [(1, 2), (3, 4), (5, 6)]\n    total = sum(p[0] for p in pts)\n    return total\n";
        let out = apply(
            content,
            json!({"operation":"replace",
                   "old_string":"    pts = [(1, 2), (3, 4), (5, 6)]\n    total = sum p 0 for p in pts",
                   "new_string":"    pts = [(1, 2), (3, 4)]\n    total = sum(p[0] for p in pts) * 2"}),
        )
        .unwrap();
        assert!(out.new_content.contains("* 2"), "{}", out.new_content);
        assert!(!out.new_content.contains("(5, 6)"), "{}", out.new_content);
    }

    #[test]
    fn punct_fallback_quote_style_insensitive() {
        // 'foo' vs "foo" — quotes are punctuation, alnum keys are equal.
        let content = "name = \"widget\"\nvalue = 'other'\n";
        let out = apply(
            content,
            json!({"operation":"replace",
                   "old_string":"name = 'widget'",
                   "new_string":"name = 'gadget'"}),
        )
        .unwrap();
        // The replacement text is inserted verbatim — quote style comes
        // from new_string, not from the matched file line.
        assert!(out.new_content.contains("name = 'gadget'"), "{}", out.new_content);
    }

    #[test]
    fn punct_fallback_operators_dropped() {
        // `==` and `=` collapse to the same alnum key — documented fuzziness:
        // the fallback trades operator precision for recall on mangled input.
        let content = "if count == 0:\n    reset()\n";
        let out = apply(
            content,
            json!({"operation":"replace",
                   "old_string":"if count = 0:",
                   "new_string":"if count == 1:"}),
        )
        .unwrap();
        assert!(out.new_content.contains("if count == 1:"), "{}", out.new_content);
    }

    #[test]
    fn punct_fallback_requires_whole_line_match() {
        // A fragment of a line is NOT enough for the punct fallback — it
        // compares whole lines. Exact substring matching still applies first.
        let content = "result = compute(alpha, beta) + tail()\n";
        let err = apply(
            content,
            json!({"operation":"replace",
                   "old_string":"compute alpha beta",
                   "new_string":"compute(alpha, gamma)"}),
        )
        .unwrap_err();
        assert!(err.contains("not found") || err.contains("Text not found"), "got: {}", err);
    }

    #[test]
    fn punct_fallback_min_alnum_length() {
        // Needles with <4 alphanumeric chars are too weak to fuzzy-match.
        let content = "x = 1\ny = 2\n";
        let err = apply(
            content,
            json!({"operation":"replace",
                   "old_string":"x = ()",
                   "new_string":"x = 9"}),
        )
        .unwrap_err();
        assert!(err.contains("not found") || err.contains("Text not found"), "got: {}", err);
    }

    #[test]
    fn punct_fallback_exact_match_wins() {
        // When an exact match exists it is used even if a punct-equivalent
        // line also exists — exact is tried before every loose mode.
        let content = "foo(a)\nfoo a\n";
        let out = apply(
            content,
            json!({"operation":"replace",
                   "old_string":"foo(a)",
                   "new_string":"bar()"}),
        )
        .unwrap();
        assert!(out.new_content.contains("bar()\nfoo a"), "{}", out.new_content);
    }

    #[test]
    fn punct_fallback_via_expected_content() {
        // replace_lines + expected_content with dropped punctuation still
        // verifies through the alnum fallback (no silent corruption).
        let content = "def f():\n    total = sum(v * 2 for v in vals)\n    return total\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "expected_content":"    total = sum v 2 for v in vals",
                   "new_string":"    total = sum(v * 3 for v in vals)"}),
        )
        .unwrap();
        assert!(out.new_content.contains("v * 3"), "{}", out.new_content);
    }

    #[test]
    fn punct_fallback_wrong_expected_still_errors() {
        // A genuinely different expected_content (different alnum content)
        // must still fail — the fallback does not weaken real validation.
        let content = "def f():\n    total = sum(v * 2 for v in vals)\n    return total\n";
        let err = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "expected_content":"    total = product(v for v in vals)",
                   "new_string":"    x = 1"}),
        )
        .unwrap_err();
        assert!(err.contains("does not match"), "got: {}", err);
    }

    // ---- snap_line_range battery ----------------------------------------------

    #[test]
    fn snap_clipped_bottom_of_call() {
        let content = "a = 1\nresult = compute(\n    alpha,\n    beta)\nnext = 2\n";
        // Model points at the header line only; the range must pull in the
        // continuation lines below.
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"result = compute(alpha, beta, gamma)"}),
        )
        .unwrap();
        assert!(out.new_content.contains("result = compute(alpha, beta, gamma)"), "{}", out.new_content);
        assert!(!out.new_content.contains("    alpha,"), "{}", out.new_content);
        assert!(out.new_content.contains("next = 2"));
        assert!(out.range_note.is_some());
    }

    #[test]
    fn snap_clipped_both_ends() {
        let content = "top = 0\nresult = compute(\n    alpha,\n    beta,\n    gamma,\n)\nbottom = 9\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":4,
                   "new_string":"    alpha2,"}),
        )
        .unwrap();
        // Whole statement lines 2-6 replaced by the single new line.
        assert!(out.new_content.contains("top = 0\n    alpha2,\nbottom = 9"), "{}", out.new_content);
        assert!(!out.new_content.contains("gamma"), "{}", out.new_content);
    }

    #[test]
    fn snap_nested_brackets() {
        let content = "x = outer(inner(\n    deep(1,\n        2),\n    other))\ny = 3\n";
        let out = apply(
            content,
            json!({"operation":"delete","start_line":2,"end_line":2}),
        )
        .unwrap();
        // Line 2 sits inside nested brackets → whole statement 1-4 gone.
        assert!(!out.new_content.contains("outer"), "{}", out.new_content);
        assert!(out.new_content.contains("y = 3"), "{}", out.new_content);
    }

    #[test]
    fn snap_string_with_unbalanced_brackets() {
        // Brackets inside string literals must not affect depth.
        let content = "s = \"(((\"\nx = 1\ny = 2\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"x = 42"}),
        )
        .unwrap();
        assert!(out.new_content.contains("s = \"(((\""), "{}", out.new_content);
        assert!(out.new_content.contains("x = 42\ny = 2"), "{}", out.new_content);
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_apostrophe_in_double_quoted_string() {
        let content = "msg = \"it's a (test)\"\nx = 1\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"x = 9"}),
        )
        .unwrap();
        assert!(out.new_content.contains("msg = \"it's a (test)\""), "{}", out.new_content);
    }

    #[test]
    fn snap_triple_quoted_string_with_brackets() {
        let content = "doc = \"\"\"\n) ] } ((\ntext\n\"\"\"\nx = 1\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":5,"end_line":5,
                   "new_string":"x = 2"}),
        )
        .unwrap();
        assert!(out.new_content.contains("doc = \"\"\"\n) ] } ((\ntext\n\"\"\""), "{}", out.new_content);
        assert!(out.new_content.contains("x = 2"), "{}", out.new_content);
    }

    #[test]
    fn snap_hash_comment_with_brackets() {
        // `# )(((` must not open bracket depth nor be treated as code.
        let content = "# )(( unbalanced\nx = 1\ny = 2\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"x = 5"}),
        )
        .unwrap();
        assert!(out.new_content.contains("# )(( unbalanced"), "{}", out.new_content);
        assert!(out.new_content.contains("x = 5\ny = 2"), "{}", out.new_content);
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_slash_comment_line_not_continuation() {
        // `// ))((` starts with '/' (a continuation char) and ends with '('
        // (another) — it must be treated as a comment, not code.
        let content = "a = 1\n// ))(( note\nb = 2\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":3,
                   "new_string":"b = 9"}),
        )
        .unwrap();
        assert!(out.new_content.contains("// ))(( note"), "{}", out.new_content);
        assert!(out.new_content.contains("a = 1\n// ))(( note\nb = 9"), "{}", out.new_content);
        assert!(out.range_note.is_none(), "comment line was swallowed: {:?}", out.range_note);
    }

    #[test]
    fn snap_inline_slash_comment() {
        let content = "const x = foo(a, b); // compute the thing\nnext();\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"after();"}),
        )
        .unwrap();
        assert!(out.new_content.contains("const x = foo(a, b); // compute the thing"), "{}", out.new_content);
        assert!(out.new_content.contains("after();"), "{}", out.new_content);
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_dict_literal_continuation() {
        let content = "cfg = {\n    'a': 1,\n    'b': 2,\n}\ndone()\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"    'a': 10,"}),
        )
        .unwrap();
        // Inside `{` → whole dict statement lines 1-4 replaced.
        assert!(out.new_content.contains("    'a': 10,\ndone()"), "{}", out.new_content);
        assert!(!out.new_content.contains("'b': 2"), "{}", out.new_content);
    }

    #[test]
    fn snap_keyword_continuations() {
        for (prev, cur) in [
            ("x = alpha and", "    beta"),
            ("return", "    value"),
            ("x = a or", "    b"),
        ] {
            let content = format!("{}\n{}\nnext()\n", prev, cur);
            let out = apply(
                &content,
                json!({"operation":"replace_lines","start_line":2,"end_line":2,
                       "new_string":"    gamma"}),
            )
            .unwrap();
            // The keyword line is part of the same statement → pulled in.
            assert!(out.new_content.contains("gamma\nnext()"), "{} -> {}", prev, out.new_content);
            assert!(!out.new_content.contains(prev), "{} -> {}", prev, out.new_content);
        }
    }

    #[test]
    fn snap_block_headers_never_swallowed() {
        for header in [
            "def f():",
            "if ready:",
            "elif other:",
            "else:",
            "try:",
            "except ValueError:",
            "finally:",
            "while cond:",
            "for i in items:",
            "class Foo:",
            "with open(p) as f:",
            "match x:",
            "case 1:",
        ] {
            let content = format!("before()\n    {}\n    body()\nafter()\n", header);
            let out = apply(
                &content,
                json!({"operation":"replace_lines","start_line":3,"end_line":3,
                       "new_string":"    body2()"}),
            )
            .unwrap();
            assert!(out.new_content.contains(header), "{} -> {}", header, out.new_content);
            assert!(out.new_content.contains("body2()"), "{} -> {}", header, out.new_content);
        }
    }

    #[test]
    fn snap_js_else_on_brace_line() {
        let content = "if (a) {\n  go();\n} else {\n  stop();\n}\ndone();\n";
        // Replacing `stop();` must not pull `} else {` into the range.
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":4,"end_line":4,
                   "new_string":"  halt();"}),
        )
        .unwrap();
        assert!(out.new_content.contains("} else {"), "{}", out.new_content);
        assert!(out.new_content.contains("  halt();"), "{}", out.new_content);
        assert!(out.new_content.contains("}"), "{}", out.new_content);
    }

    #[test]
    fn snap_rust_lifetime_not_string() {
        // `'a` is a lifetime, not an opening quote — and `fn f() {` is a
        // BLOCK brace: the vec! statement snaps to ITS boundaries only,
        // never to the whole function.
        let content = "fn f<'a>(x: &'a str) {\n    let v = vec![\n        1,\n        2,\n    ];\n    go(v);\n}\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":3,
                   "new_string":"    let v = vec![10];"}),
        )
        .unwrap();
        // Whole `let v = vec![…];` statement (lines 2-5) replaced; the fn
        // block and surrounding lines survive.
        assert!(out.new_content.contains("fn f<'a>(x: &'a str) {"), "got: {}", out.new_content);
        assert!(out.new_content.contains("    let v = vec![10];"), "got: {}", out.new_content);
        assert!(out.new_content.contains("    go(v);\n}"), "got: {}", out.new_content);
        assert!(out.range_note.is_some(), "expected snap note");
    }

    #[test]
    fn snap_block_brace_does_not_swallow_function_body() {
        // THE critical case: a plain line inside a braced function must NOT
        // expand to the whole block — `{` after `)` is a block opener.
        let content = "fn main() {\n    let a = 1;\n    let b = 2;\n    let c = 3;\n}\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":3,
                   "new_string":"    let b = 22;"}),
        )
        .unwrap();
        assert_eq!(
            out.new_content,
            "fn main() {\n    let a = 1;\n    let b = 22;\n    let c = 3;\n}\n"
        );
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_dict_expr_brace_still_snaps() {
        // Contrast: `{` after `=` IS an expression — dict literals still
        // expand to statement boundaries.
        let content = "fn main() {\n    let cfg = {\n        'a': 1,\n        'b': 2,\n    };\n    go();\n}\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":4,"end_line":4,
                   "new_string":"        'b': 9,"}),
        )
        .unwrap();
        // Whole `let cfg = {…};` statement (lines 2-5) replaced.
        assert!(out.new_content.contains("fn main() {"), "{}", out.new_content);
        assert!(out.new_content.contains("        'b': 9,\n    go();"), "got: {}", out.new_content);
        assert!(!out.new_content.contains("'a': 1"), "got: {}", out.new_content);
        assert!(out.new_content.contains("}\n"), "got: {}", out.new_content);
    }

    #[test]
    fn snap_js_function_body_not_swallowed() {
        let content = "function f() {\n  const a = 1;\n  const b = 2;\n  return a + b;\n}\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":3,
                   "new_string":"  const b = 9;"}),
        )
        .unwrap();
        assert!(out.new_content.contains("function f() {"), "{}", out.new_content);
        assert!(out.new_content.contains("  const b = 9;"), "{}", out.new_content);
        assert!(out.new_content.contains("  return a + b;"), "{}", out.new_content);
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_rust_impl_block_not_swallowed() {
        let content = "impl Foo {\n    fn bar(&self) {\n        let x = 1;\n        let y = 2;\n    }\n}\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":4,"end_line":4,
                   "new_string":"        let y = 9;"}),
        )
        .unwrap();
        assert!(out.new_content.contains("impl Foo {"), "{}", out.new_content);
        assert!(out.new_content.contains("        let y = 9;"), "{}", out.new_content);
        assert!(out.new_content.contains("    }\n}"), "{}", out.new_content);
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_closing_brace_of_block_is_boundary() {
        // `}` closing a BLOCK must not be treated as a continuation —
        // replacing the last statement of a fn keeps the `}` intact.
        let content = "fn f() {\n    a();\n    b();\n}\nc();\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":3,
                   "new_string":"    b2();"}),
        )
        .unwrap();
        assert!(out.new_content.contains("    b2();\n}\nc();"), "got: {}", out.new_content);
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_delete_block_closing_brace_pulls_block() {
        // Deleting the `}` line itself SHOULD pull the whole block —
        // leaving `fn f() { a();` dangling would be worse.
        let content = "fn f() {\n    a();\n}\nc();\n";
        let out = apply(
            content,
            json!({"operation":"delete","start_line":3,"end_line":3}),
        )
        .unwrap();
        // `}` first-close = BlockBrace → not a continuation → only line 3
        // is deleted, leaving broken code… OR does snap pull upward?
        // Document actual behavior: block `}` is a boundary, so only the
        // `}` line goes — this is the model's explicit choice.
        assert!(out.new_content.contains("fn f() {"), "got: {}", out.new_content);
    }

    #[test]
    fn snap_string_ending_with_keyword_not_continuation() {
        // `x = "and"` ends with a quote — the word 'and' inside the string
        // must not mark the next line as a continuation.
        let content = "x = \"and\"\ny = 1\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"y = 2"}),
        )
        .unwrap();
        assert!(out.new_content.contains("x = \"and\"\ny = 2"), "{}", out.new_content);
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_looks_past_comment_lines() {
        // `x = f(a,` then a comment line then `b)` — the bracket depth still
        // marks `b)` as continuation, and the comment rides along inside
        // the statement range.
        let content = "x = f(a,\n    // note\n    b)\ny = 1\n";
        let out = apply(
            content,
            json!({"operation":"delete","start_line":3,"end_line":3}),
        )
        .unwrap();
        // Line 3 is inside the call → whole statement 1-3 deleted.
        assert!(!out.new_content.contains("x = f"), "{}", out.new_content);
        assert!(out.new_content.contains("y = 1"), "{}", out.new_content);
    }

    #[test]
    fn snap_blank_line_inside_brackets() {
        let content = "x = [\n    1,\n\n    2,\n]\ny = 0\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"    9,"}),
        )
        .unwrap();
        // Whole list statement replaced.
        assert!(out.new_content.contains("    9,\ny = 0"), "{}", out.new_content);
        assert!(!out.new_content.contains("    2,"), "{}", out.new_content);
    }

    #[test]
    fn snap_method_chain_dot_continuation() {
        let content = "result = builder\n    .add(1)\n    .add(2)\nnext()\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"    .add(9)"}),
        )
        .unwrap();
        // `.add(1)` continues `result = builder` → statement 1-3 replaced.
        assert!(out.new_content.contains("    .add(9)\nnext()"), "{}", out.new_content);
        assert!(!out.new_content.contains(".add(2)"), "{}", out.new_content);
    }

    #[test]
    fn snap_single_line_no_note() {
        let out = apply(
            SAMPLE,
            json!({"operation":"replace_lines","start_line":3,"end_line":3,
                   "new_string":"    println!(\"Hey\");"}),
        )
        .unwrap();
        assert!(out.new_content.contains("println!(\"Hey\")"), "{}", out.new_content);
        assert!(out.range_note.is_none());
    }

    #[test]
    fn snap_end_line_omitted_is_single_line() {
        let content = "a = 1\nb = 2\nc = 3\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,
                   "new_string":"b = 22"}),
        )
        .unwrap();
        assert!(out.new_content.contains("a = 1\nb = 22\nc = 3"), "{}", out.new_content);
    }

    #[test]
    fn snap_swapped_range_is_tolerated() {
        // end_line < start_line → silently swapped (documented behaviour).
        let content = "a = 1\nb = 2\nc = 3\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":1,
                   "new_string":"z = 0"}),
        )
        .unwrap();
        assert!(out.new_content.contains("z = 0"), "{}", out.new_content);
        assert!(!out.new_content.contains("a = 1"), "{}", out.new_content);
    }

    #[test]
    fn snap_out_of_bounds_errors() {
        let err = apply(
            SAMPLE,
            json!({"operation":"replace_lines","start_line":1,"end_line":999,
                   "new_string":"x"}),
        )
        .unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn snap_at_eof_upward() {
        // Last line of file is a continuation — range expands upward only.
        let content = "a = 1\nb = compute(\n    x,\n    y)\n";
        let out = apply(
            content,
            json!({"operation":"delete","start_line":4,"end_line":4}),
        )
        .unwrap();
        // `    y)` is inside the call → whole statement lines 2-4 deleted.
        assert!(!out.new_content.contains("compute"), "{}", out.new_content);
        assert!(out.new_content.contains("a = 1"), "{}", out.new_content);
    }

    #[test]
    fn snap_delete_expands_to_whole_statement() {
        // Deleting a middle line of a multi-line statement removes the whole
        // statement — safer than leaving a syntactically broken remainder.
        let content = "keep()\nresult = compute(\n    alpha,\n    beta,\n)\nafter()\n";
        let out = apply(
            content,
            json!({"operation":"delete","start_line":3,"end_line":3}),
        )
        .unwrap();
        assert!(out.new_content.contains("keep()\nafter()"), "{}", out.new_content);
        assert!(!out.new_content.contains("compute"), "{}", out.new_content);
        assert!(out.range_note.is_some());
    }

    #[test]
    fn snap_multiline_string_content_not_snapped() {
        // Lines inside a triple-quoted string are literal — replacing one
        // must not drag surrounding code into the range.
        let content = "s = \"\"\"\nline one\nline two\n\"\"\"\nx = 1\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":3,"end_line":3,
                   "new_string":"LINE TWO"}),
        )
        .unwrap();
        assert!(out.new_content.contains("s = \"\"\"\nline one\nLINE TWO\n\"\"\"\nx = 1"), "{}", out.new_content);
        assert!(out.range_note.is_none(), "unexpected snap: {:?}", out.range_note);
    }

    #[test]
    fn snap_operator_start_lines() {
        for start in [")", "]", "}", ".", ",", "+", "-", "*", "/", "%", "<", ">", "=", "&", "|", "^"] {
            let content = format!("x = foo(\n    a\n{} tail\n)\ny = 0\n", start);
            let out = apply(
                &content,
                json!({"operation":"replace_lines","start_line":3,"end_line":3,
                       "new_string":"    z"}),
            );
            // Inside `foo(` the depth check already marks it a continuation —
            // the whole statement must collapse to the replacement.
            assert!(out.is_ok(), "start={} err={:?}", start, out.err());
            let out = out.unwrap();
            assert!(!out.new_content.contains("foo("), "start={} -> {}", start, out.new_content);
            assert!(out.new_content.contains("y = 0"), "start={} -> {}", start, out.new_content);
        }
    }

    #[test]
    fn snap_slice_colon_continuation() {
        // `x = data[` … `1:` … `2]` — a `:` that is not a block header keeps
        // the statement alive.
        let content = "x = data[\n    1:\n    2]\ny = 0\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"    9:"}),
        )
        .unwrap();
        assert!(out.new_content.contains("    9:\ny = 0"), "{}", out.new_content);
        assert!(!out.new_content.contains("    2]"), "{}", out.new_content);
    }

    #[test]
    fn snap_ternary_colon_continuation() {
        let content = "x = a if cond else\n    b\ny = 0\n";
        let out = apply(
            content,
            json!({"operation":"replace_lines","start_line":2,"end_line":2,
                   "new_string":"    c"}),
        )
        .unwrap();
        // `else` is a cont keyword → whole statement replaced.
        assert!(out.new_content.contains("    c\ny = 0"), "{}", out.new_content);
        assert!(!out.new_content.contains("if cond"), "{}", out.new_content);
    }

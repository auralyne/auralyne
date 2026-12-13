use super::*;

    use std::io::Write;

    fn tmp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("auralyne_doctest_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn make_zip(path: &Path, entries: &[(&str, &str)]) {
        let f = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, content) in entries {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn docx_extracts_paragraph_text() {
        let p = tmp_file("test.docx");
        make_zip(&p, &[(
            "word/document.xml",
            r#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body>
            <w:p><w:r><w:t>Hello docx world</w:t></w:r></w:p>
            <w:p><w:r><w:t>Second &amp; paragraph</w:t></w:r></w:p>
            </w:body></w:document>"#,
        )]);
        let text = extract_document_text(&p).unwrap();
        assert!(text.contains("Hello docx world"), "got: {}", text);
        assert!(text.contains("Second & paragraph"), "got: {}", text);
    }

    #[test]
    fn pptx_extracts_slide_text() {
        let p = tmp_file("test.pptx");
        make_zip(&p, &[
            ("ppt/slides/slide1.xml", r#"<p:sld xmlns:a="a"><a:t>Title slide</a:t></p:sld>"#),
            ("ppt/slides/slide2.xml", r#"<p:sld xmlns:a="a"><a:t>Bullet one</a:t><a:t>Bullet two</a:t></p:sld>"#),
        ]);
        let text = extract_document_text(&p).unwrap();
        assert!(text.contains("Title slide"), "got: {}", text);
        assert!(text.contains("Bullet two"), "got: {}", text);
        assert!(text.contains("Slide 2"), "got: {}", text);
    }

    #[test]
    fn odt_extracts_paragraphs() {
        let p = tmp_file("test.odt");
        make_zip(&p, &[(
            "content.xml",
            r#"<office:document><office:body><office:text>
            <text:h>My Heading</text:h>
            <text:p>LibreOffice paragraph &lt;tag&gt;</text:p>
            </office:text></office:body></office:document>"#,
        )]);
        let text = extract_document_text(&p).unwrap();
        assert!(text.contains("My Heading"), "got: {}", text);
        assert!(text.contains("LibreOffice paragraph <tag>"), "got: {}", text);
    }

    #[test]
    fn epub_extracts_html_content() {
        let p = tmp_file("test.epub");
        make_zip(&p, &[
            ("mimetype", "application/epub+zip"),
            ("OEBPS/ch1.xhtml", r#"<html><body><h1>Chapter One</h1><p>Some &amp; text</p><script>bad()</script></body></html>"#),
            ("OEBPS/ch2.xhtml", r#"<html><body><p>Second chapter</p></body></html>"#),
        ]);
        let text = extract_document_text(&p).unwrap();
        assert!(text.contains("Chapter One"), "got: {}", text);
        assert!(text.contains("Second chapter"), "got: {}", text);
        assert!(!text.contains("bad()"), "script leaked: {}", text);
    }

    #[test]
    fn eml_extracts_headers_and_body() {
        let p = tmp_file("test.eml");
        std::fs::write(
            &p,
            "From: alice@example.com\r\nTo: bob@example.com\r\nSubject: Hello there\r\n\r\nThis is the body.\r\n",
        )
        .unwrap();
        let text = extract_document_text(&p).unwrap();
        assert!(text.contains("Subject: Hello there"), "got: {}", text);
        assert!(text.contains("alice@example.com"), "got: {}", text);
        assert!(text.contains("This is the body."), "got: {}", text);
    }

    #[test]
    fn rtf_strips_control_words() {
        let p = tmp_file("test.rtf");
        std::fs::write(&p, r"{\rtf1\ansi{\fonttbl{\f0 Arial;}}\f0\fs24 Hello \b bold\b0 world\par Next line}").unwrap();
        let text = extract_document_text(&p).unwrap();
        assert!(text.contains("Hello"), "got: {}", text);
        assert!(text.contains("bold"), "got: {}", text);
        assert!(text.contains("world"), "got: {}", text);
        assert!(!text.contains("rtf1"), "control word leaked: {}", text);
    }

    #[test]
    fn sqlite_extracts_schema_and_rows() {
        let p = tmp_file("test.sqlite");
        let conn = rusqlite::Connection::open(&p).unwrap();
        conn.execute("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, age INTEGER)", []).unwrap();
        conn.execute("INSERT INTO users (name, age) VALUES ('Alice', 30), ('Bob', 25)", []).unwrap();
        drop(conn);

        let text = extract_document_text(&p).unwrap();
        assert!(text.contains("Table: users"), "got: {}", text);
        assert!(text.contains("Alice"), "got: {}", text);
        assert!(text.contains("CREATE TABLE"), "got: {}", text);
    }

    #[test]
    fn unsupported_extension_errors() {
        let p = tmp_file("test.xyz");
        std::fs::write(&p, "data").unwrap();
        assert!(extract_document_text(&p).is_err());
    }

    #[test]
    fn extension_detection() {
        assert!(is_document_extension("docx"));
        assert!(is_document_extension("PDF"));
        assert!(is_document_extension("sqlite"));
        assert!(!is_document_extension("rs"));
        assert!(!is_document_extension("png"));
    }

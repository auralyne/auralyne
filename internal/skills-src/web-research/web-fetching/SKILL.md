---
name: Web Fetching
description: Fetch web content effectively: URL selection, extraction quality, JS-heavy pages, and fallback strategies.
version: 1.0.0
author: Auralyne
tags: []
---

# Web Fetching

## Purpose
Extract usable content from URLs — the fetch tool converts pages to
text/markdown; use it well.

## URL selection

### Prefer canonical sources

```
Good: https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html
Bad:  https://blog.example.com/rust-ownership-explained (summary of docs)
```

### GitHub specifics

- Repo file: `https://github.com/user/repo/blob/main/file.rs` → use
  `raw.githubusercontent.com/user/repo/main/file.rs` for clean source.
- Docs sites often have `.md` versions or `/llms.txt` indexes.

### Docs vs marketing pages

- `/docs/`, `/guide/`, `/reference/` → high-value fetches.
- Landing pages → low value; navigate to docs section instead.

## Extraction quality

### What comes back

- HTML → markdown-ish text (nav/boilerplate usually stripped, imperfectly).
- PDFs → extracted text (tables/columns may garble).
- JSON/API endpoints → raw text (fine for inspection).

### Handling truncation

If content ends mid-sentence or says "truncated":
- Fetch a more specific page (section anchor, sub-page).
- For huge docs, fetch the index/TOC first, then targeted pages.
- For PDFs, note that later sections may be missing — say so.

### JS-heavy pages

SPAs (React/Vue apps, some docs) may return near-empty content:
- Try the underlying API/JSON endpoint if visible in page structure.
- Try `?output=1` or print-friendly variants.
- If nothing works, tell the user the page needs a real browser —
  don't invent content.

## Failure handling

| Status | Meaning | Action |
|--------|---------|--------|
| 404 | Not found | Check URL typos, try without params |
| 403 | Forbidden | Bot-blocked or auth-required — report it |
| 429 | Rate limited | Wait, reduce fetch frequency |
| Timeout | Slow/unreachable | Retry once, then report |
| Empty body | JS-rendered or blocked | Try alternate URL/method |

## Verification

After fetching, sanity-check:
- Does the content match the URL's topic?
- Is it the version you need (check for version in title/URL)?
- Does it look complete (ends properly)?

If a page seems wrong for the question, fetch a different source rather
than forcing an answer from irrelevant content.

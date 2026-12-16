---
name: Web Search
description: Search the web effectively: query construction, result evaluation, source credibility, and multi-source verification.
version: 1.0.0
author: Auralyne
tags: []
---

# Web Search

## Purpose
Find relevant, credible sources — search is only as good as the query
and the triage.

## Query construction

### Progressive refinement

```
1. Broad: "tauri v2 security capabilities"
2. If noisy: "tauri v2 capabilities site:v2.tauri.app"
3. If still broad: "tauri v2 capabilities fs scope allowlist"
```

### Operators

- `"exact phrase"` — verbatim match.
- `-term` — exclude (e.g., `rust -tutorial` for reference docs).
- `site:domain.com` — restrict to a domain.
- `filetype:pdf` — PDFs only.
- `before:`/`after:` — date bounds where supported.

### For technical questions

Include: language/framework + version + specific concept + error
symptom. E.g. `"cargo" "cannot find macro" edition 2021`.

## Result evaluation

### Credibility signals

| Signal | Weight |
|--------|--------|
| Official docs / RFC / spec | Highest |
| Project GitHub (issues, discussions) | High for that project |
| Reputable engineering blogs (last 1-2y) | Medium-high |
| Stack Overflow accepted answers | Medium (check date) |
| Random blogs, SEO farms | Low — corroborate |

### Freshness

- Fast-moving tech (frameworks, APIs): prefer <6 months.
- Stable concepts (algorithms, protocols): older authoritative sources fine.
- Always note publication date for version-sensitive claims.

### Red flags

- No author/date, vague claims, "top 10" listicles for factual questions.
- Affiliate/referral-heavy pages.
- Content that contradicts official docs without explanation.

## Multi-source verification

Rules of thumb:

- **Single authoritative source** (official docs): sufficient.
- **Important claims**: 2+ independent sources.
- **Contested/debated**: present multiple viewpoints, note consensus.
- **"Latest version X" questions**: check official release pages
  directly — search snippets lag.

## Synthesis

- Report findings with sources inline.
- Flag uncertainty: "sources disagree" / "couldn't verify".
- Distinguish documentation facts from community opinion.
- For code answers, prefer snippets that compile/run — note version.

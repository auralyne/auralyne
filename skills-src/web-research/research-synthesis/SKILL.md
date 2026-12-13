---
name: Research Synthesis
description: Synthesize research findings: source comparison, claim verification, confidence levels, and structured reporting.
version: 1.0.0
author: Auralyne
tags: []
---

# Research Synthesis

## Purpose
Turn fetched sources into reliable findings — synthesis separates
research from googling.

## Claim verification

For each important claim, track:

```markdown
| Claim | Source 1 | Source 2 | Confidence |
|-------|----------|----------|------------|
| Tauri v2 uses capabilities for permissions | v2.tauri.app docs | Official blog post | High — official |
| "Rust reduces memory bugs 70%" | MSRC blog 2019 | Stack Overflow opinion | Medium — marketing-ish stat |
| Bun is faster than Node | Benchmarks blog | bun.sh benchmarks | Medium — vendor-run |
```

Confidence levels:
- **High**: official docs/spec, multiple independent sources agree.
- **Medium**: reputable secondary sources, plausible but unverified.
- **Low**: single source, anecdotal, vendor claims, outdated.

## Handling disagreements

When sources conflict:

1. Check dates — newer may reflect changed reality.
2. Check versions — v1 vs v2 answers differ legitimately.
3. Check authority — spec > docs > blog > forum.
4. Present both: "Docs say X (v2); older guides say Y (v1)."

Never silently pick one side of a real disagreement.

## Structuring findings

```markdown
## Research: Tauri v2 auto-updater

**Question**: How to configure signed updates?

**Findings**:
1. Updates require a signing keypair (docs, high confidence)
2. `createUpdaterArtifacts` in tauri.conf bundles the updater
   (docs + config reference, high)
3. Endpoint must serve latest.json + artifact (docs, high)
4. Community reports: minisign vs SSH signing both supported
   (GitHub discussions, medium — verify in your version)

**Gaps**: Didn't find official guidance on Windows NSIS + updater
interaction — check GitHub issues.

**Recommendation**: Follow v2 docs signing guide; test updater on
Windows installer specifically.
```

## Anti-patterns

- Citing a source you didn't actually fetch (snippet-only claims
  labeled as read).
- Presenting search-snippet claims as verified.
- Ignping contradictory evidence that doesn't fit the narrative.
- Over-citing: 10 sources for a fact one doc states authoritatively.

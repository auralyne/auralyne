---
name: Documentation Research
description: Analyze documentation: extract key information, identify gaps, compare versions, and assess accuracy.
version: 1.0.0
author: Auralyne
tags: []
---

# Documentation Research

## Purpose
Extract maximum value from technical docs — they're dense, structured,
and written for different audiences.

## Documentation types & purposes

| Type | Audience | Content |
|------|----------|---------|
| README | New users | Quickstart, overview |
| API reference | Developers | Endpoints, params, returns |
| Guides/tutorials | Learners | Step-by-step instructions |
| Concepts | All | Architecture, design decisions |
| Migration guides | Upgraders | Version-to-version changes |
| RFCs/specs | Implementers | Precise technical definitions |

## Reading strategy

### Start with the map
- Table of contents, index, search for your topic.
- README first for orientation, then dive into relevant sections.

### Version awareness
```markdown
## Check before using:
- Which version is this doc for? (v1 vs v2 APIs differ)
- Is this feature stable or beta/experimental?
- What's the deprecation status?
```

### Extract structured information
For each topic, capture:
- **Definition**: what is it?
- **Usage**: how do I use it? (code examples)
- **Constraints**: limitations, requirements, gotchas.
- **Alternatives**: what else could I use?

### Identify gaps
What the doc DOESN'T cover:
- Edge cases and error handling.
- Performance characteristics.
- Integration with other systems.
- Real-world production experience.

## Comparing documentation versions

```bash
# Check changelog/migration guide
git log --oneline v1.0..v2.0 -- docs/
diff -u docs/v1/api.md docs/v2/api.md
```

- New features, breaking changes, deprecated APIs.
- Migration path for existing code.

## Evaluating doc quality

- **Up to date**: matches current version.
- **Complete**: covers common use cases.
- **Accurate**: examples actually work.
- **Clear**: understandable without external context.
- **Honest**: limitations documented, not hidden.

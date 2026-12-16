---
name: Specification Analysis
description: Interpret specifications: requirements extraction, ambiguity identification, feasibility assessment, and gap analysis.
version: 1.0.0
author: Auralyne
tags: []
---

# Specification Analysis

## Purpose
Turn specifications into actionable understanding — specs are written by
humans and contain ambiguity.

## Specification types

- **Requirements docs**: what the system must do.
- **API specs**: OpenAPI, protobuf, GraphQL schemas.
- **Protocol specs**: RFCs, standards.
- **Design docs**: architecture proposals, ADRs.

## Analysis process

### 1. Extract requirements
```markdown
## From spec: Skills Catalog

**Functional requirements**:
- FR-1: Fetch catalog from GitHub releases
- FR-2: Display skills with logos
- FR-3: Install on user request

**Non-functional**:
- NFR-1: Sync completes <10s
- NFR-2: Works offline with cache
- NFR-3: SHA-256 verification mandatory
```

### 2. Identify ambiguities

Weak spec language:
- "fast" → what's the actual requirement? (<100ms? <1s?)
- "user-friendly" → measurable criteria?
- "secure" → which threats? (injection? auth? encryption?)
- "many" / "few" / "recent" → specific numbers?

For each ambiguity: document interpretation AND flag for clarification.

### 3. Gap analysis

```markdown
## Spec gaps identified
- No error handling spec for network failures
- No spec for concurrent installs
- No spec for partial download recovery
- No spec for catalog format versioning
```

Gaps = questions to ask BEFORE implementation, not after.

### 4. Feasibility check

For each requirement:
- Technically possible with our stack?
- Within time/budget constraints?
- Dependencies available?

### 5. Dependency analysis

```
FR-3 (install) depends on:
  - FR-1 (fetch) must complete first
  - FR-2 (display) for user confirmation
  - External: GitHub API availability
```

## Spec review checklist

- [ ] All requirements testable (can we verify "done"?)
- [ ] No contradictions between sections.
- [ ] Terminology consistent throughout.
- [ ] Edge cases addressed or flagged.
- [ ] Assumptions documented explicitly.
- [ ] Out-of-scope clearly stated.

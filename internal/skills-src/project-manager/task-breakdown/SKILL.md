---
name: Task Breakdown
description: Break objectives into actionable tasks: granularity, dependencies, ownership, and verification criteria.
version: 1.0.0
author: Auralyne
tags: []
---

# Task Breakdown

## Purpose
Transform objectives into executable work units — clear enough that anyone
can pick one up and complete it.

## Breakdown rules

A good task is:
- **Small**: 2-5 days max (1 day ideal).
- **Independent**: minimal dependencies on unfinished work.
- **Verifiable**: completion is objectively checkable.
- **Owned**: one person accountable.

## Bad vs. good tasks

```markdown
# Bad — too big, vague
"Build the skills catalog system"

# Good — small, verifiable
"Implement skills_catalog_status command returning catalog metadata"
- Files: src/skills/catalog.rs
- Done when: returns {version, count, last_sync} + tests pass
```

## Breakdown technique

1. Start with deliverable: "Working catalog UI"
2. Ask: what must exist before this works?
   - Fetch catalog data
   - Parse descriptors
   - Render list
   - Handle loading/error states
   - Install button
3. Each answer → task or sub-deliverable → recurse until 1-5 days.

## Task card format

```markdown
## Task: Catalog sync caching
**Owner**: @dev
**Estimate**: 2d
**Depends on**: Catalog fetch API
**Done when**:
- [ ] Cache writes atomically (staging → swap)
- [ ] Cache TTL respected
- [ ] Tests cover stale-cache scenario
**Notes**: Reuse marketplace/catalog.rs patterns
```

## Common breakdown failures

- **Horizontal slicing**: "all backend, then all frontend" — prefer vertical
  slices delivering end-to-end value early.
- **Missing integration tasks**: tasks that only work together get forgotten.
- **No testing/verification tasks**: "done" includes tests, docs, review.
- **Breakdown by component not by outcome**: organize around user-visible
  deliverables.

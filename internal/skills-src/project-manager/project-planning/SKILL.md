---
name: Project Planning
description: Plan projects: scope definition, work breakdown, timelines, resource allocation, and success criteria.
version: 1.0.0
author: Auralyne
tags: []
---

# Project Planning

## Purpose
Create a plan that survives contact with reality — structured enough to
guide, flexible enough to adapt.

## Planning sequence

### 1. Scope definition
```markdown
## In scope
- Skills catalog: fetch, browse, install
- 50 official skills with sub-skills
- GitHub release distribution

## Out of scope
- User-created skills sharing
- Skill marketplace payments
- Mobile app
```

Explicit out-of-scope prevents the #1 project killer: scope creep.

### 2. Work breakdown
Decompose to 2-5 day tasks. Rule: if you can't estimate it, it's too big.

### 3. Dependency mapping
```
A (API design) ──→ B (backend) ──→ D (integration)
              └──→ C (frontend) ──┘
Critical path: A → B → D = 10 days minimum
```

### 4. Timeline
- Task durations + dependencies → critical path.
- Add buffer 15-25% for unknowns.
- Milestones at natural checkpoints.

### 5. Resources
- Who does what, when available.
- Skill requirements vs. team capabilities.
- External dependencies with owners.

## Success criteria

Define BEFORE starting — "done" must be objective:

```markdown
## Success criteria
- [ ] 50 skills installable from catalog
- [ ] Install <30s on typical connection
- [ ] Works offline after initial sync
- [ ] Zero data loss on update
- [ ] Documentation complete
```

## Planning anti-patterns

- Planning in detail too early — replan as you learn.
- No buffer anywhere — plans without slack break on first surprise.
- Planning the work but not the risks.
- Detailed Gantt charts nobody updates — living documents, not artifacts.

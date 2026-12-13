---
name: Milestone Tracking
description: Define and track milestones: measurable checkpoints, go/no-go criteria, and progress reporting.
version: 1.0.0
author: Auralyne
tags: []
---

# Milestone Tracking

## Purpose
Milestones are decision points — moments to assess progress and decide
continue/pivot/stop.

## Milestone design

```markdown
## M2: Frontend Complete — 2026-12-20

**Deliverable**: Catalog UI functional with real data

**Acceptance criteria**:
- [ ] Skill list renders with logos
- [ ] Search filters correctly
- [ ] Install button triggers download
- [ ] Update badge shows for newer versions
- [ ] Works offline with cached catalog

**Dependencies**: M1 backend complete
**Go/No-Go**: If <80% criteria met, slip 1 week not "push through"
```

## Tracking methods

### Burndown
Tasks remaining over time — flat line = stalled, steep = good pace.

### Milestone dashboard
```
M1 Backend ████████████ 100% ✅ (on time)
M2 Frontend ████████░░░░  70% 🟡 (2d behind)
M3 Release  ░░░░░░░░░░░░   0% ⚪ (at risk)
```

### Earned value
% complete weighted by task size — catches "90% done" lies early.

## Go/No-Go decisions

At each milestone ask:
- Did we meet acceptance criteria?
- Are remaining risks acceptable?
- Is the timeline still realistic?
- Should scope change to hit the date?

Document the decision and rationale — future you will wonder why.

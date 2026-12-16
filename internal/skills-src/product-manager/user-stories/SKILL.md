---
name: User Stories
description: Write effective user stories: format, acceptance criteria, story mapping, and splitting large stories.
version: 1.0.0
author: Auralyne
tags: []
---

# User Stories

## Purpose
Stories capture user need in negotiable form — they're starting points for
conversation, not frozen specs.

## The canonical format

```markdown
## US-XX: [Short title]

**As a** [user role]
**I want** [capability]
**So that** [benefit/outcome]

**Acceptance criteria**:
- [ ] Given [context], when [action], then [outcome]
- [ ] Edge case: [specific scenario]

**Notes**: technical constraints, design links, dependencies
**Size**: S/M/L estimate
```

### Example

```markdown
## US-42: Install skill from catalog

**As a** Auralyne user
**I want** to install a skill from the official catalog
**So that** I can extend my assistant without manual file handling

**Acceptance criteria**:
- [ ] Given catalog is synced, when I click Install, then skill downloads,
      verifies, and appears in my skills list
- [ ] Given download fails, when error occurs, then I see a clear message
      and can retry
- [ ] Given skill already installed, when I view it, then I see version
      and Update button if newer exists
```

## Writing good stories

- **User-centric**: "As a user" not "As a developer."
- **Independent**: ideally shippable alone (INVEST criteria).
- **Vertical slice**: user-visible value, not "create DB table" layer tasks.
- **Right-sized**: fits in one sprint; split if larger.

## Story splitting techniques

Large story → smaller by:
- **Workflow steps**: search → preview → install → verify.
- **Business rules**: happy path first, edge cases as separate stories.
- **Data variations**: by skill type, by source.
- **Platform**: rarely — prefer cross-platform stories.

## Story mapping

```
Backbone: Browse catalog → View skill → Install → Use skill
         ├─ Search ──┤
         ├─ Filter ───┤  (release 1: basic map)
         ├─ Details ──┤
         └─ Updates ──┘  (release 2: depth)
```

Map tells the narrative; cut horizontal slices = MVP releases.

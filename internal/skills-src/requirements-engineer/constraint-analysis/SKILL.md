---
name: Constraint Analysis
description: Identify and analyze constraints: technical, business, regulatory, and resource limitations that shape solutions.
version: 1.0.0
author: Auralyne
tags: []
---

# Constraint Analysis

## Purpose
Identify constraints early — they shape what's possible and guide design
decisions.

## Constraint types

### Technical constraints
- Platform limitations (OS, browser, hardware).
- Technology stack requirements.
- Performance requirements.
- Integration requirements.
- Security requirements.

### Business constraints
- Budget limitations.
- Timeline requirements.
- Resource availability.
- Market requirements.
- Competitive constraints.

### Regulatory constraints
- Legal requirements (GDPR, HIPAA, etc.).
- Industry standards (PCI DSS, SOC 2).
- Accessibility requirements (WCAG).
- Data residency requirements.

### Resource constraints
- Team size and skills.
- Time available.
- Budget available.
- Infrastructure available.

## Constraint analysis process

### 1. Identify constraints
```markdown
## Constraints identified for Skills Catalog

### Technical
- Must work on Windows and Linux
- Must use existing Tauri framework
- Must use SQLite database
- Must not require new MCP servers

### Business
- Must be free for users
- Must work offline
- Must integrate with existing UI

### Regulatory
- Must not collect user data
- Must respect privacy

### Resource
- 2 developers, 4 weeks
- Existing infrastructure only
```

### 2. Analyze impact
For each constraint, ask:
- How does this limit solutions?
- What alternatives does it rule out?
- Is it negotiable?
- What's the cost of violating it?

### 3. Prioritize constraints
- **Hard constraints**: cannot be violated (legal, technical).
- **Soft constraints**: can be negotiated (timeline, budget).
- **Preferences**: nice to have but not required.

### 4. Design within constraints
Constraints often lead to creative solutions:
- "No server" → local-first architecture.
- "Must work offline" → caching strategy.
- "Limited budget" → open source tools.

## Constraint trade-offs

```markdown
## Trade-off analysis

### Constraint: Must work offline
**Impact**: Requires local caching, sync strategy
**Alternatives ruled out**: Real-time collaboration, cloud-only features
**Solution**: Cache catalog locally, sync when online
```

## Anti-patterns

- Ignoring constraints until late.
- Treating soft constraints as hard.
- Not documenting constraint rationale.
- Violating constraints without approval.

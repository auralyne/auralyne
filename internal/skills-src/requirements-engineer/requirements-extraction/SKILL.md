---
name: Requirements Extraction
description: Extract requirements from stakeholders: interviews, documentation analysis, observation, and gap identification.
version: 1.0.0
author: Auralyne
tags: []
---

# Requirements Extraction

## Purpose
Gather requirements from stakeholders — the source of truth for what
to build.

## Extraction techniques

### Stakeholder interviews
```markdown
## Interview questions

### For users:
- What problem are you trying to solve?
- How do you currently solve it?
- What's frustrating about current solution?
- What would ideal solution look like?
- What constraints do you have?

### For customers:
- Why did you choose this product?
- What features do you use most?
- What features do you wish existed?
- What would make you switch to competitor?

### For developers:
- What technical constraints exist?
- What integration points are needed?
- What performance requirements matter?
- What maintenance concerns exist?
```

### Documentation analysis
- Read existing docs, specs, designs.
- Identify implicit requirements.
- Note assumptions and constraints.

### Observation
- Watch users interact with current system.
- Identify pain points and workarounds.
- Note unspoken needs.

### Workshops
- Bring stakeholders together.
- Facilitate requirement discussions.
- Resolve conflicts collaboratively.

## Extraction challenges

### Stakeholders don't know what they want
- They know problems, not solutions.
- Focus on "why" not "what."
- Use prototyping to elicit requirements.

### Conflicting requirements
- Different stakeholders want different things.
- Prioritize based on business value.
- Document trade-offs.

### Implicit requirements
- Assumptions not stated explicitly.
- Industry standards taken for granted.
- Regulatory requirements overlooked.

## Gap analysis

```markdown
## Requirements gaps identified
- No requirement for offline functionality
- No requirement for concurrent users
- No requirement for data export
- Missing error handling requirements
```

Gaps = questions to ask before implementation.

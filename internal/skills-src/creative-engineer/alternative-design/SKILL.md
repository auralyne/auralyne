---
name: Alternative Design
description: Design alternative solutions: generate multiple approaches, compare trade-offs, and choose based on criteria.
version: 1.0.0
author: Auralyne
tags: []
---

# Alternative Design

## Purpose
Explore multiple solutions before choosing — first solution is rarely best.

## Why alternatives matter

- First solution is often obvious, not optimal.
- Different solutions have different trade-offs.
- Constraints may favor unexpected approaches.
- Comparison reveals hidden assumptions.

## Generating alternatives

### Start with baseline
Document current/obvious approach:
```markdown
## Baseline: Skill distribution via GitHub releases
- Simple, free
- Manual update checking
- No CDN, slower downloads
```

### Generate alternatives
Ask: "What if we..."
- What if we used a different hosting?
- What if we changed the architecture?
- What if we combined approaches?
- What if we eliminated a component?

### Example alternatives
```markdown
## Alternative A: Custom distribution server
- Full control over delivery
- Requires infrastructure
- Higher cost, more maintenance

## Alternative B: P2P distribution
- Decentralized, no server costs
- Complex implementation
- Slow initial download

## Alternative C: Hybrid (releases + CDN)
- Fast downloads via CDN
- Still uses GitHub releases
- More complex setup

## Alternative D: Package manager approach
- Version management built-in
- Users need package manager
- Less control over UX
```

## Comparing alternatives

```markdown
## Comparison matrix

| Criterion | Weight | Baseline | Alt A | Alt B | Alt C |
|-----------|--------|----------|-------|-------|-------|
| Effectiveness | 30% | 7 | 9 | 6 | 8 |
| Effort | 25% | 9 | 4 | 2 | 6 |
| Cost | 20% | 9 | 5 | 7 | 7 |
| Maintainability | 15% | 8 | 5 | 4 | 7 |
| Risk | 10% | 8 | 6 | 3 | 7 |
| **Weighted** | | **8.2** | **6.0** | **4.4** | **7.1** |
```

## Choosing based on criteria

- **Effectiveness**: does it solve the problem?
- **Effort**: implementation cost.
- **Risk**: what could go wrong?
- **Maintainability**: future changes easy?
- **Cost**: total cost of ownership.

## Documenting decisions

```markdown
## Decision: Skill distribution approach

**Chosen**: Baseline (GitHub releases) + CDN for media
**Rejected**: Custom server (too much effort), P2P (too complex),
Package manager (poor UX)

**Rationale**: Baseline is simple and sufficient for current scale.
CDN addition solves download speed without major complexity.

**Trade-offs**: Accept slower initial setup for lower maintenance.
Revisit if catalog grows >1000 skills or download complaints increase.
```

## Anti-patterns

- Only considering one solution.
- Choosing based on preference, not criteria.
- Not documenting rejected alternatives.
- Ignoring constraints ("ideal" solution that can't be implemented).
- No revisit triggers (when to reconsider decision).

---
name: Solution Comparison
description: Compare solutions systematically: weighted criteria, trade-off analysis, and decision documentation.
version: 1.0.0
author: Auralyne
tags: []
---

# Solution Comparison

## Purpose
Choose between alternatives objectively — document why, not just what.

## Comparison framework

### Define criteria first
Agree on evaluation dimensions BEFORE seeing solutions — prevents
post-hoc rationalization.

```markdown
## Evaluation criteria for sync fix
1. Effectiveness (40%): does it actually fix the problem?
2. Effort (25%): implementation + testing time
3. Risk (20%): chance of introducing new bugs
4. Maintainability (15%): future changes easy?
```

### Score options

| Criterion | Weight | Option A: Cache | Option B: Parallel | Option C: CDN |
|-----------|--------|-----------------|--------------------|----------------|
| Effectiveness | 40% | 8 | 9 | 6 |
| Effort | 25% | 9 | 6 | 3 |
| Risk | 20% | 8 | 7 | 5 |
| Maintainability | 15% | 7 | 8 | 6 |
| **Weighted** | | **8.05** | **7.75** | **5.2** |
```

### Sensitivity analysis
Would the decision change if weights shifted? If Option A wins at 40/25/20/15
but loses at 30/30/20/20 — the decision is fragile, discuss honestly.

## Trade-off documentation

```markdown
## Decision: Implement caching for catalog sync

**Chosen**: Option A (local cache with TTL)
**Rejected**: Option B (parallel downloads) — higher complexity for marginal
gain; Option C (CDN) — overkill for desktop app.

**Trade-offs accepted**:
- Stale data possible (mitigated by TTL + manual refresh)
- Cache invalidation complexity (mitigated by version-keyed cache)

**Revisit if**: sync time still >10s after caching, or catalog >500 entries.
```

## Anti-patterns

- Comparing on criteria that favor your preferred option.
- Ignoring "do nothing" as an option — sometimes it's correct.
- No decision record — same debate happens twice.
- Perfectionism: good-enough reversible decision beats endless analysis.

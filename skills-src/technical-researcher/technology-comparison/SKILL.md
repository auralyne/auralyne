---
name: Technology Comparison
description: Compare technologies systematically: feature matrices, benchmarks, ecosystem analysis, and decision frameworks.
version: 1.0.0
author: Auralyne
tags: []
---

# Technology Comparison

## Purpose
Choose between technical options objectively — the comparison is only as
good as the criteria.

## Comparison framework

### Define criteria FIRST
Before looking at options, agree on what matters:

```markdown
## Criteria for choosing state management
1. Learning curve for team (weight: 25%)
2. Performance at our scale (weight: 20%)
3. Ecosystem/tooling support (weight: 20%)
4. Migration cost from current (weight: 15%)
5. Long-term maintainability (weight: 20%)
```

### Gather data per criterion

| Criterion | Zustand | Redux Toolkit | Jotai |
|-----------|---------|---------------|-------|
| Learning curve | Simple hooks API | More boilerplate | Atomic model, novel |
| Performance | Minimal re-renders | Optimized selectors | Fine-grained |
| Ecosystem | Growing | Mature, Redux DevTools | Smaller |
| Migration cost | Low | Medium | Medium |
| Maintainability | Simple | Explicit patterns | Can get complex |

### Score and weight
```
Zustand: (5×0.25) + (4×0.20) + (3×0.20) + (4×0.15) + (4×0.20) = 4.05
Redux:   (3×0.25) + (5×0.20) + (5×0.20) + (3×0.15) + (5×0.20) = 4.10
Jotai:   (3×0.25) + (5×0.20) + (2×0.20) + (3×0.15) + (3×0.20) = 3.20
```

Close scores → discuss trade-offs, don't just pick the number.

## Comparison sources

- **Official benchmarks**: verify methodology, check if applicable.
- **Production case studies**: companies at YOUR scale, not FAANG.
- **Community sentiment**: GitHub issues, Discord, Stack Overflow trends.
- **Your team's experience**: prior knowledge reduces risk.

## Avoiding comparison traps

- **Feature checklist thinking**: more features ≠ better fit.
- **Benchmark worship**: microbenchmarks ≠ your workload.
- **Hype cycles**: new ≠ better; battle-tested matters.
- **Ignoring switching costs**: migration effort is real.

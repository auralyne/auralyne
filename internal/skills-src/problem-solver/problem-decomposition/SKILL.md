---
name: Problem Decomposition
description: Break complex problems into solvable parts: hierarchical breakdown, dependency mapping, and prioritization.
version: 1.0.0
author: Auralyne
tags: []
---

# Problem Decomposition

## Purpose
Complex problems paralyze — decomposition makes them tractable.

## Decomposition techniques

### Top-down (goal → tasks)
```
Goal: Reduce catalog sync time from 30s to 5s
├── Measure current bottleneck (2h)
│   ├── Profile download phase
│   ├── Profile parse phase
│   └── Profile cache phase
├── Fix identified bottleneck (varies)
└── Verify improvement (1h)
```

### Bottom-up (constraints → solution)
List all constraints first, then find solutions satisfying all:
- Must work offline.
- Must verify sha256.
- Must handle sub-skills.
- Must be atomic.

### MECE breakdown
Mutually Exclusive, Collectively Exhaustive — every part once, nothing
missing:

```
Sync pipeline stages:
[Fetch] → [Parse] → [Verify] → [Cache] → [Install]
```

## Dependency mapping

```
Task A ──→ Task C
Task B ──→ Task C
Task C ──→ Task D
Critical path: longest chain = A→C→D or B→C→D
```

Solve dependencies first — they're blockers for everything downstream.

## Prioritization within decomposition

- **Impact × effort**: quick wins first for momentum.
- **Risk reduction**: tackle highest-risk unknowns early.
- **Dependency order**: unblock the most downstream work.

## When decomposition fails

- Problem is actually a single indivisible issue (rare).
- Sub-problems have hidden couplings — solve together or redesign.
- Decomposition itself reveals the problem was mis-stated — iterate.

---
name: Branching Strategy
description: Design and implement branching models: trunk-based, GitHub Flow, Git Flow for different team sizes.
version: 1.0.0
author: Auralyne
tags: []
---

# Branching Strategy

## Purpose
Choose a branching model that matches team size and release cadence —
complexity is a cost, simplicity is a feature.

## Trunk-based development

```
main ──●──●──●──●──●──●──●──●──●──●
        \   / \   /
         feature branches (short-lived, <1 day)
```

- **When**: solo devs, small teams, continuous deployment.
- **Rules**: commit to main daily, feature flags for incomplete work,
  branches live hours not days.
- **Pros**: simplest, fastest integration, no merge hell.
- **Cons**: requires discipline, feature flags add complexity.

## GitHub Flow

```
main ──●─────────●─────────●
        \       / \       /
         PR    PR   PR
      feature branches (<1 week)
```

- **When**: 2-10 devs, continuous deployment, no scheduled releases.
- **Rules**: main always deployable, PRs required, branches <1 week.
- **Pros**: simple, reviewable, deployable main.
- **Cons**: no release branches — harder for scheduled releases.

## Git Flow

```
main ──●─────────────●─────────● (releases)
        \           /
         develop ──●──●──●──●──● (integration)
              \   / \   / 
               feature branches
```

- **When**: scheduled releases, multiple versions in production, QA gates.
- **Rules**: develop for integration, release branches for stabilization,
  hotfix branches from main.
- **Pros**: supports complex release trains, clear separation.
- **Cons**: complex, merge overhead, requires discipline.

## Choosing your strategy

| Factor | Trunk-based | GitHub Flow | Git Flow |
|--------|-------------|-------------|----------|
| Team size | 1-3 | 2-10 | 10+ |
| Release cadence | Continuous | Continuous | Scheduled |
| Versions in prod | 1 | 1 | Multiple |
| Complexity tolerance | Low | Low | Medium |

## Anti-patterns

- **Long-lived branches**: >2 weeks = merge hell, rebase frequently.
- **Branch per feature forever**: branches should be short-lived.
- **No main protection**: direct pushes bypass review.
- **Complex strategy for simple needs**: Git Flow for a solo project is
  overkill.

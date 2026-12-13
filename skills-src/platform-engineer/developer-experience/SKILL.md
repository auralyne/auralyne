---
name: Developer Experience
description: Improve developer experience: fast feedback loops, good tooling, documentation, and cognitive load reduction.
version: 1.0.0
author: Auralyne
tags: []
---

# Developer Experience

## Purpose
Developer time is the scarcest resource — every minute lost to tooling,
builds, or confusion is multiplied across the team.

## DX metrics

| Metric | Target | Why |
|--------|--------|-----|
| Build time | <2min incremental | Fast feedback loop |
| Test suite | <5min | Run constantly |
| Local setup | <30min | Onboarding velocity |
| Deploy time | <10min | Fast iteration |
| Time to first commit | <1 day | New hire productivity |

## Fast feedback loops

- **Local dev = production-like**: devcontainers, docker-compose for deps.
- **Pre-commit hooks**: lint+format fast checks (<5s).
- **CI parallelization**: tests sharded, cached dependencies.
- **Remote build cache**: sccache/mold for Rust/C++.
- **Preview environments**: every PR gets a deployable URL.

## Cognitive load reduction

- **Convention over configuration**: defaults that work.
- **One way to do things**: multiple ways = decision fatigue + inconsistency.
- **Error messages that teach**: "X failed because Y; fix with Z" not
  "Error 500".
- **Docs at point of need**: README per directory, not one giant wiki.
- **Searchable knowledge**: ADRs, runbooks, postmortems indexed and tagged.

## Onboarding experience

```
Day 1: repo cloned, app running locally, first test passing
Day 2: first PR merged to staging
Week 1: own feature deployed to prod with mentor
```

Measure time-to-first-deploy for new hires — it's the best DX metric.

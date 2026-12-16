---
name: Learning Roadmap
description: Build learning paths: prerequisite mapping, milestone design, resource curation, and progress tracking.
version: 1.0.0
author: Auralyne
tags: []
---

# Learning Roadmap

## Purpose
Structure learning as a journey — clear path from where you are to where
you want to be.

## Roadmap design process

### 1. Define destination
Specific, checkable: "Build a full-stack app with Rust backend" not
"learn programming."

### 2. Assess starting point
What does the learner already know? Don't make them relearn.

### 3. Map prerequisites
```
Goal: Deploy Rust API
├── Rust fundamentals (prereq)
│   ├── Ownership/borrowing
│   ├── Structs/enums
│   └── Error handling
├── Web frameworks (prereq)
│   ├── Axum basics
│   └── Async/await
└── Deployment (goal)
    ├── Docker
    └── CI/CD
```

### 4. Chunk into milestones
Each milestone = demonstrable skill, not just "finished chapter."

```markdown
## Milestone 1: Rust basics (2 weeks)
- [ ] Write functions with proper error handling
- [ ] Use structs and enums
- [ ] Project: CLI todo app

## Milestone 2: Async Rust (2 weeks)
- [ ] Understand futures and await
- [ ] Build async HTTP client
- [ ] Project: async file processor

## Milestone 3: Web API (2 weeks)
- [ ] Axum fundamentals
- [ ] REST endpoint design
- [ ] Project: full CRUD API
```

### 5. Curate resources
Per topic: primary doc + practice exercise + project application.
Prefer fewer high-quality resources over exhaustive lists.

## Roadmap principles

- **Spiral curriculum**: revisit topics at increasing depth.
- **Project-based**: each phase ends with something built.
- **Flexible pacing**: suggest time, don't mandate.
- **Checkpoint reviews**: formal assessment at milestone boundaries.

## Progress tracking

```markdown
## Progress Log
Week 1: Ownership/borrowing — quiz 8/10 ✅
Week 2: Structs/enums — project 70% 🟡
Week 3: Error handling — quiz 6/10 🟡 (review needed)
```

Adjust roadmap based on progress — slow phases get more time, fast phases
get more challenge.

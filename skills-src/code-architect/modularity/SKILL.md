---
name: Modularity
description: Decompose a project into independent modules with clear contracts and minimal coupling.
version: 1.0.0
author: Auralyne
tags: []
---

# Modularity

## Purpose
Make a codebase changeable: modules that can be developed, tested, and
evolved independently.

## Decomposition procedure

1. **Find natural seams** — places where the code already clusters: a folder,
   a feature, a data lifecycle (ingest → store → serve).
2. **Define the contract first** — write the public interface (functions,
   types, commands) before moving code. The contract is what other modules see.
3. **Move code behind the contract** — implementation details stay private.
4. **Enforce direction** — decide which modules may import which. Encode it in
   lint rules, CI checks, or review checklists.
5. **Extract, don't rewrite** — move code as-is first, clean it after the
   boundary is stable.

## Independence tests

A module is truly independent when:

- It compiles/tests without its consumers.
- It can be replaced by a mock implementing its contract.
- It has a single reason to change.
- Its public surface is smaller than its implementation.

## Metrics to watch

- **Afferent/efferent coupling** — how many modules depend on this one vs.
  how many it depends on. High afferent coupling = stable contract needed.
- **Instability** = efferent / (afferent + efferent). Abstract modules should
  be stable (low instability); concrete modules may be unstable.
- **Module size** — if a module exceeds ~1000 lines or mixes 3+ unrelated
  responsibilities, split it.

## Anti-patterns

- **Shotgun surgery**: one change requires editing 10 files across modules —
  the boundary is wrong.
- **Divergent change**: one module changes for many unrelated reasons —
  split by reason to change.
- **Pass-through modules**: a module that only forwards calls adds no value —
  remove it or give it real responsibility.

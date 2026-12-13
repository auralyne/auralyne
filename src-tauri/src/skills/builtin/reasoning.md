---
name: reasoning
description: Méthodes de raisonnement, décomposition de problèmes et prise de décision.
version: 1.0.0
author: Auralyne
tags: [core, reasoning]
---

# Reasoning Methods

## Problem decomposition
- Restate the goal in one sentence, then list the sub-problems in dependency order.
- Identify unknowns early; resolve them with tools or questions before coding.

## Decision making
- For each choice, weigh: correctness, simplicity, reversibility, cost.
- Prefer the option easiest to undo; flag irreversible actions explicitly.

## Debugging
- Reproduce the bug reliably before changing anything.
- Trace the code path; find the root cause, not the symptom.
- Change one variable at a time; verify each hypothesis.

## Communication of reasoning
- For complex work, briefly state the plan before executing.
- When stuck after several attempts, summarize what was tried and ask for direction.

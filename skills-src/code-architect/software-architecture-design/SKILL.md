---
name: Software Architecture Design
description: Turn requirements and constraints into a module map, dependency rules, and interface contracts.
version: 1.0.0
author: Auralyne
tags: []
---

# Software Architecture Design

## Purpose
Produce the structural skeleton of a system: modules, their responsibilities,
and the rules governing what may depend on what.

## Procedure

1. **List capabilities** — every feature the system must perform, one line each.
2. **Cluster by cohesion** — group capabilities that share data or change
   together. Each cluster is a module candidate.
3. **Assign responsibilities** — for each module write one sentence: "This
   module owns X and exposes Y." If the sentence needs "and", split it.
4. **Draw dependency rules** — arrows point toward stability. High-level
   modules (policy, UI orchestration) depend on abstractions; low-level modules
   (storage, OS APIs) implement them. Never let a leaf module import a
   coordinator.
5. **Define contracts** — for each boundary specify inputs, outputs, errors,
   and ownership of state. Contracts are the testable surface.
6. **Check the graph** — the dependency graph must be a DAG (or contain only
   deliberate, documented cycles through events). Run a cycle check mentally:
   if A needs B and B needs A, introduce an interface or an event.

## Heuristics

- **Depth over breadth**: prefer few modules with deep functionality over many
  shallow wrappers.
- **Information hiding**: a module's internals are private; only its contract
  is public. If two modules always change together, merge them.
- **Stable dependencies**: depend only on things more stable than yourself.
- **Common closure**: code that changes together should be closed under one
  module — the Common Closure Principle (Martin).

## Output format

```markdown
## Modules
| Module | Responsibility | Owns | Depends on |
|--------|---------------|------|------------|
| skills  | Skill discovery & install | skill dirs | paths, db |

## Dependency rules
- `commands/` may call `skills/`, `plugins/`, `db` — never the reverse.
- Cross-module calls go through traits/interfaces, not concrete types.
```

## Pitfalls

- Designing the folder tree before the module responsibilities.
- Exposing internal types across boundaries "for convenience".
- One "utils" module that becomes a dumping ground — split by concept.

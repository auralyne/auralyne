---
name: Design Patterns
description: Select and apply proven design patterns where they solve a real problem, and avoid pattern misuse.
version: 1.0.0
author: Auralyne
tags: []
---

# Design Patterns

## Purpose
Use patterns as a shared vocabulary for recurring problems — and reject them
when the problem is not actually recurring.

## Selection procedure

1. **Name the problem precisely** — "I need to notify N subscribers without
   coupling them to the source" is a problem; "I want a pattern" is not.
2. **Match problem → pattern** using the catalog below.
3. **Check the cost** — every pattern adds indirection. State what the pattern
   buys and what it costs in this codebase.
4. **Prefer the simplest adequate pattern** — a function beats a Strategy
   object when there is only one algorithm.

## Pattern catalog (high-frequency)

| Pattern | Problem it solves | Cost | When NOT to use |
|---------|-------------------|------|-----------------|
| Repository | Decouple domain from storage | Extra layer | Single SQL query, no swapping |
| Strategy | Swap algorithms at runtime | Indirection | Fixed algorithm |
| Observer/Event bus | Fan-out notifications | Hidden coupling, ordering issues | 1:1 relationships |
| Factory | Centralize object construction | Boilerplate | `new` is already clear |
| Adapter | Bridge incompatible interfaces | Wrapper code | Interfaces already match |
| State | Behavior changes with internal state | Class explosion | 2 states → if/else is fine |
| Builder | Construct complex objects stepwise | Verbose | Constructor with 2-3 params |
| Singleton | One shared instance | Global state, testability | Anything testable — prefer DI |

## Rules

- Patterns solve structure problems, not performance problems.
- Document each pattern's intent in one comment or ADR line.
- If a pattern needs a diagram to be understood, it is probably wrong here.
- Refactor toward patterns when duplication appears — not before.

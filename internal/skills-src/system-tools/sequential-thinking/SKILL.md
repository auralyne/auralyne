---
name: Sequential Thinking
description: Apply structured reasoning: multi-step analysis, hypothesis branching, revision, and convergent conclusions.
version: 1.0.0
author: Auralyne
tags: []
---

# Sequential Thinking

## Purpose
Externalize multi-step reasoning — each thought builds on the last,
branches are explicit, conclusions are earned.

## When to use

- Architecture/design decisions with real trade-offs.
- Debugging where multiple hypotheses compete.
- Planning decompositions (task breakdown, dependency mapping).
- Any "let me think through this carefully" request.

Skip it for: factual lookups, simple edits, questions answerable
directly.

## Thought structure

Each thought should contain:

- **content**: the idea, finding, or decision.
- **basis**: what it rests on (prior thought #, file evidence, assumption).

```markdown
Thought 1: Catalog needs versioning → basis: catalog.rs already
           versions models the same way
Thought 2: Reuse content_sync for release discovery → basis: T1 +
           marketplace/catalog.rs pattern
Thought 3: BUT skills need sub-skill nesting → basis: skills/import.rs
           scan_finds_main_and_subskills
Thought 4: Zip must be rooted at <id>/ → basis: T3 + import.rs logic
Thought 5 (revision of 2): Adjust — index asset + per-skill zips,
           not a single bundle → basis: T4
```

## Branching & revising

- Branch when two hypotheses deserve parallel exploration.
- Mark abandoned branches with why ("ruled out: requires new MCP").
- Use `isRevision` + `revisesThought` when new evidence changes an
  earlier conclusion — don't silently overwrite.

## Convergence

End with a synthesis thought that states:

- The decision/conclusion.
- The key trade-offs accepted.
- What would change the decision (revisit triggers).

## Anti-patterns

- Thinking without evidence — gather file/code facts first, then think.
- Circular reasoning — if thought N restates thought 2, you're looping.
- Premature conclusion — keep branching until alternatives are exhausted
  or clearly inferior.
- Using it as a log — thoughts should progress, not narrate.

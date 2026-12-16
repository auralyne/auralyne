---
name: Feasibility Assessment
description: Assess technical feasibility: proof of concepts, risk analysis, resource requirements, and go/no-go recommendations.
version: 1.0.0
author: Auralyne
tags: []
---

# Feasibility Assessment

## Purpose
Determine if a project CAN be done — before committing resources.

## Feasibility dimensions

### Technical feasibility
- Does the technology exist and work?
- Have others done something similar?
- Proof of concept needed?

### Resource feasibility
- Skills available or learnable in timeframe?
- Time/budget sufficient?
- Dependencies (APIs, licenses, hardware) obtainable?

### Integration feasibility
- Fits existing architecture?
- Conflicts with current systems?
- Migration path exists?

### Risk feasibility
- What could go wrong?
- Are risks manageable?
- Worst case acceptable?

## Assessment framework

```markdown
## Feasibility: Real-time Collaborative Editing

### Technical
- CRDTs (Yjs, Automerge) proven at scale ✅
- Conflict resolution edge cases documented ⚠️
- Integration with file-watching model: needs architecture change ❌

### Resource
- 2 engineers × 6 weeks estimated
- CRDT expertise: none on team — 2-week learning curve

### Integration
- Current architecture assumes single-user files
- Would need major refactor of sync layer

### Risk
- CRDT complexity: high
- Edge cases (simultaneous edits, offline sync): medium
- Rollback: difficult once data format changes

### Verdict: CONDITIONAL GO
Proceed only if: architecture refactor approved, CRDT spike successful,
dedicated 2-engineer team allocated for 8 weeks.
```

## Proof of concept (PoC)

When feasibility is uncertain, build the riskiest part first:

- Time-box: 1-2 weeks max.
- Success criteria defined BEFORE starting.
- Throwaway code — PoC proves possibility, not production quality.
- Document findings: what worked, what didn't, estimated effort.

## Go/No-Go criteria

```markdown
## Go if:
- PoC demonstrates core functionality works
- Estimated effort < X person-months
- Risks have mitigations
- Business case justifies cost

## No-Go if:
- Technical blockers unresolved after PoC
- Effort estimate exceeds budget by >50%
- Unacceptable risks (data loss, security)
- Better alternatives exist
```

## Anti-patterns

- Assessing feasibility after committing (sunk cost fallacy).
- Ignoring integration complexity ("the tech works" ≠ "it fits our system").
- No PoC for high-risk components.
- Optimistic estimates without uncertainty ranges.

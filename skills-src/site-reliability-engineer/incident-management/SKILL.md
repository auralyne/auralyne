---
name: Incident Management
description: Manage incidents: severity classification, roles, comms, mitigation, and blameless postmortems.
version: 1.0.0
author: Auralyne
tags: []
---

# Incident Management

## Purpose
Respond to outages effectively — restore service fast, learn systematically.

## Detection & declaration

- Automated alerts fire → on-call triages within 5 min.
- Declare incident EARLY — false alarms cheaper than slow response.
- Severity assigned by IC based on user/business impact, not technical
  complexity.

## Roles (keep them separate!)

```
Incident Commander — decides, delegates, owns timeline
    ├── Ops/Tech lead — executes mitigation
    ├── Comms lead — stakeholder updates every 30min
    └── Scribe — logs timeline, decisions, actions
```

One person CAN hold multiple roles in small incidents — but never let the
person debugging also run comms.

## Mitigation-first playbook

```
1. Acknowledge & declare (IC)
2. Mitigate: rollback / failover / scale / shed load (ops lead)
3. Verify mitigation worked (metrics green)
4. THEN diagnose root cause calmly
5. Communicate throughout
```

Rollback is a mitigation, not a failure — speed beats perfection in SEV1/2.

## Communication templates

**Internal (every 30min during SEV1/2):**
```
[SEV2] API elevated errors — 14:30 UTC
Status: Mitigating — rolled back deploy v2.3.1
Impact: ~5% requests failing
Next update: 15:00 UTC
IC: @name
```

**External (status page):** impact, status, next update time. Never speculate
on root cause publicly before confirmed.

## Postmortem structure

```markdown
# Postmortem: <incident title> — <date>

**Severity**: SEV2 | **Duration**: 47min | **Impact**: ~12k failed requests

## Summary
One paragraph: what happened, customer impact.

## Timeline
14:02 Deploy v2.3.1 to prod
14:15 Error rate alert fires
14:18 IC declares SEV2, begins rollback
14:31 Rollback complete, errors subsiding
14:49 Confirmed resolved, monitoring

## Root cause
N+1 query introduced in PR #412 — unbounded connections exhausted pool.

## What went well / poorly
## Action items (each: owner + due date)
```

Publish within 48h while memory is fresh. Track action items to completion —
postmortems without follow-through are theater.

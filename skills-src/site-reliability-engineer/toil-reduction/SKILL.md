---
name: Toil Reduction
description: Reduce operational toil: identify manual work, automate runbooks, and reclaim engineering time.
version: 1.0.0
author: Auralyne
tags: []
---

# Toil Reduction

## Purpose
Toil is the enemy of SRE productivity — manual, repetitive, automatable
work that scales linearly with systems. Target: <50% of time on toil.

## Toil definition checklist

Work is toil if ALL of these:
- Manual (human required)
- Repetitive (same steps every time)
- Automatable (a machine could do it)
- Tactical (no enduring value)
- Scales linearly (doubles with systems)

## Toil inventory

Track for 2 weeks — categorize every task:

| Task | Frequency | Duration | Automatable? | Priority |
|------|-----------|----------|--------------|----------|
| Manual cert renewal | Monthly | 30min | Yes | High |
| Log investigation | Daily | 1h | Partially | Medium |
| Deploy verification | Every deploy | 15min | Yes | High |
| Onboarding new service | Quarterly | 4h | Partially | Low |

## Automation candidates (ranked by ROI)

1. **Highest frequency × longest duration** first.
2. **Runbook → script**: documented manual steps become code.
3. **Alert → auto-remediation**: known issues get automatic fixes.
4. **Self-service**: give developers tools instead of filing tickets.

## Self-healing patterns

```yaml
# Auto-remediation example
alert: DiskSpaceLow
remediation:
  - action: cleanup_old_logs
    condition: disk_usage > 85%
  - action: page_oncall
    condition: disk_usage > 95% after cleanup
```

## Measuring success

- Toil hours/week trending down.
- MTTR improving (automation fixes faster than humans).
- Engineer satisfaction — toil is a leading burnout indicator.

## Cultural aspect

Toil reduction is a FEATURE of the job, not extra work — budget 20% of SRE
time for automation explicitly. Teams that only fight fires never escape.

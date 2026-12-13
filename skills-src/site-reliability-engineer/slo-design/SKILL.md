---
name: Slo Design
description: Design SLOs: SLIs, error budgets, alerting thresholds, and SLO-driven development practices.
version: 1.0.0
author: Auralyne
tags: []
---

# SLO Design

## Purpose
Define measurable reliability targets that drive engineering decisions.

## SLI design

Good SLIs measure the user experience:

```yaml
# Availability
- good: requests with status < 500
- valid: all requests

# Latency
- good: requests completing < 300ms
- valid: all requests

# Freshness (data pipelines)
- good: datasets updated within SLA window
- valid: all datasets

# Correctness (batch jobs)
- good: outputs matching validation rules
- valid: all outputs
```

Avoid SLIs that measure internals (CPU%, queue depth) — those are causes,
not user impact.

## SLO setting

1. **Ask**: what reliability do users actually need? (99% may suffice for
   internal tools; payments need 99.99%)
2. **Check history**: 30-day baseline — set SLO slightly above current
   performance initially.
3. **Iterate**: tighten SLOs as reliability improves — ratchet, don't leap.

## Error budget policy

```markdown
## Error Budget Policy
- Budget remaining > 50%: normal feature velocity
- 20-50%: reliability work prioritized alongside features
- <20%: feature freeze except reliability-critical
- Exhausted: all hands on reliability until recovered
```

## Alerting from SLOs

- **Burn rate alerts**: fast burn (>14.4x budget rate) pages immediately;
  slow burn (>6x for 6h) warns during hours.
- Avoid raw threshold alerts on SLIs — they ignore SLO context.

## SLO review cadence

- Monthly: review SLO attainment, adjust targets.
- Quarterly: validate SLIs still measure what matters.
- Annually: align SLOs with business contracts (SLAs).

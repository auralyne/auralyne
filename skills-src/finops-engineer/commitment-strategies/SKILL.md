---
name: Commitment Strategies
description: Optimize with commitments: reserved instances, savings plans, spot instances, and coverage analysis.
version: 1.0.0
author: Auralyne
tags: []
---

# Commitment Strategies

## Purpose
Trade flexibility for discount — commitments save 20-72% on steady-state
spend, but lock you in.

## Discount types comparison

| Type | Discount | Flexibility | Best for |
|------|----------|-------------|----------|
| On-demand | 0% | Full | Variable/spiky |
| Reserved (1yr) | ~40% | Medium | Steady baseline |
| Reserved (3yr) | ~60% | Low | Very stable |
| Savings Plans (1yr) | ~40% | High (auto-applies) | Mixed workloads |
| Savings Plans (3yr) | ~66% | Medium | Stable compute |
| Spot | ~90% | None (reclaimable) | Fault-tolerant batch |

## Coverage analysis

```
Step 1: Determine steady-state baseline
  → Look at 30-90 day minimum daily spend per service family

Step 2: Commit to baseline only
  → Never commit to peak — peaks are variable by definition

Step 3: Leave variable on on-demand/spot
  → Autoscaling headroom stays flexible
```

Rule of thumb: commit ~70-80% of baseline usage, leave 20-30% flexible.

## Spot instances strategy

- **Fault-tolerant workloads only**: batch jobs, CI runners, stateless
  workers, ML training.
- **Never**: databases, stateful services, single-replica critical paths.
- Diversify across instance types/AZs — spot pools deplete unevenly.
- Handle interruption: checkpoint work, retry on new instance.

## Renewal management

- Track commitment expiry dates — 60/30/7 day alerts.
- Evaluate before renewal: workload still steady? Still same provider?
- Stagger commitments (don't renew everything same month).
- Consider convertible RIs — exchange for different instance families.

## Anti-patterns

- Committing before rightsizing (paying discount on waste).
- All-or-nothing commitments — stagger coverage.
- Ignoring spot for appropriate workloads — leaving 90% savings on table.
- No renewal calendar — surprise on-demand billing at expiry.

---
name: Capacity Planning
description: Plan capacity: load forecasting, scaling strategies, resource quotas, and cost-aware provisioning.
version: 1.0.0
author: Auralyne
tags: []
---

# Capacity Planning

## Purpose
Ensure resources exist before demand arrives — reactive scaling means users
experience the outage first.

## Forecasting inputs

- Historical usage (requests/sec, storage growth, data volume).
- Business pipeline (launches, marketing campaigns, seasonal patterns).
- Growth rate (week-over-week trend).

## Planning horizons

| Horizon | Question | Method |
|---------|----------|--------|
| Real-time | Scale now? | Autoscaling metrics |
| Weekly | Provision for launch? | Manual review |
| Quarterly | Infrastructure purchases? | Capacity model |
| Annual | Architecture changes? | Strategic planning |

## Capacity model

```
Required capacity = baseline + (growth_rate × horizon) + headroom(30%)

Example:
- Current: 1000 req/s avg, 3000 peak
- Growth: 15%/month
- 3-month peak: 3000 × 1.15³ ≈ 4550 → provision for ~6000 (30% headroom)
```

## Scaling strategies

### Horizontal (preferred)
- Stateless services scale by adding instances.
- Database read replicas for read-heavy loads.
- Sharding/partitioning when single-node limits hit.

### Vertical (sometimes necessary)
- Bigger instances for memory/CPU-bound workloads.
- Limited ceiling — plan migration to horizontal before hitting it.

### Scheduled scaling
- Scale UP before known peaks (business hours, campaigns).
- Scale DOWN after — don't pay for idle capacity.

## Resource quotas & limits

- Per-service quotas prevent one tenant/team exhausting shared resources.
- Queue depth limits apply backpressure.
- Alert at 70% utilization — before saturation, not after.

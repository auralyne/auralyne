---
name: High Availability
description: Design for availability: redundancy patterns, failover, disaster recovery, and RTO/RPO targets.
version: 1.0.0
author: Auralyne
tags: []
---

# High Availability

## Purpose
Keep systems running through failures — availability is engineered, not
hoped for.

## Availability math

| Target | Downtime/year | Downtime/month |
|--------|---------------|----------------|
| 99% | 3.65 days | 7.3 hours |
| 99.9% | 8.76 hours | 43.8 minutes |
| 99.95% | 4.38 hours | 21.9 minutes |
| 99.99% | 52.6 minutes | 4.4 minutes |

Each 9 costs roughly 10x more — justify the tier with business impact.

## Redundancy patterns

### Active-passive (failover)
```
Active (serving) ←heartbeat→ Passive (standby, syncs data)
On failure: DNS/health-check flips traffic to passive
RTO: minutes (automated) | RPO: seconds-minutes (replication lag)
```

### Active-active
Both serve traffic; load balancer distributes. Higher cost, lower RTO,
better utilization.

### Multi-AZ (baseline)
```hcl
# Minimum production: spread across 3 AZs
autoscaling_group = {
  min_size = 3   # one per AZ
  desired    = 6
  max_size   = 12
}
database = { multi_az = true }
```

### Multi-region (DR)
Active-passive across regions for catastrophic failure. Expensive —
only for true disaster recovery, not routine HA.

## Failure mode analysis

For each component ask:
- What if this AZ dies? → multi-AZ.
- What if this service dies? → health checks + failover.
- What if data corrupts? → point-in-time recovery, backups.
- What if region dies? → multi-region (if justified).
- What if we deploy a bad release? → canary + rollback.

## Disaster recovery metrics

- **RTO** (Recovery Time Objective): max acceptable downtime.
- **RPO** (Recovery Point Objective): max acceptable data loss.

| Tier | RTO | RPO | Cost |
|------|-----|-----|------|
| Backup & restore | Hours-days | 24h | $ |
| Pilot light | ~1h | minutes | $$ |
| Warm standby | ~15min | seconds | $$$ |
| Multi-site active-active | ~0 | ~0 | $$$$ |

## Testing

- **GameDays**: quarterly chaos exercises — kill AZs, fail services.
- **Failover drills**: actually trigger failovers, measure real RTO.
- Untested failover = no failover.

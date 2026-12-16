---
name: Waste Elimination
description: Find and eliminate cloud waste: idle resources, orphaned assets, oversized storage, and zombie infrastructure.
version: 1.0.0
author: Auralyne
tags: []
---

# Waste Elimination

## Purpose
Cloud waste is everywhere — industry average 30-45% of spend is wasted.

## Waste categories

### Idle compute
- Instances at <5% CPU for 14+ days.
- Dev/staging running nights/weekends.
- Orphaned instances (no owner, no tags).

Detection: cost explorer + utilization metrics joined by instance ID.

### Orphaned resources
- EBS volumes detached from instances.
- Elastic IPs not associated.
- Old snapshots beyond retention policy.
- Load balancers with zero healthy targets.
- NAT gateways in unused VPCs.

### Storage waste
- S3 objects never accessed (access logs analysis).
- Wrong storage class (standard for archive data).
- Duplicate backups across regions without need.
- Uncompressed data.

### Network waste
- Cross-AZ traffic that could be same-AZ.
- Data transfer to internet that could use CDN/cache.
- Unused VPC endpoints or NAT gateways.

## Zombie resource detection

```sql
-- Resources with no recent activity
SELECT resource_id, last_activity, monthly_cost
FROM cost_and_usage
WHERE last_activity < NOW() - INTERVAL '30 days'
  AND monthly_cost > 10
ORDER BY monthly_cost DESC
```

## Scheduled shutdowns

```bash
# Dev environment: stop at 8pm, start at 8am weekdays
aws ce ... # or EventBridge + Lambda
# Savings: ~65% of dev compute cost
```

## Automation

- Monthly waste report auto-generated and distributed to owners.
- Auto-remediation for clear cases (delete unattached volumes >30d old).
- Quarantine before delete: tag `pending-deletion`, 7-day grace period.

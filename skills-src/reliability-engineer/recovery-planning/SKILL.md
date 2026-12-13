---
name: Recovery Planning
description: Plan recovery: RTO/RPO targets, backup strategies, disaster recovery procedures, and testing.
version: 1.0.0
author: Auralyne
tags: []
---

# Recovery Planning

## Purpose
Plan for recovery from failures — be ready before disaster strikes.

## Recovery objectives

### Recovery Time Objective (RTO)
Maximum acceptable downtime.
```markdown
## RTO examples
- Critical system: 1 hour
- Important system: 4 hours
- Non-critical system: 24 hours
```

### Recovery Point Objective (RPO)
Maximum acceptable data loss.
```markdown
## RPO examples
- Financial data: 0 (no data loss)
- User data: 1 hour
- Analytics data: 24 hours
```

## Recovery strategies

### Backup & restore
```markdown
## Backup strategy
- Frequency: Daily
- Retention: 30 days
- Storage: Off-site, encrypted
- Testing: Monthly restore test

## Restore procedure
1. Identify failure time
2. Select backup point
3. Restore data
4. Verify integrity
5. Resume operations
```

### Pilot light
```markdown
## Pilot light strategy
- Minimal infrastructure always running
- Scale up on failure
- RTO: ~1 hour
- RPO: Minutes (replication lag)
```

### Warm standby
```markdown
## Warm standby strategy
- Scaled-down version running
- Scale up on failure
- RTO: ~15 minutes
- RPO: Seconds (near real-time replication)
```

### Multi-site active-active
```markdown
## Active-active strategy
- Multiple sites serving traffic
- Automatic failover
- RTO: ~0 (no downtime)
- RPO: ~0 (no data loss)
- Cost: Very high
```

## Disaster recovery procedures

### Database recovery
```markdown
## Database failure recovery

1. **Detect**: Monitoring alert
2. **Assess**: Determine scope and impact
3. **Failover**: Switch to replica
4. **Verify**: Check data integrity
5. **Investigate**: Find root cause
6. **Restore**: Fix primary system
7. **Failback**: Switch back to primary
8. **Review**: Post-incident analysis
```

### Application recovery
```markdown
## Application failure recovery

1. **Detect**: Health check failure
2. **Restart**: Automatic restart or manual
3. **Verify**: Check health endpoint
4. **Investigate**: Check logs, metrics
5. **Fix**: Resolve root cause
6. **Deploy**: Deploy fix
7. **Monitor**: Watch for recurrence
```

## Testing recovery

### Regular drills
- Quarterly disaster recovery drills.
- Test backup restoration.
- Test failover procedures.
- Measure actual RTO/RPO.

### Chaos engineering
- Intentionally inject failures.
- Verify system recovers.
- Identify weaknesses.

## Recovery checklist

- [ ] RTO/RPO defined for each system.
- [ ] Backup strategy implemented.
- [ ] Recovery procedures documented.
- [ ] Recovery tested regularly.
- [ ] Team trained on procedures.
- [ ] Monitoring and alerting in place.

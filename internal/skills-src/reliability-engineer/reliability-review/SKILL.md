---
name: Reliability Review
description: Review system reliability: architecture assessment, single points of failure, and robustness evaluation.
version: 1.0.0
author: Auralyne
tags: []
---

# Reliability Review

## Purpose
Assess system reliability — identify weaknesses before they cause
failures.

## Review process

### 1. Architecture review
```markdown
## Architecture review checklist
- [ ] Single points of failure identified
- [ ] Redundancy in place for critical components
- [ ] Failover mechanisms tested
- [ ] Circuit breakers implemented
- [ ] Timeouts configured
- [ ] Retry logic with backoff
- [ ] Graceful degradation implemented
- [ ] Monitoring and alerting comprehensive
```

### 2. Dependency review
```markdown
## Dependency review
For each dependency:
- What happens if it fails?
- Is there a fallback?
- Is failure detected quickly?
- Is recovery automatic?
- What's the blast radius?
```

### 3. Failure mode analysis
For each component:
- How can it fail?
- What's the impact?
- How likely is it?
- How quickly can we detect it?
- How quickly can we recover?

### 4. Testing review
```markdown
## Testing review
- [ ] Failure scenarios tested
- [ ] Chaos engineering performed
- [ ] Disaster recovery drills conducted
- [ ] Backup restoration tested
- [ ] Failover procedures tested
```

## Single points of failure (SPOF)

### Identify SPOFs
```markdown
## Potential SPOFs
- Single database instance
- Single load balancer
- Single region deployment
- Single DNS provider
- Single CDN provider
- Single authentication provider
```

### Mitigate SPOFs
- Database: replicas, clustering.
- Load balancer: multiple instances.
- Region: multi-region deployment.
- DNS: multiple providers.
- CDN: multiple providers.
- Auth: multiple providers or fallback.

## Robustness evaluation

### Error handling
```python
# Good: comprehensive error handling
try:
    result = risky_operation()
except SpecificError as e:
    log.error(f"Specific error: {e}")
    handle_specific_error()
except Exception as e:
    log.error(f"Unexpected error: {e}")
    handle_unexpected_error()
finally:
    cleanup()
```

### Resource management
```python
# Good: proper resource cleanup
with open('file.txt') as f:
    data = f.read()
# File automatically closed

# Bad: resource leak
f = open('file.txt')
data = f.read()
# File never closed!
```

### Input validation
```python
# Good: validate all inputs
def process_user_input(data):
    if not isinstance(data, dict):
        raise ValueError("Data must be a dictionary")
    if 'required_field' not in data:
        raise ValueError("Missing required field")
    # Process validated data
```

## Reliability metrics

### Availability
```
Availability = (Total time - Downtime) / Total time
```

### MTBF (Mean Time Between Failures)
Average time between failures.

### MTTR (Mean Time To Recovery)
Average time to recover from failure.

### Error budget
```
Error budget = 1 - SLO
```

## Review findings

```markdown
## Reliability review findings

### Critical issues
1. Single database instance (SPOF)
2. No circuit breakers on external APIs
3. No timeout on database queries

### High priority
1. Insufficient monitoring coverage
2. No disaster recovery drills
3. Backup restoration not tested

### Medium priority
1. Error handling could be improved
2. Resource management needs review
3. Input validation incomplete

### Recommendations
1. Implement database replicas (P0)
2. Add circuit breakers (P0)
3. Add timeouts (P1)
4. Improve monitoring (P1)
5. Conduct DR drills (P2)
```

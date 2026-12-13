---
name: Fault Tolerance
description: Design fault-tolerant systems: redundancy, failover, circuit breakers, retries, and graceful degradation.
version: 1.0.0
author: Auralyne
tags: []
---

# Fault Tolerance

## Purpose
Design systems that continue working when components fail — fault
tolerance is about graceful degradation.

## Fault tolerance patterns

### Redundancy
```python
# N+1 redundancy
replicas = [primary, backup1, backup2]

# If primary fails, backup takes over
try:
    result = primary.call()
except PrimaryError:
    result = backup1.call()
```

### Failover
```python
# Automatic failover
class FailoverService:
    def __init__(self, primary, backup):
        self.primary = primary
        self.backup = backup
        self.primary_healthy = True

    def call(self):
        if self.primary_healthy:
            try:
                return self.primary.call()
            except PrimaryError:
                self.primary_healthy = False
                log.warning("Primary failed, switching to backup")

        return self.backup.call()
```

### Circuit breaker
```python
class CircuitBreaker:
    def __init__(self, failure_threshold=5, recovery_timeout=60):
        self.failures = 0
        self.state = "closed"  # closed, open, half-open
        self.failure_threshold = failure_threshold
        self.recovery_timeout = recovery_timeout
        self.last_failure_time = None

    def call(self, func):
        if self.state == "open":
            if time.time() - self.last_failure_time > self.recovery_timeout:
                self.state = "half-open"
            else:
                raise CircuitOpenError("Circuit is open")

        try:
            result = func()
            self.on_success()
            return result
        except Exception as e:
            self.on_failure()
            raise

    def on_success(self):
        self.failures = 0
        self.state = "closed"

    def on_failure(self):
        self.failures += 1
        self.last_failure_time = time.time()
        if self.failures >= self.failure_threshold:
            self.state = "open"
```

### Retry with backoff
```python
import time
import random

def retry_with_backoff(func, max_retries=3, base_delay=1):
    for attempt in range(max_retries):
        try:
            return func()
        except TransientError as e:
            if attempt == max_retries - 1:
                raise

            # Exponential backoff with jitter
            delay = base_delay * (2 ** attempt)
            jitter = random.uniform(0, delay * 0.1)
            time.sleep(delay + jitter)
```

### Timeout
```python
import signal

def timeout_handler(signum, frame):
    raise TimeoutError("Operation timed out")

signal.signal(signal.SIGALRM, timeout_handler)
signal.alarm(30)  # 30 second timeout

try:
    result = slow_operation()
finally:
    signal.alarm(0)  # Cancel timeout
```

## Graceful degradation

### Degrade functionality
```python
# If recommendation service fails, show popular items instead
try:
    recommendations = get_recommendations(user_id)
except RecommendationError:
    log.warning("Recommendation service failed, using popular items")
    recommendations = get_popular_items()
```

### Degrade performance
```python
# If database is slow, use cache
try:
    result = database.query(sql, timeout=1.0)
except TimeoutError:
    result = cache.get(key)
```

### Degrade features
```python
# Disable non-critical features when system is overloaded
if system_load > 0.8:
    disable_analytics()
    disable_recommendations()
    # Core functionality still works
```

## Fault tolerance checklist

- [ ] Identify single points of failure.
- [ ] Implement redundancy for critical components.
- [ ] Add timeouts to all external calls.
- [ ] Implement retry with backoff for transient failures.
- [ ] Add circuit breakers for cascading failure prevention.
- [ ] Implement graceful degradation.
- [ ] Test failure scenarios regularly.
- [ ] Monitor and alert on failures.

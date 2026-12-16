---
name: Fallback Strategies
description: Design degradation paths: model failover, cached responses, graceful degradation, and circuit breakers.
version: 1.0.0
author: Auralyne
tags: []
---

# Fallback Strategies

## Purpose
AI features will fail — providers have outages, rate limits, cost spikes.
Design what happens when they do.

## Fallback ladder

```
1. Primary model (best quality)
2. Secondary provider/model (comparable quality)
3. Cheaper/faster model (acceptable quality)
4. Cached response (stale but instant)
5. Deterministic/template answer (no AI)
6. Honest failure message + human escalation
```

Each level trades quality for availability — decide the trade-off per feature.

## Circuit breaker

```python
class CircuitBreaker:
    def __init__(self, failure_threshold=5, recovery_timeout=60):
        self.failures = 0
        self.state = "closed"  # closed | open | half-open
        self.last_failure = None

    async def call(self, fn):
        if self.state == "open":
            if time.time() - self.last_failure > self.recovery_timeout:
                self.state = "half-open"
            else:
                raise CircuitOpenError()
        try:
            result = await fn()
            if self.state == "half-open":
                self.state = "closed"
                self.failures = 0
            return result
        except Exception:
            self.failures += 1
            self.last_failure = time.time()
            if self.failures >= self.failure_threshold:
                self.state = "open"
            raise
```

## Graceful degradation per feature

| Feature | Full | Degraded | Minimal |
|---------|------|----------|---------|
| Chat | LLM answer | Shorter answer, smaller model | Template + search results |
| Summarization | Full doc summary | First-N-chars extractive | "Document attached, see preview" |
| Classification | LLM labels | Heuristic rules | Manual review queue |
| Code gen | Full implementation | Skeleton + comments | Error: try again later |

## Cached responses

- Semantic cache: embed query, return cached answer if similarity > 0.95.
- TTL by content type: FAQs stable (days), news answers short (hours).
- Invalidate on knowledge updates (product docs change → bust cache).

## Communicating degradation

Users should know when they got a degraded answer:
- Subtle indicator ("quick answer" badge).
- Never silently serve stale/wrong content as if it were fresh.

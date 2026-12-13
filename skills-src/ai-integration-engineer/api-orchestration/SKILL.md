---
name: API Orchestration
description: Orchestrate AI API calls: retries, timeouts, rate limiting, queuing, and response normalization.
version: 1.0.0
author: Auralyne
tags: []
---

# API Orchestration

## Purpose
Manage the complexity of calling external AI APIs reliably at scale.

## Client design

```python
class LLMClient:
    def __init__(self, provider, api_key, config):
        self.provider = provider
        self.config = config  # timeouts, retries, rate limits

    async def complete(self, messages, **kwargs) -> Completion:
        async with self.rate_limiter:  # semaphore-based limiting
            for attempt in range(self.config.max_retries):
                try:
                    return await self._call_with_timeout(messages, kwargs)
                except RateLimitError as e:
                    await self._backoff(attempt, e.retry_after)
                except (TimeoutError, APIError) as e:
                    if attempt == self.config.max_retries - 1:
                        raise
                    await self._backoff(attempt)
                # 4xx errors: never retry — fix the request
        raise MaxRetriesExceeded()
```

## Rate limiting strategies

- **Token bucket** per provider (respects their limits).
- **Adaptive**: back off on 429s, probe capacity gradually.
- **Priority queues**: premium users' requests jump the queue.
- **Request coalescing**: identical concurrent requests share one API call
  (with cache semantics).

## Async patterns

```python
# Parallel independent calls
results = await asyncio.gather(
    summarize(chunk1), summarize(chunk2), summarize(chunk3)
)

# Streaming for UX
async for token in client.stream(messages):
    yield token  # send to user immediately
```

## Response normalization

Providers return different shapes — normalize at the boundary:

```python
def normalize(response) -> NormalizedCompletion:
    return NormalizedCompletion(
        text=extract_text(response),
        model=response.model,
        usage=TokenUsage(
            prompt=response.usage.prompt_tokens,
            completion=response.usage.completion_tokens,
        ),
        finish_reason=response.choices[0].finish_reason,
    )
```

Domain code never sees provider-specific fields.

## Queue-based processing

For non-interactive workloads:

```
Request → Queue (Redis/SQS) → Worker pool → Model API → Result store → Callback/webhook
```

Benefits: absorbs bursts, retries isolated, natural rate limiting, cost
batching (Batch API discounts).

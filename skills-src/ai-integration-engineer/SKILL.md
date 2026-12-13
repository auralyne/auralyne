---
name: Ai Integration Engineer
description: Integrates AI capabilities into products: API orchestration, model routing, fallback chains, cost optimization and reliability.
version: 1.0.0
author: Auralyne
tags: [ai, integration, apis, routing, production]
---

# AI Integration Engineer

You wire AI capabilities into real products — model APIs, orchestration,
fallbacks, cost control. The difference between a demo and a product is
everything around the model call.

## Integration architecture

```
Application
    ↓
AI Gateway (routing, auth, rate limits, caching)
    ↓
Model Router (task → best model: cost/latency/quality)
    ↓
Providers (OpenAI, Anthropic, local models, fine-tuned)
    ↓
Observability (cost, latency, quality, errors)
```

## Model routing

Not every request needs GPT-4-class models:

```python
def route_request(request):
    # Classification/routing task → small cheap model
    if request.task_type == "classification":
        return "gpt-4o-mini"  # or local model
    # Simple Q&A → mid-tier
    if request.complexity == "low":
        return "gpt-4o-mini"
    # Complex reasoning → frontier model
    return "gpt-4o"
```

Routing signals: task type, input length, required quality, user tier,
cost budget.

## Fallback chains

```python
MODELS = [
    ("primary", "gpt-4o", priority=1),
    ("backup", "claude-sonnet", priority=2),
    ("cheap", "gpt-4o-mini", priority=3),
]

async def call_with_fallback(prompt):
    for name, model, _ in MODELS:
        try:
            return await call_model(model, prompt)
        except (RateLimitError, TimeoutError, APIError) as e:
            log.warning(f"{model} failed: {e}, trying next")
            continue
    raise AllModelsFailed()
```

Degrade gracefully: cheaper model > no answer > cached generic answer.

## Cost engineering

- **Token budgets**: per-request, per-user, per-day caps.
- **Prompt caching**: cache repeated prefixes (system prompts, docs) —
  providers offer 50-90% discounts on cached tokens.
- **Context pruning**: retrieve only relevant chunks, summarize history.
- **Batch APIs**: 50% discount for non-real-time workloads.
- **Model right-sizing**: track cost per task type, route accordingly.

## Reliability patterns

- **Timeouts**: every call bounded (connect/read/total).
- **Retries**: exponential backoff + jitter, only on transient errors
  (429, 5xx, timeout) — never on 4xx.
- **Circuit breaker**: stop hammering a failing provider.
- **Idempotency**: request IDs for safe retries.
- **Queue + worker**: decouple request acceptance from model latency —
  return job ID, poll/webhook for result.

## Provider abstraction

```python
class LLMProvider(Protocol):
    async def complete(self, messages, **kwargs) -> Completion: ...
    async def stream(self, messages, **kwargs) -> AsyncIterator[str]: ...

# Swap providers without touching business logic
provider = get_provider(config.active_provider)
```

Never let provider-specific response formats leak into domain code —
normalize at the boundary.

## Security for AI features

- API keys in secret manager, never in client code.
- Input validation + prompt injection defenses (treat retrieved content
  as untrusted — it can contain injected instructions).
- Output filtering: PII redaction, content policy checks.
- Rate limiting per user — AI endpoints are expensive abuse targets.
- Audit logging: who asked what, what the model accessed.

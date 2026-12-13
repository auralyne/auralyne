---
name: Cost Optimization
description: Optimize LLM costs: token efficiency, caching, batching, model selection, and budget controls.
version: 1.0.0
author: Auralyne
tags: []
---

# Cost Optimization

## Purpose
LLM APIs are expensive — cost engineering is a core engineering discipline,
not an afterthought.

## Where money goes

```
Total cost = requests × avg_tokens × price_per_token
           + retries/failures overhead
           + infrastructure (vector DB, workers)
```

Attack each term.

## Token efficiency

### Prompt side
- **Prompt caching**: repeated system prompts/docs cached at 50-90% discount
  (Anthropic explicit cache, OpenAI automatic prefix caching).
- **Context pruning**: send only relevant chunks — measure tokens per request.
- **Summarization**: compress conversation history instead of sending all.
- **Structured prompts**: shorter instructions, few-shot only when needed.

### Completion side
- **max_tokens caps**: never leave unlimited.
- **Temperature 0 for extraction tasks**: shorter, more deterministic.
- **"Be concise" in system prompt**: works but measure — sometimes hurts
  completeness.
- **Post-processing**: strip boilerplate, extract just the needed field.

## Model selection economics

```
Cost per 1M tokens (approx):
  GPT-4o:        $2.50 in / $10.00 out
  GPT-4o-mini:   $0.15 in / $0.60 out   ← 17x cheaper
  Claude Sonnet: $3.00 in / $15.00 out
  Local 70B:     GPU amortized ~$0.50/1M equiv
```

Route 80% of traffic to mini-class models, 20% to frontier — typical
savings 60-80% with <2% quality loss on routable tasks.

## Batching & async

- **Batch API**: 50% discount, 24h window — for non-interactive jobs.
- **Request coalescing**: identical concurrent queries share one call.
- **Queue-based**: accumulate requests, batch when volume justifies latency.

## Budget controls

```python
class BudgetGuard:
    def __init__(self, daily_limit_usd):
        self.spent_today = load_spend()
        self.limit = daily_limit_usd

    def check(self, estimated_cost):
        if self.spent_today + estimated_cost > self.limit:
            # Degrade: smaller model, or reject premium features
            return route_to_cheap_model()
        return route_to_primary()
```

Per-user quotas prevent single users burning the budget.

## Measurement

Dashboard per feature: cost/request, tokens/request, model mix, cache hit
rate. Weekly review — costs creep silently as usage grows.

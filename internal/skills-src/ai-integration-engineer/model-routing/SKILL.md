---
name: Model Routing
description: Route requests to optimal models: cost/latency/quality trade-offs, fallback chains, and provider abstraction.
version: 1.0.0
author: Auralyne
tags: []
---

# Model Routing

## Purpose
Send each request to the cheapest model that meets its quality bar —
routing is the biggest cost lever in LLM systems.

## Routing dimensions

| Dimension | Options |
|-----------|---------|
| Task type | classification, extraction, reasoning, creative, code |
| Complexity | simple lookup → multi-step reasoning |
| Latency need | real-time chat vs. async batch |
| Quality need | internal tool vs. customer-facing |
| Cost budget | user tier, remaining quota |
| Context size | fits small context window vs. needs large |

## Routing strategies

### Rule-based (start here)
```python
def route(request):
    if request.needs_json and len(request.input) < 2000:
        return "gpt-4o-mini"
    if request.task == "reasoning":
        return "claude-opus"
    return "gpt-4o"
```

### Model-based router
Train a small classifier on (input → best model) labels from eval results.
A fine-tuned mini model or even logistic regression on embeddings works.

### Cascades
Try cheap model first; escalate if confidence low:

```python
response = cheap_model.complete(prompt)
if response.confidence < THRESHOLD or not validate(response):
    response = strong_model.complete(prompt)
```

### Ensemble
For high-stakes: query 2-3 models, judge/select best answer. Expensive —
reserve for critical paths.

## Fallback design

```python
FALLBACK_CHAIN = [
    {"provider": "openai", "model": "gpt-4o"},
    {"provider": "anthropic", "model": "claude-sonnet-4"},
    {"provider": "local", "model": "llama-3.3-70b"},  # last resort
]
```

Order by: quality → cost → latency. Log which tier served each request —
track fallback rate as a reliability metric.

## Measurement

- Cost per 1k requests by task type.
- Quality regression when downgrading models (eval suite per tier).
- Fallback rate — high means primary provider is flaky.

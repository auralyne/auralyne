---
name: LLM Evaluation
description: Evaluate LLM systems: golden datasets, LLM-as-judge, deterministic checks, and regression testing.
version: 1.0.0
author: Auralyne
tags: []
---

# LLM Evaluation

## Purpose
Measure LLM system quality systematically — vibes don't scale.

## Eval dataset construction

- **Source real traffic**: sample production inputs (with PII handling).
- **Cover failure modes**: edge cases, adversarial inputs, ambiguous queries.
- **Stratify**: by intent/category/language if distribution is skewed.
- **Size**: 50 cases for iteration, 500+ for release gates.
- **Expected outputs**: rubric-based criteria, not exact string match
  (LLMs vary phrasing).

## Evaluation methods

### 1. Deterministic checks (cheapest, most reliable)
```python
def check_output(output, schema):
    try:
        data = json.loads(output)
        validate(data, schema)  # required fields, types, enums
        return True
    except Exception:
        return False
```

### 2. LLM-as-judge
```
Rate this response 1-5 on:
- Faithfulness: every claim supported by the context (1-5)
- Relevance: answers the actual question (1-5)
- Completeness: covers required aspects (1-5)

Context: {context}
Question: {question}
Response: {response}
```

Judge biases to control for: position bias (first answer favored),
verbosity bias (longer = "better"), self-preference (same-family models).
Mitigate: swap positions, rubric anchoring, human spot-checks (10-20%).

### 3. Human evaluation
Gold standard for high-stakes. Pairwise comparison > absolute scoring.
Budget: even 50 human-labeled examples calibrate an LLM judge.

### 4. Retrieval metrics (for RAG)
- recall@k, MRR, nDCG on labeled query→relevant-chunk pairs.

## Regression workflow

```
New prompt/model version
  → run eval suite
  → compare vs. production baseline
  → per-category breakdown (find regressions in subsets)
  → ship only if overall + no critical category regression
```

## Metrics that matter

- **Task success rate**: did the user get what they needed?
- **Faithfulness**: no hallucinated claims.
- **Format compliance**: parses correctly downstream.
- **Cost/latency per request**: efficiency is a quality dimension.

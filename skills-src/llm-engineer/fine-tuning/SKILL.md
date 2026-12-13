---
name: Fine-Tuning
description: Fine-tune models: dataset preparation, LoRA/QLoRA, evaluation, and when fine-tuning beats prompting.
version: 1.0.0
author: Auralyne
tags: []
---

# Fine-Tuning

## Purpose
Adapt model behavior beyond what prompting achieves — consistent format,
domain style, specialized knowledge.

## When to fine-tune vs. prompt/RAG

| Need | Best tool |
|------|-----------|
| New knowledge/facts | RAG (knowledge changes, cite sources) |
| Consistent format/style | Fine-tune or structured output |
| Domain reasoning patterns | Fine-tune on examples |
| Latency/cost reduction | Fine-tune smaller model |
| Everything else | Prompt engineering first |

Rule: exhaust prompting + RAG before fine-tuning. Fine-tuning is the most
expensive option and the easiest to do wrong.

## Dataset preparation

- **Quantity**: 100-10k high-quality examples beats 100k noisy ones.
- **Quality**: every example should exemplify the target behavior.
- **Format**: chat format matching inference; consistent system prompts.
- **Splits**: hold out eval set BEFORE training — never train on eval data.
- **Deduplication**: near-duplicates cause memorization, not generalization.

## Methods

| Method | VRAM | Quality | Use when |
|--------|------|---------|----------|
| Full FT | Highest | Best | Plenty of GPU, max quality |
| LoRA | Low | ~95% | Default choice |
| QLoRA | Lowest | ~90% | Consumer GPUs |
| Prompt tuning | Minimal | Lower | Extreme constraints |

LoRA config starting point: r=16-64, alpha=2×r, target all linear layers,
lr=1e-4 to 2e-4, 2-3 epochs.

## Training checklist

- [ ] Eval set frozen before training starts.
- [ ] Baseline: prompted model score on same eval.
- [ ] Loss curve monitored — overfitting shows as train↓/eval↑.
- [ ] Hyperparameters logged (lr, epochs, batch, LoRA config).
- [ ] Final eval: fine-tuned vs. baseline head-to-head.

## Evaluation

Fine-tuned models need the same rigor as any ML model:
- Task-specific metrics (exact match, rubric scores).
- Regression checks: did it forget general capabilities?
- Production A/B before full rollout.

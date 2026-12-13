---
name: Nlp Fine-Tuning
description: Fine-tune language models: dataset creation, LoRA, hyperparameters, and evaluation for NLP tasks.
version: 1.0.0
author: Auralyne
tags: []
---

# NLP Fine-Tuning

## Purpose
Adapt pretrained models to your task — consistent format, domain knowledge,
cost/latency reduction vs. prompting.

## When fine-tuning wins

- High-volume narrow task (classification, extraction) — cheaper than LLM API.
- Consistent structured output that prompting can't guarantee.
- Domain style adaptation (legal tone, brand voice).
- Latency-critical edge deployment (small fine-tuned model vs. API call).

When it loses: knowledge-heavy tasks (use RAG — fine-tuning doesn't teach
reliably), rapidly changing requirements (retrain cost), small datasets
(<500 examples — prompt instead).

## Dataset creation

- **Format**: chat/instruction format matching inference exactly.
- **Quantity**: 500-10k quality examples typical sweet spot.
- **Quality bar**: every example perfect — label noise caps performance.
- **Diversity**: cover edge cases, not just happy path.
- **Splits**: train/val/test BEFORE training; test never seen in training.
- **Dedup**: near-duplicate examples cause memorization.

## Methods

| Method | Use when |
|--------|----------|
| Full fine-tune | Max quality, plenty of GPU |
| LoRA | Default — 90%+ quality at fraction of cost |
| QLoRA | Consumer GPUs, 4-bit quantization |
| Prompt tuning | Extreme constraints |

LoRA starting point: r=16-32, alpha=32-64, lr=1e-4, 2-3 epochs, all linear
layers.

## Training checklist

- [ ] Eval set frozen before training.
- [ ] Baseline measured: prompted LLM on same eval.
- [ ] Loss curves checked — overfitting = train loss↓ val loss↑.
- [ ] Hyperparameters logged (lr, epochs, LoRA config, seed).
- [ ] Final head-to-head: fine-tuned vs. baseline.
- [ ] Production A/B before rollout.

## Catastrophic forgetting

Fine-tuning on narrow data can degrade general ability. Mitigate:
- Mix in general instruction data (10-20%).
- Lower learning rate, fewer epochs.
- Evaluate general benchmarks post-training.

---
name: Text Classification
description: Classify text: fine-tuned encoders, LLM prompting, multi-label, and imbalanced data handling.
version: 1.0.0
author: Auralyne
tags: []
---

# Text Classification

## Purpose
Assign categories to text — intent detection, sentiment, topic routing,
spam detection.

## Approach selection

| Scenario | Approach |
|----------|----------|
| Fixed labels, high volume | Fine-tuned encoder (DeBERTa/BERT) |
| Evolving labels, low volume | LLM prompting |
| Zero labels available | Zero-shot NLI/LLM |
| Multi-label | Sigmoid head + threshold tuning |

## Fine-tuning recipe

```python
from transformers import AutoModelForSequenceClassification, TrainingArguments, Trainer

model = AutoModelForSequenceClassification.from_pretrained(
    'microsoft/deberta-v3-base', num_labels=NUM_CLASSES)

args = TrainingArguments(
    output_dir='./out',
    learning_rate=2e-5,
    num_train_epochs=3,
    per_device_train_batch_size=16,
    warmup_ratio=0.1,
    eval_strategy='epoch',
    load_best_model_at_end=True,
)
```

Key hyperparameters: lr 2e-5 (don't exceed 5e-5), 2-4 epochs, batch 16-32,
max_len matched to your data (128 for tweets, 512 for docs).

## Imbalanced data

```python
# Weighted loss
weights = compute_class_weights(y_train)  # inverse frequency
loss_fn = nn.CrossEntropyLoss(weight=weights)

# Or oversample minority in dataloader
sampler = WeightedRandomSampler(weights_per_sample, num_samples=len(train))
```

Evaluate macro-F1 — accuracy lies under imbalance.

## Multi-label classification

- Sigmoid activation per label (not softmax).
- Tune per-label thresholds on validation F1 — don't use 0.5 blindly.
- Label dependencies: classifier chains if labels correlate strongly.

## Hierarchical classification

For taxonomies (product categories, org structures):
- Flat model on leaf labels + path reconstruction, OR
- Hierarchical loss penalizing wrong-branch errors less.
- Route top-level first, then specialize — reduces label space per model.

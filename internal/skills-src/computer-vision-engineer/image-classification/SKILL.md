---
name: Image Classification
description: Classify images: CNNs, transfer learning, ViT, CLIP zero-shot, and class imbalance handling.
version: 1.0.0
author: Auralyne
tags: []
---

# Image Classification

## Purpose
Assign one or more labels to images — the foundation of vision systems.

## Approach ladder

### 1. Zero-shot first (CLIP-style)
```python
import open_clip
model, _, preprocess = open_clip.create_model_and_transforms('ViT-B-32', pretrained='laion2b_s34b_b79k')
# Encode image + text prompts, cosine similarity → label
```
Try this BEFORE training — may solve the problem for free.

### 2. Transfer learning (default)
```python
model = timm.create_model('resnet50', pretrained=True)
model.fc = nn.Linear(model.fc.in_features, num_classes)
# Freeze backbone initially, unfreeze last blocks after warmup
```

### 3. Train from scratch
Only with 50k+ images per class or unusual domains transfer can't handle.

## Class imbalance

- Weighted loss / focal loss.
- Oversampling minority classes, undersampling majority.
- Balanced batch sampling.
- Evaluate per-class recall — aggregate accuracy lies.

## Multi-label classification

- Sigmoid output + binary cross-entropy (not softmax).
- Threshold per class tuned on validation F1.
- Label correlations: classifier chains or graph approaches for dependent labels.

## Evaluation

- Top-1/top-5 accuracy.
- Per-class precision/recall/F1.
- Confusion matrix — which classes get confused (visual similarity?).
- Calibration if probabilities are consumed downstream.

## Data quality rules

- Labels verified by 2+ annotators on a sample.
- Train/val/test split by GROUP (same product/photo session never crosses
  splits — else leakage).
- Dedup near-identical images (perceptual hashing).

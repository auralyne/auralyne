---
name: Model Training
description: Train models effectively: algorithm selection, hyperparameter tuning, validation strategy, and reproducibility.
version: 1.0.0
author: Auralyne
tags: []
---

# Model Training

## Purpose
Train models that generalize — the discipline is in validation and
reproducibility, not the algorithm choice.

## Algorithm selection guide

| Problem | Start with | Then try |
|---------|-----------|----------|
| Tabular classification | GBM (XGBoost/LightGBM) | Logistic regression, random forest |
| Tabular regression | GBM | Linear models, k-NN |
| Text classification | Fine-tuned transformer | TF-IDF + linear model baseline |
| Images | CNN / ViT | Transfer learning first |
| Recommendations | Two-tower / matrix factorization | GBDT on features |
| Time series | Prophet/ARIMA baseline | Gradient boosting with lags, deep models |

Rule: GBM on well-engineered features beats fancy deep learning on raw data
90% of the time for tabular problems.

## Validation strategy

```python
# Time-based split for temporal data
train = df[df.date < '2025-01-01']
val = df[(df.date >= '2025-01-01') & (df.date < '2025-04-01')]
test = df[df.date >= '2025-04-01']

# Group split when same entity appears multiple times
from sklearn.model_selection import GroupKFold
gkf = GroupKFold(n_splits=5)
for train_idx, val_idx in gkf.split(X, y, groups=df['user_id']):
    ...
```

Never random-split time series or user-level data — leakage inflates metrics.

## Hyperparameter tuning

- Start with sensible defaults; tune only what matters.
- Optuna/Hyperopt for search; Ray Tune for distributed.
- Tune on validation, confirm on test once.
- Nested CV when dataset is small and you must tune AND estimate honestly.

## Reproducibility checklist

- [ ] Seed everything (numpy, torch, cudnn, dataloader workers).
- [ ] Pin dependency versions (requirements lock / containers).
- [ ] Version datasets (DVC, lakeFS, or snapshot IDs).
- [ ] Log: config, metrics, artifacts (MLflow, W&B).
- [ ] Containerize training env (Docker).

```python
SEED = 42
random.seed(SEED); np.random.seed(SEED)
torch.manual_seed(SEED); torch.cuda.manual_seed_all(SEED)
```

---
name: Model Registry
description: Manage model versions: metadata, lineage, approval workflows, and artifact storage.
version: 1.0.0
author: Auralyne
tags: []
---

# Model Registry

## Purpose
Single source of truth for every model version — what it is, how it was
made, whether it's approved for production.

## Registry entry schema

```yaml
model: churn_classifier
version: 12
status: staging | production | archived
created: 2026-12-13T10:00:00Z
owner: ml-team

training:
  data_snapshot: bq://project/churn_train_2026w50
  code_commit: a1b2c3d
  config: {lr: 0.001, epochs: 50, model: "lgbm"}

metrics:
  validation_auc: 0.87
  test_auc: 0.85
  test_logloss: 0.32

artifacts:
  model_file: s3://models/churn/v12/model.pkl
  feature_pipeline: s3://models/churn/v12/features.py

deployment:
  target: online-api
  endpoint: /v1/churn
```

## Lifecycle states

```
experimental → staging → production → archived
                    ↓
                 rejected
```

- **experimental**: data scientist's sandbox.
- **staging**: evaluated, pending review/approval.
- **production**: serving live traffic.
- **archived**: superseded, kept for audit/rollback.

## Approval workflow

1. Training job registers candidate model.
2. Automated eval gates run (metrics, latency, bias).
3. Human review for high-stakes models.
4. Promote to production → deployment pipeline triggers.
5. Previous production auto-archived (kept for rollback).

## Lineage tracking

Every model links to:
- Training data (snapshot/version).
- Feature definitions (pipeline version).
- Parent model (for fine-tunes/continued training).
- Evaluation results (which dataset, which metrics).

When production misbehaves: registry tells you exactly what changed.

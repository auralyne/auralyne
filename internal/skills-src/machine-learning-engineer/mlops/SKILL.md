---
name: MLOps
description: Operationalize ML: model registries, serving infrastructure, pipelines, monitoring and lifecycle management.
version: 1.0.0
author: Auralyne
tags: []
---

# MLOps

## Purpose
Run ML reliably in production — versioning, serving, monitoring, retraining
as automated, observable infrastructure.

## Model registry

Every model version tracked with:
- Training data snapshot ID.
- Code commit + config + hyperparameters.
- Metrics on validation/test.
- Approval status, owner, deployment target.

Tools: MLflow Model Registry, SageMaker Registry, Vertex AI Registry,
DVC + custom.

## Serving patterns

### Batch scoring
```python
# Nightly job scores new data, writes predictions table
predictions = model.predict(feature_table)
write_to_warehouse(predictions)
```
Best for: reports, triggers, non-real-time decisions.

### Online serving
```python
# FastAPI + model artifact
@app.post("/predict")
async def predict(features: dict):
    return model.predict_proba(vectorize(features))
```
Requirements: <100ms p99, autoscaling, canary deploys, shadow testing.

### Feature consistency
The #1 production bug: training/serving skew. Mitigate with a shared
transformation library or feature store used by BOTH paths.

## Deployment pipeline

```
train → evaluate gates → register → deploy (canary 5%) →
monitor → promote (100%) or rollback
```

Gates: metric thresholds, latency budgets, bias checks — automated, blocking.

## Monitoring

- **Data drift**: PSI/KS on input features vs. training baseline.
- **Concept drift**: rolling accuracy on labeled outcomes.
- **System**: latency, throughput, error rate, resource usage.
- **Business**: the metric the model was built for.

## Retraining automation

```yaml
# Scheduled + drift-triggered retrain
schedule: weekly
trigger: drift_score > 0.2 OR days_since_train > 30
evaluate: must beat current prod model on frozen test set
promote: automatic if gates pass, else alert
```

Never auto-promote without evaluation gates — a drifted model retrained on
drifted data can silently degrade.

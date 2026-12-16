---
name: Retraining Pipelines
description: Automate model retraining: triggers, evaluation gates, promotion workflows, and rollback.
version: 1.0.0
author: Auralyne
tags: []
---

# Retraining Pipelines

## Purpose
Keep models fresh automatically — manual retraining doesn't scale and
drift doesn't wait for sprint planning.

## Trigger strategies

| Trigger | When | Risk |
|---------|------|------|
| Scheduled | Weekly/monthly | May retrain unnecessarily |
| Performance decay | Accuracy drops below threshold | Reactive, lagging |
| Data drift | PSI/KS exceeds threshold | Leading indicator |
| Data volume | N new labeled samples since last train | Simple, effective |
| Manual | On-demand | Doesn't scale |

Best practice: combine scheduled + drift-triggered.

## Retraining pipeline

```
Trigger fires
  → pull latest training data (point-in-time correct!)
  → feature pipeline (same version as serving!)
  → train candidate model
  → evaluate on frozen test set + production sample
  → compare vs. current production model
  → gates pass? → register → canary deploy
  → gates fail? → alert data science team
```

## Evaluation gates (automated)

```yaml
gates:
  - metric: test_auc
    condition: ">= current_model.test_auc - 0.01"  # allow 1% tolerance
  - metric: latency_p99
    condition: "<= 100ms"
  - metric: bias_max_slice_gap
    condition: "<= 0.05"
  - metric: prediction_drift
    condition: "psi < 0.25"
```

All gates must pass — no partial promotion.

## Champion-challenger

- **Champion**: current production model.
- **Challenger**: newly trained candidate.
- Route 5-10% traffic to challenger, compare live metrics.
- Promote challenger only if it beats champion on business metrics.

## Rollback

- Model registry keeps last N production versions.
- One-command rollback to previous version.
- Rollback triggers: SLO breach, error spike, quality alarm.

## Anti-patterns

- Retraining on the same stale data → same model, wasted compute.
- No evaluation gates → drifted model auto-promoted.
- Ignoring feature pipeline version → train/serve skew returns.
- Retraining everything when one feature drifted → targeted fixes first.

---
name: Model Evaluation
description: Evaluate models rigorously: metrics, calibration, slice analysis, A/B testing and business alignment.
version: 1.0.0
author: Auralyne
tags: []
---

# Model Evaluation

## Purpose
Know whether the model actually helps — metrics are proxies, business
outcomes are truth.

## Metric selection by problem

### Classification
- **Accuracy**: misleading under class imbalance — avoid alone.
- **Precision/Recall**: trade-off depends on error costs.
- **F1**: harmonic mean — balanced but hides the trade-off.
- **ROC-AUC**: ranking quality across thresholds.
- **PR-AUC**: better than ROC-AUC under heavy imbalance.
- **Log loss / Brier**: probabilistic quality — matters for calibration.

### Regression
- **RMSE/MAE**: error magnitude (MAE robust to outliers).
- **R²**: variance explained — can look good while biased.
- **Quantile losses**: for interval forecasts.

### Ranking/retrieval
- **NDCG@k, MAP, MRR**: order quality at top-k.
- **Recall@k**: did the right items appear anywhere in top-k.

## Calibration

If outputs are probabilities, they must mean what they say:

```python
from sklearn.calibration import CalibratedClassifierCV
# or isotonic/Platt scaling on held-out data
```

Check reliability diagrams; a model can have great AUC and terrible
calibration.

## Slice analysis — where does it fail?

Aggregate metrics hide disasters:

```python
df['slice'] = df.country + '_' + df.device_type
metrics_by_slice = df.groupby('slice').apply(compute_metrics)
# Look for slices 2x worse than average — fairness and robustness issues
```

## Error analysis

Manually inspect the worst predictions:
- False positives: what did the model over-trigger on?
- False negatives: what patterns is it missing?
- Outliers: is the model confidently wrong on edge cases?

## Online evaluation

- **Shadow mode**: run new model alongside old, log both, compare.
- **A/B test**: random split, measure business metric (conversion,
  revenue), not just model metric.
- **Interleaving** for ranking systems.

## Sign-off criteria

Before shipping, define and check:
- [ ] Beats baseline on primary metric (with confidence intervals).
- [ ] No critical slice regression.
- [ ] Latency/cost within budget.
- [ ] Rollback plan exists.
- [ ] Monitoring dashboards ready.

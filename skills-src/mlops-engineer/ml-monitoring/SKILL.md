---
name: ML Monitoring
description: Monitor production ML: data drift, concept drift, prediction quality, and automated alerting.
version: 1.0.0
author: Auralyne
tags: []
---

# ML Monitoring

## Purpose
Detect when the model's world changes — silent degradation is the default
failure mode of production ML.

## Drift detection

### Data drift (X drift)
Input feature distributions shift vs. training baseline.

```python
from scipy.stats import ks_2samp

def detect_drift(reference, current, threshold=0.05):
    stat, p_value = ks_2samp(reference, current)
    return p_value < threshold  # distributions differ significantly
```

Per-feature PSI (Population Stability Index):
- PSI < 0.1: stable
- 0.1-0.25: moderate shift — investigate
- > 0.25: significant shift — retrain candidate

### Concept drift (P(y|X) drift)
The relationship between features and target changes — e.g., spam filters
degrade as spam tactics evolve. Detect via:
- Rolling accuracy on delayed labels.
- Prediction-vs-actual divergence over time.
- Residual analysis.

### Prediction drift
Output distribution shifts — may indicate upstream data issues even if
inputs look normal.

## Monitoring stack

```
Model service → metrics (latency, throughput, errors)
              → predictions logged (features + outputs)
              → drift jobs (hourly/daily PSI, KS)
              → alerting (PagerDuty/Slack)
              → dashboards (Grafana)
```

## Alerting thresholds

- Drift alert: PSI > 0.25 on any critical feature for 2 consecutive windows.
- Performance alert: rolling accuracy drops >2% vs. baseline.
- System alert: p99 latency > SLO, error rate > 1%.

## Response playbook

1. **Alert fires** → check dashboards: which feature/metric drifted?
2. **Diagnose**: upstream data bug? real-world change? seasonal?
3. **Mitigate**: roll back model version, adjust threshold, disable feature.
4. **Retrain**: if real drift, trigger retraining pipeline.
5. **Postmortem**: document detection time, root cause, prevention.

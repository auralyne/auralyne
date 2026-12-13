---
name: Feature Engineering
description: Create predictive features: transformations, encodings, temporal features, and feature stores.
version: 1.0.0
author: Auralyne
tags: []
---

# Feature Engineering

## Purpose
Turn raw data into signals a model can learn from — features are where most
of the ML value lives.

## Feature categories

### Numerical
- Scaling: standardization, min-max, robust scaling for outliers.
- Transforms: log1p for skewed counts, box-cox, quantile transforms.
- Binning: equal-width, quantile, domain-meaningful bins.
- Polynomial/interaction terms for linear models.

### Categorical
- One-hot: low cardinality (<~50 categories).
- Target encoding: high cardinality — with CV folds to prevent leakage.
- Embeddings: learned dense vectors (for text, graphs, users).
- Frequency/rare-category grouping.

### Temporal
- Lags: value at t-1, t-7, t-30.
- Rolling windows: mean/sum/std over 7d, 30d.
- Cyclical encoding: sin/cos of hour/day-of-week (not raw integers).
- Time since last event.

### Text
- TF-IDF, bag-of-words for baselines.
- Pretrained embeddings (sentence-transformers) as features.
- LLM-derived features: sentiment, extracted entities, summaries.

## Leakage prevention

The cardinal sin of feature engineering:

- Features computed using data AFTER the prediction time.
- Target-derived features (e.g., "did they churn" as a feature for churn).
- IDs that memorize the training set (high-cardinality IDs).
- Aggregates that include the row being predicted.

Rule: for every feature ask "could this be known at prediction time?"

## Feature store pattern

```python
# Offline store (training)
feature_view = FeatureView(
    entities=["user_id"],
    features=[
        Feature(name="days_since_last_login", ttl=timedelta(days=365)),
        Feature(name="avg_session_duration_30d"),
    ],
    source=BigQuerySource(table="features_daily")
)

# Online store (serving) — same definitions, low-latency retrieval
```

## Practical workflow

1. Baseline features first — get an end-to-end pipeline working.
2. Add features incrementally, measuring lift each time.
3. Document every feature: definition, source, expected range, owner.
4. Retire features that stop mattering (SHAP/importance over time).

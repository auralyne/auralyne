---
name: Product Analysis
description: Analyze product performance: metrics, funnels, retention, A/B tests, and data-informed decisions.
version: 1.0.0
author: Auralyne
tags: []
---

# Product Analysis

## Purpose
Measure whether the product works — data beats opinion in product debates.

## Metric frameworks

### North Star Metric
The single metric capturing delivered value:
- Auralyne candidate: **weekly active users who used ≥1 skill**
- Not DAU (vanity), not signups (top-of-funnel only).

### AARRR funnel
- **Acquisition**: installs, signups.
- **Activation**: first skill installed + first chat.
- **Retention**: D1/D7/D30 return rates.
- **Revenue**: (if applicable) subscriptions.
- **Referral**: invites, shares.

## Funnel analysis

```
Install app:     1000
First chat:       650  (65% — drop-off: model setup confusion)
First skill:      380  (58% of chatters — drop-off: can't find catalog)
Weekly active:    210  (55% — drop-off: skills not useful/forgotten)
```

Each drop-off = a product problem to investigate, not just a number.

## Retention analysis

- **Cohort analysis**: group users by signup week, track return over time.
- **Retention curve**: steep early drop normal; flattening = product-market fit.
- ** resurrection**: returning after dormancy — feature win or bug fix?

## A/B testing discipline

- One variable per test.
- Pre-compute sample size (power analysis).
- Run to statistical significance AND practical significance.
- Guardrail metrics: don't win activation by destroying retention.
- Novelty effects: run ≥2 weeks for habit-forming features.

## Analysis anti-patterns

- Vanity metrics: total downloads without activation.
- Averaging segments: new vs. power users behave completely differently.
- Correlation as causation: "users who install skills retain more" ≠
  "installing skills causes retention" (self-selection!).
- Peeking at A/B results and stopping early.

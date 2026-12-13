---
name: Causal Inference
description: Estimate causal effects: observational methods, quasi-experiments, and knowing when correlation isn't enough.
version: 1.0.0
author: Auralyne
tags: []
---

# Causal Inference

## Purpose
Answer "what if?" questions — correlation tells you things move together;
causal inference tells you what causes what.

## The fundamental problem

For each unit we observe Y(1) OR Y(0), never both — the missing counterfactual.
All causal methods are strategies for reconstructing it.

## Methods hierarchy (strongest to weakest evidence)

### 1. Randomized experiments
Gold standard. Randomization balances confounders in expectation.

### 2. Quasi-experimental designs
- **Difference-in-differences**: compare change in treated vs. control over
  time — assumes parallel trends (test it with pre-period data).
- **Regression discontinuity**: units just above/below a cutoff — as-good-as-
  random near the threshold.
- **Instrumental variables**: a variable affecting treatment but not outcome
  directly (e.g., distance to store for store visits).

### 3. Observational adjustment
- **Matching**: pair treated/control units on covariates (propensity score
  matching).
- **IPW / doubly robust**: weight observations by propensity; doubly robust
  estimators remain consistent if either propensity or outcome model is right.
- **Regression adjustment**: control for confounders — ONLY if you've measured
  all of them (strong assumption).

## Confounding — the enemy

A confounder affects BOTH treatment and outcome:

```
Income → Buys premium plan → Higher retention
Income → (also causes) Higher retention directly
```

Naive comparison "premium users retain more" is confounded by income.

Checklist: what ELSE differs between groups? Measured? Unmeasured?

## Sensitivity analysis

For observational claims, ask: how strong would an unmeasured confounder need
to be to explain away the effect? (E-value, Rosenbaum bounds.) If fragile,
say so.

## Language discipline

- Say "associated with" for observational results.
- Reserve "causes/leads to" for experimental or strongly designed studies.
- Report the identifying assumption explicitly — every causal claim stands
  on one.

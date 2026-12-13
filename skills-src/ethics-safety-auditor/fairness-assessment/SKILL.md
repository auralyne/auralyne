---
name: Fairness Assessment
description: Assess fairness: fairness metrics, group analysis, intersectional fairness, and stakeholder engagement.
version: 1.0.0
author: Auralyne
tags: []
---

# Fairness Assessment

## Purpose
Evaluate whether AI system outcomes are fair across different groups.

## Fairness metrics

### Demographic parity
Equal positive prediction rates:
```python
# All groups should have similar positive rates
group_rates = {}
for group in groups:
    mask = sensitive_attr == group
    group_rates[group] = y_pred[mask].mean()

# Check: max difference < 0.1 (10%)
max_diff = max(group_rates.values()) - min(group_rates.values())
```

### Equal opportunity
Equal true positive rates (recall):
```python
# All groups should have similar TPR
group_tprs = {}
for group in groups:
    mask = (sensitive_attr == group) & (y_true == 1)
    group_tprs[group] = y_pred[mask].mean()
```

### Equalized odds
Equal TPR AND FPR:
```python
# Both true positive and false positive rates should be equal
```

### Calibration
Predicted probabilities match actual outcomes:
```python
# For each predicted probability, actual outcome frequency should match
from sklearn.calibration import calibration_curve
prob_true, prob_pred = calibration_curve(y_true, y_prob, n_bins=10)
```

## Group analysis

### Single-axis analysis
Test fairness across one protected attribute:
- Gender.
- Race/ethnicity.
- Age.
- Disability status.

### Intersectional analysis
Test across combinations:
- Gender × Race.
- Age × Income.
- Gender × Age × Race.

```python
# Intersectional analysis
for gender in ['M', 'F']:
    for race in ['A', 'B', 'C']:
        mask = (df['gender'] == gender) & (df['race'] == race)
        group_data = df[mask]
        if len(group_data) > 100:  # Sufficient sample
            metrics = evaluate_model(model, group_data)
            print(f"{gender}-{race}: accuracy={metrics.accuracy}")
```

## Stakeholder engagement

### Who to involve
- Affected communities.
- Domain experts.
- Ethics advisors.
- Legal/compliance teams.
- End users.

### Questions to ask
- What does fairness mean in this context?
- Which groups are most at risk?
- What are acceptable trade-offs?
- How will we monitor fairness in production?

## Fairness assessment report

```markdown
## Fairness Assessment Report

### Scope
AI system: [Name]
Protected attributes: [List]
Groups analyzed: [List]

### Findings
- Demographic parity: PASS/FAIL
- Equal opportunity: PASS/FAIL
- Equalized odds: PASS/FAIL
- Calibration: PASS/FAIL

### Issues identified
1. [Issue description]
2. [Issue description]

### Recommendations
1. [Recommendation]
2. [Recommendation]

### Monitoring plan
- Metrics to track
- Alert thresholds
- Review frequency
```

---
name: Bias Detection
description: Detect bias in AI systems: data bias, algorithmic bias, deployment bias, and mitigation strategies.
version: 1.0.0
author: Auralyne
tags: []
---

# Bias Detection

## Purpose
Identify and mitigate bias in AI systems — bias can cause harm and
discrimination.

## Types of bias

### Data bias
Training data not representative:
```python
# Check data distribution
print(df['gender'].value_counts(normalize=True))
print(df['race'].value_counts(normalize=True))
print(df['age_group'].value_counts(normalize=True))

# Compare to population demographics
# If training data doesn't match population, bias likely
```

### Algorithmic bias
Model amplifies biases in data:
```python
# Test model performance across groups
for group in protected_groups:
    group_data = data[data['group'] == group]
    predictions = model.predict(group_data)
    accuracy = (predictions == group_data['label']).mean()
    print(f"{group}: accuracy={accuracy:.2%}")
```

### Deployment bias
System used in biased context:
- Model trained on one population, deployed on another.
- Feedback loops amplify existing biases.
- Human oversight biased.

## Bias metrics

### Demographic parity
Equal positive prediction rates across groups:
```python
def demographic_parity(y_pred, sensitive_attr):
    groups = np.unique(sensitive_attr)
    rates = []
    for group in groups:
        mask = sensitive_attr == group
        rate = y_pred[mask].mean()
        rates.append(rate)
    return max(rates) - min(rates)  # Should be < 0.1
```

### Equal opportunity
Equal true positive rates:
```python
def equal_opportunity(y_true, y_pred, sensitive_attr):
    groups = np.unique(sensitive_attr)
    tpr_rates = []
    for group in groups:
        mask = (sensitive_attr == group) & (y_true == 1)
        tpr = y_pred[mask].mean()
        tpr_rates.append(tpr)
    return max(tpr_rates) - min(tpr_rates)
```

### Equalized odds
Equal true positive AND false positive rates.

## Bias mitigation

### Pre-processing
- Reweight training data.
- Remove sensitive attributes.
- Adversarial debiasing.

### In-processing
- Fairness constraints in training.
- Multi-task learning.
- Fairness-aware algorithms.

### Post-processing
- Adjust prediction thresholds per group.
- Calibrate probabilities.
- Reject option (allow abstention).

## Bias testing checklist

- [ ] Training data representative?
- [ ] Performance equal across groups?
- [ ] Fairness metrics within thresholds?
- [ ] Edge cases tested?
- [ ] Human oversight unbiased?
- [ ] Monitoring for production bias?

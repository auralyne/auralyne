---
name: Data Interpretation
description: Interpret data correctly: statistical significance, effect sizes, uncertainty, and avoiding common pitfalls.
version: 1.0.0
author: Auralyne
tags: []
---

# Data Interpretation

## Purpose
Draw correct conclusions from data — interpretation is where most analysis
goes wrong.

## Key concepts

### Statistical significance vs. practical significance
```python
# Large sample: tiny difference can be "significant"
# but meaningless in practice
t_stat, p_value = stats.ttest_ind(group_a, group_b)
# p < 0.05 means "unlikely due to chance"
# BUT: effect size matters more!

cohens_d = (group_a.mean() - group_b.mean()) / pooled_std
# d=0.2: small, d=0.5: medium, d=0.8: large
```

### Confidence intervals
```python
# 95% CI for mean
mean = np.mean(data)
sem = stats.sem(data)  # Standard error of mean
ci = stats.t.interval(0.95, len(data)-1, loc=mean, scale=sem)
print(f"95% CI: [{ci[0]:.2f}, {ci[1]:.2f}]")
```

Wider CI = more uncertainty. Always report with point estimate.

### Sample size matters
```python
# Small sample: high variance, unreliable conclusions
small_sample = np.random.normal(50, 15, 10)
# Large sample: stable estimates
large_sample = np.random.normal(50, 15, 10000)
```

### Correlation vs. causation
```python
# Ice cream sales correlate with drowning deaths
# Both caused by hot weather — NOT ice cream causing drowning!
corr = df['ice_cream_sales'].corr(df['drowning_deaths'])
# High correlation, but no causal relationship
```

## Common interpretation errors

1. **Base rate neglect**: ignoring prior probability.
2. **Regression to mean**: extreme values tend toward average.
3. **Survivorship bias**: only analyzing survivors.
4. **Multiple comparisons**: testing many hypotheses increases false positives.
5. **Ecological fallacy**: group patterns don't apply to individuals.

## Interpretation checklist

- [ ] Is the sample representative?
- [ ] Is the effect size meaningful (not just significant)?
- [ ] Are there confounding variables?
- [ ] What's the uncertainty (confidence intervals)?
- [ ] Could alternative explanations fit the data?
- [ ] Does the conclusion match the data scope?

---
name: Statistical Analysis
description: Apply statistical methods: hypothesis testing, regression, distributions, and experimental design.
version: 1.0.0
author: Auralyne
tags: []
---

# Statistical Analysis

## Purpose
Draw reliable conclusions from data — quantify uncertainty, not just point
estimates.

## Core concepts

### Distributions
- **Normal**: bell curve — mean ± std covers ~68/95/99.7%.
- **Skewed**: mean misleads — use median, IQR.
- **Heavy-tailed**: outliers dominate means — use robust stats.
- Check normality (QQ plots, Shapiro-Wilk) before parametric tests.

### Central limit theorem
Means of samples approach normal regardless of population distribution —
basis for most hypothesis tests with n>30.

## Hypothesis testing

```python
from scipy import stats

# Two-sample t-test
t_stat, p_value = stats.ttest_ind(group_a, group_b)

# Mann-Whitney (non-parametric alternative)
u_stat, p_value = stats.mannwhitneyu(group_a, group_b)

# Chi-square for categorical
table = pd.crosstab(df['group'], df['converted'])
chi2, p_value, dof, expected = stats.chi2_contingency(table)
```

### Interpreting results
- p-value: probability of data IF null hypothesis true — NOT probability the
  hypothesis is true.
- Always pair with effect size and CI.
- p-hacking awareness: optional stopping, outcome switching, selective
  reporting all inflate false positives.

## Regression

```python
import statsmodels.api as sm

X = sm.add_constant(df[['feature1', 'feature2']])
model = sm.OLS(df['target'], X).fit()
print(model.summary())
# Check: R², coefficients, p-values, residual diagnostics
```

- Residual plots should be random — patterns mean model misspecification.
- Multicollinearity inflates coefficient variance (VIF > 5-10 is concerning).
- Extrapolation beyond training range is unreliable.

## Experimental design

- **Randomization**: the only way to balance confounders you didn't measure.
- **Sample size**: power analysis BEFORE the experiment — detect minimum
  meaningful effect at 80% power, α=0.05.
- **Stratification**: balance key covariates across arms.
- **Intention-to-treat**: analyze users as assigned, not as treated.

## Common mistakes

- Testing until p<0.05 (optional stopping).
- Ignoring base rates (rare events → low precision even with good tests).
- Correlation presented as causation.
- Ecological fallacy: group-level patterns ≠ individual-level.

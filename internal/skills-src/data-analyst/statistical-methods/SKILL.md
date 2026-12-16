---
name: Statistical Methods
description: Apply statistical techniques: hypothesis testing, regression, ANOVA, and non-parametric methods.
version: 1.0.0
author: Auralyne
tags: []
---

# Statistical Methods

## Purpose
Apply appropriate statistical techniques — right test for the question.

## Hypothesis testing framework

### Steps
1. **State hypotheses**: H0 (null) vs. H1 (alternative).
2. **Choose test**: based on data type and assumptions.
3. **Set significance level**: α = 0.05 (5% false positive rate).
4. **Calculate test statistic**: t-test, chi-square, ANOVA, etc.
5. **Make decision**: p < α → reject H0.

### Common tests

| Question | Test | Assumptions |
|----------|------|-------------|
| Two means differ? | T-test | Normal, equal variance |
| >2 means differ? | ANOVA | Normal, equal variance |
| Proportions differ? | Chi-square | Expected counts >5 |
| Paired measurements? | Paired t-test | Differences normal |
| Non-normal data? | Mann-Whitney, Kruskal-Wallis | None (non-parametric) |
| Relationship? | Correlation, regression | Varies |

### Example: T-test
```python
from scipy import stats

group_a = df[df['treatment'] == 'A']['outcome']
group_b = df[df['treatment'] == 'B']['outcome']

# Check assumptions
print(stats.shapiro(group_a))  # Normality test
print(stats.levene(group_a, group_b))  # Equal variance

# T-test
t_stat, p_value = stats.ttest_ind(group_a, group_b)
print(f"t={t_stat:.2f}, p={p_value:.4f}")
if p_value < 0.05:
    print("Significant difference")
else:
    print("No significant difference")
```

## Regression analysis

```python
import statsmodels.api as sm

# Simple linear regression
df['const'] = 1  # Add constant
model = sm.OLS(df['y'], df[['const', 'x']]).fit()
print(model.summary())

# Interpretation:
# - R-squared: % variance explained
# - Coefficients: effect of each predictor
# - P-values: statistical significance
# - Confidence intervals: uncertainty
```

## ANOVA
```python
from scipy import stats

# One-way ANOVA: compare >2 groups
groups = [df[df['group'] == g]['value'] for g in ['A', 'B', 'C']]
f_stat, p_value = stats.f_oneway(*groups)
```

## Non-parametric methods

When assumptions violated:
- **Mann-Whitney U**: alternative to t-test.
- **Kruskal-Wallis**: alternative to ANOVA.
- **Spearman correlation**: for non-linear relationships.
- **Chi-square**: for categorical data.

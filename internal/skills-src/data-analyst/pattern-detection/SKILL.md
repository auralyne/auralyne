---
name: Pattern Detection
description: Identify patterns: trends, anomalies, correlations, clusters, and seasonal variations in data.
version: 1.0.0
author: Auralyne
tags: []
---

# Pattern Detection

## Purpose
Find meaningful patterns in data — trends, anomalies, relationships.

## Trend analysis

### Time series trends
```python
import pandas as pd
import numpy as np

# Moving average (smooths noise)
df['ma_7'] = df['value'].rolling(window=7).mean()
df['ma_30'] = df['value'].rolling(window=30).mean()

# Trend direction
if df['ma_7'].iloc[-1] > df['ma_7'].iloc[-8]:
    print("Upward trend")
elif df['ma_7'].iloc[-1] < df['ma_7'].iloc[-8]:
    print("Downward trend")
else:
    print("Stable")
```

### Seasonal patterns
```python
# Decompose time series
df['month'] = pd.to_datetime(df['date']).dt.month
monthly_avg = df.groupby('month')['value'].mean()
# Look for recurring patterns by month/season
```

## Anomaly detection

### Statistical outliers
```python
# Z-score method
z_scores = np.abs(stats.zscore(df['value']))
outliers = df[z_scores > 3]  # >3 std devs from mean

# IQR method
Q1 = df['value'].quantile(0.25)
Q3 = df['value'].quantile(0.75)
IQR = Q3 - Q1
outliers = df[(df['value'] < Q1 - 1.5*IQR) | (df['value'] > Q3 + 1.5*IQR)]
```

### Contextual anomalies
Unusual for specific conditions:
- High value is normal for premium users but anomaly for free users.
- Seasonal anomaly: December sales spike is expected.

## Correlation analysis

```python
# Correlation matrix
corr_matrix = df.corr()
print(corr_matrix)

# Strong correlations (>0.7 or <-0.7)
strong_corr = corr_matrix[corr_matrix.abs() > 0.7]
```

### Types
- **Pearson**: linear relationships.
- **Spearman**: monotonic (rank-based).
- **Kendall**: ordinal associations.

## Cluster analysis

```python
from sklearn.cluster import KMeans

# Cluster customers by behavior
kmeans = KMeans(n_clusters=3)
df['cluster'] = kmeans.fit_predict(df[['feature1', 'feature2']])
```

Find natural groupings in data.

## Pattern validation

- **Statistical significance**: is the pattern real or chance?
- **Practical significance**: does it matter?
- **Stability**: does it hold across time/segments?
- **Causality**: correlation doesn't imply causation.

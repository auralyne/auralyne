---
name: Data Visualization Planning
description: Plan effective visualizations: chart selection, dashboard design, accessibility, and storytelling.
version: 1.0.0
author: Auralyne
tags: []
---

# Data Visualization Planning

## Purpose
Choose the right visualization — the chart should answer the question.

## Chart selection guide

### Trends over time
```python
import matplotlib.pyplot as plt

plt.figure(figsize=(10, 6))
plt.plot(df['date'], df['value'], marker='o')
plt.title('Value Over Time')
plt.xlabel('Date')
plt.ylabel('Value')
plt.grid(True)
plt.show()
```

Use for: time series, monitoring, progress tracking.

### Comparisons
```python
# Bar chart for category comparison
plt.bar(df['category'], df['value'])
plt.title('Value by Category')
plt.xticks(rotation=45)
```

Use for: comparing categories, rankings.

### Distributions
```python
# Histogram
plt.hist(df['value'], bins=30)
plt.title('Distribution of Values')

# Box plot
plt.boxplot([df[df['group']=='A']['value'], df[df['group']=='B']['value']])
plt.title('Value by Group')
```

Use for: understanding spread, outliers.

### Relationships
```python
# Scatter plot
plt.scatter(df['x'], df['y'])
plt.title('X vs Y')
plt.xlabel('X')
plt.ylabel('Y')

# Add trend line
z = np.polyfit(df['x'], df['y'], 1)
p = np.poly1d(z)
plt.plot(df['x'], p(df['x']), "r--")
```

Use for: correlations, patterns.

## Dashboard design

### Principles
- **Progressive disclosure**: summary → details → raw data.
- **Consistent design**: same colors, fonts, layouts.
- **Actionable insights**: every chart should answer a question.
- **Mobile-friendly**: responsive design.

### Layout
```
┌─────────────────────────────────────┐
│           Key Metrics (KPIs)        │
├─────────────┬───────────────────────┤
│  Chart 1    │      Chart 2          │
├─────────────┼───────────────────────┤
│  Chart 3    │      Chart 4          │
└─────────────┴───────────────────────┘
```

## Accessibility

- Colorblind-friendly palettes.
- Sufficient contrast.
- Text labels (not just colors).
- Alt text for images.
- Keyboard navigation.

## Storytelling

- **Context**: why this matters.
- **Complication**: what problem exists.
- **Resolution**: what the data shows.
- **Call to action**: what to do next.

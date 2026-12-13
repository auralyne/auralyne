---
name: Data Visualization
description: Choose and build effective visualizations: chart selection, dashboard design, and honest data display.
version: 1.0.0
author: Auralyne
tags: []
---

# Data Visualization

## Purpose
Make data understandable at a glance — the right chart answers the question,
the wrong one misleads.

## Chart selection guide

| Question | Chart |
|----------|-------|
| Trend over time | Line chart |
| Comparison across categories | Bar chart (horizontal for long labels) |
| Part of whole | Stacked bar / treemap (avoid pie >5 slices) |
| Distribution | Histogram, box plot, violin |
| Relationship between two vars | Scatter plot (+ trend line) |
| Correlation matrix | Heatmap |
| Flow/paths | Sankey, funnel |
| Geographic | Choropleth (normalized!) |

## Design rules

### Honesty
- **Start axes at zero** for bar charts (line charts may truncate with
  clear labeling).
- **Show uncertainty**: error bars, confidence bands.
- **Don't cherry-pick time ranges** without disclosure.
- **Log scales** must be labeled — they compress differences.

### Clarity
- **One message per chart** — title states the takeaway:
  "Revenue grew 23% QoQ" not "Revenue".
- **Direct labeling** > legends when possible.
- **Color**: one accent color for focus, grays for context; colorblind-safe
  palettes (avoid red-green pairs).
- **Remove chart junk**: 3D effects, gridlines on every tick, decorative
  gradients.

### Accessibility
- Patterns/textures alongside color (8% of men are colorblind).
- Sufficient contrast; don't encode meaning in color alone.
- Alt text describing the finding, not the chart type.

## Dashboard design

- **Above the fold**: the 3-5 metrics leadership checks daily.
- **Progressive detail**: summary → drill-down → raw data.
- **Consistent time ranges** across tiles (or clearly labeled exceptions).
- **Filters global to the page**, visible and resettable.
- **Empty/loading/error states designed**, not defaulted.

## Tools

- Python: matplotlib (control), seaborn (stats), plotly (interactive).
- SQL-native: Metabase, Superset, Lightdash.
- Notebooks for exploration; production dashboards for monitoring.

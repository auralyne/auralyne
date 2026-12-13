---
name: Data Quality
description: Ensure data trustworthiness: validation rules, anomaly detection, lineage, and quality SLAs.
version: 1.0.0
author: Auralyne
tags: []
---

# Data Quality

## Purpose
Make data trustworthy — bad data silently corrupts every downstream decision.

## Quality dimensions

| Dimension | Question | Test |
|-----------|----------|------|
| Accuracy | Is it correct? | Reconciliation vs. source |
| Completeness | Is anything missing? | Null rates, row counts |
| Consistency | Do copies agree? | Cross-system checks |
| Timeliness | Is it fresh enough? | Freshness SLA per dataset |
| Uniqueness | Any duplicates? | Unique constraints/tests |
| Validity | Does it match schema? | Type/range/format checks |

## Quality as code (dbt tests)

```yaml
models:
  - name: fct_orders
    columns:
      - name: order_id
        tests: [unique, not_null]
      - name: amount
        tests:
          - not_null
          - dbt_utils.accepted_range:
              min_value: 0
              max_value: 1000000
      - name: customer_id
        tests:
          - relationships:
              to: ref('dim_customers')
              field: customer_id
```

## Freshness SLAs

```yaml
datasets:
  - name: orders_mart
    sla:
      freshness: 15m        # must update every 15 min
      completeness: 99.9%   # row count within 0.1% of expected
    alert:
      on_breach: pagerduty
```

## Anomaly detection

- **Volume anomalies**: row count deviates >3σ from trailing average.
- **Distribution anomalies**: column stats drift (evidently/Great Expectations).
- **Schema anomalies**: new columns, type changes — alert, don't auto-accept.

## Lineage

Track where data comes from and goes to:

```
raw.orders → stg_orders → int_order_items → fct_orders → dashboard_revenue
```

When a number looks wrong, lineage tells you which upstream job to inspect.
Tools: OpenLineage, Marquez, dbt docs, DataHub.

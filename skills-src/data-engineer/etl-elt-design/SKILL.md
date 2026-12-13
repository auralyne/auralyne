---
name: ETL/ELT Design
description: Design extract-transform-load pipelines: batch and ELT patterns, orchestration, and transformation logic.
version: 1.0.0
author: Auralyne
tags: []
---

# ETL/ELT Design

## Purpose
Move data from sources to destinations reliably — the plumbing of data
engineering.

## ETL vs. ELT

| Aspect | ETL | ELT |
|--------|-----|-----|
| Transform location | Before loading (staging) | After loading (warehouse) |
| Best for | Complex transforms, legacy warehouses | Modern cloud warehouses |
| Tools | Airflow + Spark/dbt | dbt, BigQuery, Snowflake |

Modern default: **ELT** — load raw, transform in the warehouse where compute
is cheap and data stays queryable.

## Pipeline stages

### 1. Extract
```python
# Checkpointed extractor — resumable, idempotent
class OrderExtractor:
    def __init__(self, source, checkpoint_table):
        self.source = source
        self.checkpoint = self.load_checkpoint()

    def extract(self):
        rows = self.source.fetch_since(self.checkpoint)
        for row in rows:
            yield transform_raw(row)
        self.save_checkpoint(rows[-1]['id'])
```

Rules: paginate, checkpoint, retry with backoff, never lose data silently.

### 2. Load
- **Full refresh**: small tables, simplest correctness.
- **Incremental**: `WHERE updated_at > last_run` — the common case.
- **CDC**: every change captured — the gold standard for correctness.
- **Upsert/merge**: idempotent loads keyed on natural keys.

### 3. Transform (dbt style)
```sql
-- stg: clean and rename, minimal logic
-- int: business logic joins
-- mart: consumption-ready aggregates
```

Layered architecture: staging → intermediate → marts. Each layer documented,
tested, and owned.

## Orchestration

```python
# Airflow DAG sketch
with DAG('daily_orders', schedule='@daily') as dag:
    extract = PythonOperator(task_id='extract', python_callable=extract_orders)
    load = SnowflakeOperator(task_id='load', sql='COPY INTO ...')
    transform = DbtRunOperation(task_id='transform', args=['build'])
    test = DbtTestOperator(task_id='test')

    extract >> load >> transform >> test
```

Orchestration provides: scheduling, dependency management, retries, alerting,
backfills, lineage.

## Anti-patterns

- Transforming in the extractor (mixing concerns).
- No watermark/checkpoint → full scans every run.
- Silent failures: pipeline "succeeds" with 0 rows.
- Untested SQL transforms — dbt tests are not optional.

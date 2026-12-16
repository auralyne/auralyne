---
name: Data Lakes & Warehouses
description: Design lakehouse and warehouse architectures: storage formats, partitioning, cataloging and query performance.
version: 1.0.0
author: Auralyne
tags: []
---

# Data Lakes & Warehouses

## Purpose
Choose and operate the right storage architecture for analytical workloads.

## Architecture landscape

### Data lake (object storage)
- Raw files in S3/GCS/Azure Blob.
- Cheap, unlimited scale, but no ACID, no schema enforcement.
- Needs a table format to be usable.

### Data warehouse (provisioned)
- Snowflake, BigQuery, Redshift, Databricks SQL.
- Fast SQL, managed, but expensive at rest, vendor-coupled.

### Lakehouse (modern default)
- Iceberg / Delta Lake / Hudi tables on object storage.
- ACID transactions, schema evolution, time travel, partition pruning.
- Combines lake cost with warehouse usability.

## Table format essentials (Iceberg)

```sql
CREATE TABLE events (
    event_id STRING,
    user_id STRING,
    event_type STRING,
    ts TIMESTAMP
)
PARTITIONED BY (days(ts), bucket(16, user_id))
TBLPROPERTIES ('format-version'='2');
```

Key features:
- **Hidden partitioning**: query `WHERE ts >= ...` without knowing layout.
- **Schema evolution**: add/rename columns without rewriting data.
- **Time travel**: `SELECT ... VERSION AS OF` / `TIMESTAMP AS OF`.
- **Compaction**: small files merged in background jobs.

## Partitioning strategy

- Partition by **time** for time-series data (daily/monthly).
- Partition by **tenant/customer** for multi-tenant isolation.
- Avoid high-cardinality partitions (user_id as partition = millions of
  tiny files — use bucketing instead).
- Target file sizes ~256MB–1GB; run compaction when files fragment.

## Catalog & governance

- **Unity Catalog / Glue / Polaris**: table-level permissions, lineage.
- **Column-level masking** for PII.
- **Audit logging**: who queried what.

## Performance rules

- Cluster/bucket on join keys.
- Z-order / sort on frequent filter columns.
- Materialize hot aggregates as marts instead of scanning raw repeatedly.
- Cache aggressively — object storage latency is real.

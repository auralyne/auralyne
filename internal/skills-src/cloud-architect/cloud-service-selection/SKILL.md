---
name: Cloud Service Selection
description: Choose cloud services: compute, storage, database, networking options and trade-off analysis.
version: 1.0.0
author: Auralyne
tags: []
---

# Cloud Service Selection

## Purpose
Pick the right service for each workload — selection drives 80% of cloud
cost and reliability.

## Compute options

| Service | Model | Best for |
|---------|-------|----------|
| Lambda / Functions | Serverless, event-driven | Spiky, short tasks, glue code |
| ECS / EKS (containers) | Container orchestration | Microservices, steady load |
| EC2 / VMs | IaaS | Lift-and-shift, custom kernels |
| App Service / Cloud Run | PaaS containers | Simple web apps |
| Batch | Job scheduling | ETL, rendering, ML training |

Decision: serverless if avg utilization <20% or highly variable; containers
if steady-state and need control; VMs for legacy/exotic requirements.

## Storage classes

| Class | Use case | Cost |
|-------|----------|------|
| Object (S3 standard) | Active data, assets | $$ |
| Object (S3 IA/Glacier) | Archives, backups | $ → ¢ |
| Block (EBS) | Databases, boot volumes | $$ |
| File (EFS/FSx) | Shared filesystems, legacy apps | $$ |
| Cache (ElastiCache) | Sessions, hot data | $$$ |

Lifecycle policies: auto-tier data to cheaper classes — S3 standard → IA at
30d → Glacier at 90d is the classic pattern.

## Database selection

| Need | Options |
|------|---------|
| Relational, ACID | RDS/Aurora, Cloud SQL, Cloud SQL |
| Relational, serverless | Aurora Serverless, Supabase |
| NoSQL key-value | DynamoDB, Firestore, Cosmos DB |
| NoSQL document | DocumentDB, MongoDB Atlas |
| Wide-column | Cassandra, ScyllaDB |
| Time-series | Timestream, InfluxDB |
| Search/analytics | OpenSearch, BigQuery |

Postgres-compatible (Aurora, AlloyDB, Supabase) is the safe default —
ecosystem maturity, hiring pool, tooling.

## Networking

- **VPC**: isolated network perimeter — always use one.
- **Public vs private subnets**: load balancers public, compute private.
- **NAT Gateway**: outbound internet for private subnets (costs ~$30/mo+data).
- **VPC endpoints**: private access to AWS services without NAT.
- **Transit Gateway / peering**: multi-VPC/multi-account connectivity.

## Selection anti-patterns

- Choosing by brand familiarity, not workload fit.
- Ignoring egress/transfer costs in architecture diagrams.
- Newest service for everything — maturity matters for production.

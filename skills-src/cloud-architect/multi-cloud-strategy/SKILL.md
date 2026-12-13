---
name: Multi-Cloud Strategy
description: Design multi-cloud architectures: workload placement, portability patterns, and avoiding unnecessary complexity.
version: 1.0.0
author: Auralyne
tags: []
---

# Multi-Cloud Strategy

## Purpose
Decide WHEN and HOW to span multiple clouds — multi-cloud is expensive and
complex; use it deliberately.

## Legitimate reasons for multi-cloud

- **Best-of-breed**: specific service only exists on one cloud (e.g., BigQuery
  analytics + AWS compute).
- **Negotiating leverage**: avoid single-provider dependency.
- **Regulatory**: data residency requirements force specific regions/providers.
- **Acquisition**: inherited infrastructure on another cloud.
- **DR**: active-passive across providers for catastrophic failure.

## NOT reasons

- "Avoiding vendor lock-in" alone — abstraction layers cost more than lock-in.
- Redundancy for routine HA — multi-AZ/multi-region within one cloud is
  cheaper and simpler.
- Following fashion — most companies are better single-cloud + good
  architecture.

## Portability patterns

### Containerize everything
Docker + Kubernetes runs anywhere — your baseline portability layer.

### IaC abstraction
- Terraform/OpenTofu with provider-specific modules.
- Crossplane for Kubernetes-native multi-cloud management.
- Accept: 100% portability is a myth — databases, queues, IAM differ.

### Data portability
- Open formats: Parquet/Iceberg over proprietary tables.
- Standard SQL where possible.
- ETL pipelines that can re-platform (dbt abstracts warehouse SQL).

## Cost of multi-cloud

- Duplicate tooling, skills, security policies per cloud.
- Data transfer costs between clouds (expensive egress).
- Operational complexity: twice the dashboards, runbooks, on-call.
- Team needs expertise in BOTH clouds deeply.

## Recommendation framework

```
Single cloud + excellent architecture
    > multi-cloud for real requirements
    > multi-cloud for hypothetical future needs
```

Design for exit (documented, tested restore to another cloud) rather than
running everything everywhere.

---
name: Cost Allocation
description: Implement cost allocation: tagging strategies, chargeback models, and cost visibility for teams.
version: 1.0.0
author: Auralyne
tags: []
---

# Cost Allocation

## Purpose
Attribute every dollar to a team/service/product — accountability enables
optimization.

## Tagging strategy

Mandatory tags on every resource:

| Tag | Values | Purpose |
|-----|--------|---------|
| `env` | dev/staging/prod | Environment cost |
| `service` | api, worker, frontend | Service-level cost |
| `team` | payments, platform | Accountability |
| `cost-center` | cc-1234 | Finance mapping |
| `managed-by` | terraform, manual | Governance |

```hcl
# Enforce via provider default tags (AWS)
provider "aws" {
  default_tags {
    tags = {
      managed-by = "terraform"
      env        = var.environment
    }
  }
}
```

## Untagged resource handling

- Daily report: resources without required tags.
- Auto-tag where inferable (from name, parent resource).
- Escalate persistent untagged resources — usually forgotten/manual.

## Chargeback vs showback

- **Showback**: teams see costs, no money moves — good starting point.
- **Chargeback**: internal invoices — strong accountability, needs mature
  allocation data first.
- Start showback → iterate → chargeback only when allocation is trusted.

## Allocation methods

| Method | Accuracy | Complexity |
|--------|----------|------------|
| Direct tags | High | Low |
| Shared cost split (headcount, usage) | Medium | Medium |
| Activity-based | Highest | High |

Shared costs (network, security tooling): split by usage or headcount —
document the method.

## Cost anomaly workflow

1. Anomaly alert fires (spend > threshold).
2. Attribution: which tag/service drove the spike?
3. Owner notified with context.
4. Resolution: fix waste, or accept with justification logged.
5. Pattern review monthly — recurring anomalies = process gap.

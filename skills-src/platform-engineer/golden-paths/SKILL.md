---
name: Golden Paths
description: Create paved-road templates: opinionated service scaffolding with security, observability, and CI built in.
version: 1.0.0
author: Auralyne
tags: []
---

# Golden Paths

## Purpose
Encode best practices into defaults — the easiest path is also the correct
path.

## Anatomy of a golden path

```bash
$ platform new service payments --type=api

Created:
✓ GitHub repo (from template)
✓ Terraform module (VPC, RDS, secrets wired)
✓ CI pipeline (test → lint → build → security scan → deploy)
✓ Monitoring (dashboards, alerts, SLO tracking)
✓ Service catalog entry (Backstage)
✓ On-call rotation membership
✓ Documentation skeleton

Next: git clone && cd payments && make dev
```

## What must be baked in

### Security (non-negotiable defaults)
- Non-root containers, read-only FS.
- NetworkPolicies default-deny.
- Secrets via vault injection, never env files.
- Dependency scanning + image scanning in CI.
- RBAC least-privilege service account.

### Observability (automatic)
- Structured logging with trace IDs.
- /metrics endpoint + ServiceMonitor.
- Standard dashboards generated.
- Alert routing to team channel.

### Operations
- Health/readiness endpoints.
- Graceful shutdown handling.
- Runbook template.
- Deploy pipeline with canary option.

## Escape hatches

Golden paths fail when they can't accommodate real needs:

- Document the escape: "need something different? Here's how."
- Provide advanced templates, not just the default.
- Review exceptions quarterly — promote common escapes into the golden path.

## Measuring golden path success

- % of new services using template.
- Time-to-production for new services.
- Security scan pass rate on first try.
- Services NOT using golden path — interview why.

---
name: Internal Developer Platform
description: Build IDPs: service catalog, self-service provisioning, golden paths, and developer portals.
version: 1.0.0
author: Auralyne
tags: []
---

# Internal Developer Platform

## Purpose
Productize internal infrastructure — developers self-serve instead of
filing tickets.

## Platform layers

```
┌─────────────────────────────────────┐
│  Experience Layer                   │
│  Portal (Backstage), CLI, docs      │
├─────────────────────────────────────┤
│  Service Layer                      │
│  DB provisioning, queues, caches,   │
│  environments, feature flags        │
├─────────────────────────────────────┤
│  Foundation Layer                   │
│  K8s, networking, IAM, secrets,     │
│  observability, CI/CD               │
└─────────────────────────────────────┘
```

## Self-service catalog

What developers request → what platform provides:

| Request | Self-service equivalent |
|---------|------------------------|
| New service | `platform new` template → repo+infra+CI in minutes |
| Database | Terraform module PR → reviewed, auto-provisioned |
| Staging env | `platform env create staging` |
| Secrets | Write to vault path → auto-injected |
| Monitoring | Auto-instrumented via service template |
| On-call | Auto-added to rotation on service creation |

## Golden path template contents

A service template should produce:

```
service-repo/
├── src/                  # app code
├── infra/                # Terraform module for the service
├── .github/workflows/    # CI: test, lint, build, deploy
├── Dockerfile
├── catalog-info.yaml     # Backstage registration
├── monitoring/           # dashboards + alerts as code
└── README.md             # generated docs
```

## Adoption strategy

1. **Start with pain**: automate the top-3 developer complaints.
2. **Dogfood**: platform team uses own tools.
3. **Office hours**: unblock early adopters personally.
4. **Measure**: track usage; deprecate unused platform features.
5. **Iterate quarterly**: platform roadmap driven by developer feedback.

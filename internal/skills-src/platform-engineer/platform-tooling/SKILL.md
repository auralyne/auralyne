---
name: Platform Tooling
description: Build platform tools: CLIs, APIs, automation scripts, and internal services that multiply developer productivity.
version: 1.0.0
author: Auralyne
tags: []
---

# Platform Tooling

## Purpose
Tools that remove friction at scale — a good CLI saves thousands of hours
across a team.

## Tool categories

### CLI tools
```bash
platform service create     # scaffold + provision
platform deploy staging     # deploy current branch
platform logs -f            # aggregated logs across services
platform db connect prod    # bastion-proxied DB access
platform secrets set KEY    # vault-backed secret management
```

CLI design principles:
- **Discoverable**: `platform --help` shows everything.
- **Composable**: pipe-friendly output (JSON flag).
- **Safe by default**: prod actions require confirmation or dry-run flag.
- **Fast**: sub-second response for common ops.

### Internal APIs
- Service provisioning endpoints (POST /services → creates repo+infra).
- Catalog API (service metadata, ownership, dependencies).
- Auth via team SSO — no separate credentials.

### Automation glue
- GitHub Actions reusable workflows for standard pipelines.
- Scheduled jobs: cert rotation, dependency updates, cost reports.
- Webhook handlers: repo created → register in catalog + provision defaults.

## Build vs. buy

| Capability | Build | Buy |
|------------|-------|-----|
| Service catalog | Backstage (open source) | OpsLevel, Cortex |
| CI/CD | GitHub Actions | — (already have) |
| Feature flags | OpenFeature/Unleash | LaunchDarkly |
| Secrets | Vault, AWS SM | 1Password Connect |
| Internal auth | OAuth2/OIDC | WorkOS, Auth0 |

Buy commodity, build differentiating — your golden paths and workflows are
the differentiator.

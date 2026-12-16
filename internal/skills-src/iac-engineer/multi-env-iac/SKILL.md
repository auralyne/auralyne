---
name: Multi-Env Iac
description: Manage multiple environments: workspace patterns, environment promotion, and configuration management.
version: 1.0.0
author: Auralyne
tags: []
---

# Multi-Env IaC

## Purpose
Manage dev/staging/prod consistently — environments differ in config, not
architecture.

## Environment structure

```
infrastructure/
├── modules/              # shared components
│   ├── vpc/
│   ├── eks/
│   └── database/
├── environments/
│   ├── dev/
│   │   ├── main.tf       # calls modules with dev vars
│   │   ├── variables.tf
│   │   ├── terraform.tfvars
│   │   └── backend.tf    # separate state!
│   ├── staging/
│   └── prod/
└── global/               # shared: DNS, certs, IAM roles
```

## Environment differences via variables

```hcl
# environments/dev/terraform.tfvars
environment     = "dev"
vpc_cidr        = "10.1.0.0/16"
instance_count  = 1
db_instance_class = "db.t3.micro"
enable_monitoring = false

# environments/prod/terraform.tfvars
environment     = "prod"
vpc_cidr        = "10.3.0.0/16"
instance_count  = 6
db_instance_class = "db.r6g.xlarge"
enable_monitoring = true
```

Same modules, different values — architecture stays identical.

## Promotion workflow

```
PR → plan dev → apply dev → test → 
PR → plan staging → apply staging → UAT →
PR → plan prod (REVIEW!) → apply prod
```

- Code reviewed once, applied through environments.
- Prod plans require approval (CODEOWNERS, required reviewers).
- Never apply dev-only hacks to prod — fix the module instead.

## Backend separation

Each env gets own state:
```hcl
# environments/prod/backend.tf
key = "prod/eks/terraform.tfstate"
# environments/dev/backend.tf
key = "dev/eks/terraform.tfstate"
```

Separate state = blast radius isolation — dev experiments can't touch prod.

## Configuration management

For app config (not infrastructure), use:
- ConfigMaps/Secrets (K8s).
- AWS AppConfig / Parameter Store.
- Environment-specific config files in app repo.

Keep infra config (Terraform) separate from app config — different lifecycles.

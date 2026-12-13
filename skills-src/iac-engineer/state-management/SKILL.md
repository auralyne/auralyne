---
name: State Management
description: Manage Terraform state: remote backends, locking, drift detection, and safe state operations.
version: 1.0.0
author: Auralyne
tags: []
---

# State Management

## Purpose
Terraform state is the mapping between code and reality — losing or
corrupting it is the most dangerous IaC failure.

## Backend options

| Backend | Locking | Best for |
|---------|---------|----------|
| S3 + DynamoDB | Yes | AWS-native, simple |
| Terraform Cloud/HCP | Yes | Team features, policy enforcement |
| Azure Blob + lease | Yes | Azure-native |
| GCS | Yes | GCP-native |
| Local | No | prototyping ONLY |

## S3 backend setup

```hcl
terraform {
  backend "s3" {
    bucket         = "my-tf-state"
    key            = "network/vpc.tfstate"
    region         = "us-east-1"
    dynamodb_table = "terraform-state-lock"
    encrypt        = true
  }
}
```

Prerequisites: versioned bucket, encryption enabled, DynamoDB table for
locking, least-privilege IAM.

## State safety rules

1. **Remote state always** — never local in team/production.
2. **Encrypt** — state contains secrets (DB passwords, keys).
3. **Lock** — prevent concurrent applies.
4. **Backup** — versioning + lifecycle policy on state bucket.
5. **Access control** — state bucket is crown-jewel access.

## State operations

```bash
# Move resource address in state (after refactoring code)
terraform state mv aws_instance.old_name aws_instance.new_name

# Stop managing resource (keep it running)
terraform state rm aws_instance.legacy

# Import existing infrastructure
terraform import aws_instance.web i-0123456789abcdef0

# Refresh state from reality (detect drift)
terraform refresh
```

## Drift detection

```bash
# In CI, daily:
terraform plan -detailed-exitcode -no-color
# Exit 2 = changes pending or drift → alert
```

Drift sources: console changes, auto-scaling events, manual hotfixes,
other IaC tools, cloud provider changes.

Response: either `terraform import`/update code to match reality, or
`terraform apply` to enforce code — decide deliberately, document why.

## Workspace state isolation

Each workspace = separate state file. Use for:
- Environment separation (dev/staging/prod in same config).
- Component separation (network/state vs app/state in same env).

```bash
terraform workspace new prod
terraform workspace select prod
terraform apply  # writes to prod state only
```

## Disaster recovery

- State bucket versioning → restore previous state version.
- `terraform state pull` → backup before risky operations.
- Document recovery runbook: worst case = import all resources manually
  (painful — prevent via backups).

---
name: Cloud Security
description: Secure cloud infrastructure: IAM, network segmentation, encryption, secrets, and compliance.
version: 1.0.0
author: Auralyne
tags: []
---

# Cloud Security

## Purpose
Secure cloud infrastructure — shared responsibility means YOUR config is
the attack surface.

## Shared responsibility model

| Layer | Provider secures | You secure |
|-------|------------------|------------|
| Physical | Datacenters, hardware | — |
| Network | Fabric, hypervisor | VPC config, security groups |
| Compute | Host OS | Guest OS, app, patches |
| Data | Storage encryption (option) | Your encryption keys, access |
| Identity | IAM service | Your policies, MFA |

## IAM best practices

- **Least privilege**: start with deny, grant minimum.
- **No long-lived keys**: roles/instance profiles over access keys.
- **MFA everywhere**: especially root/admin accounts.
- **Permission boundaries**: cap maximum permissions a role can have.
- **Access Analyzer**: find resources shared externally.
- **Regular access reviews**: remove stale permissions quarterly.

```json
// Bad: wildcard admin
{ "Effect": "Allow", "Action": "*", "Resource": "*" }

// Good: scoped permissions
{
  "Effect": "Allow",
  "Action": ["s3:GetObject", "s3:ListBucket"],
  "Resource": ["arn:aws:s3:::my-bucket", "arn:aws:s3:::my-bucket/*"]
}
```

## Network security

- **Security groups**: least-privilege ingress/egress rules.
- **Private subnets**: compute never directly internet-facing.
- **NACLs**: subnet-level stateless filtering (secondary layer).
- **WAF**: filter malicious HTTP traffic at edge.
- **VPC Flow Logs**: audit all network traffic.
- **No 0.0.0.0/0 ingress** except explicitly public services.

## Data protection

- **Encryption at rest**: enabled by default on most services — verify.
- **Encryption in transit**: TLS everywhere, certificate management.
- **KMS**: customer-managed keys for regulated data.
- **Secrets**: Secrets Manager/Parameter Store — never env vars in plain text,
  never in code.
- **Backups**: encrypted, access-controlled, tested restores.

## Compliance alignment

| Framework | Key requirements |
|-----------|------------------|
| SOC 2 | Access controls, monitoring, incident response |
| GDPR | Data residency, right-to-erasure, DPA |
| HIPAA | Encryption, audit logs, BAAs |
| PCI DSS | Cardholder data isolation, scanning |

Use CSPM tools (Security Hub, Wiz, Prisma) — manual audits don't scale.

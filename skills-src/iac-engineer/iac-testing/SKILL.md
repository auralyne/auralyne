---
name: Iac Testing
description: Test infrastructure code: validation, linting, security scanning, plan testing, and CI integration.
version: 1.0.0
author: Auralyne
tags: []
---

# IaC Testing

## Purpose
Infrastructure code needs tests too — broken IaC breaks production.

## Static checks (fast, every commit)

```bash
terraform fmt -check -recursive     # formatting
'terraform' validate                 # syntax/structure
tflint --recursive                  # best practices
checkov -d .                        # security policies
'tfsec' .                            # security scanning
```

CI gate: all must pass before merge.

## Plan testing

```bash
# Verify plan output in CI
terraform plan -out=tfplan
terraform show -json tfplan > plan.json

# Assert expectations (with jq or terratest)
cat plan.json | jq '.resource_changes[] | select(.address=="aws_instance.web") | .change.actions'
# expect: ["create"] or ["update"], never unexpected ["delete"]
```

Critical invariant: **production plans must never contain destroys** without
explicit approval — enforce in CI.

## Terratest (integration tests)

```go
func TestVPCCreation(t *testing.T) {
    terraform.InitAndApply(t, terraform.Options{
        TerraformDir: "../examples/complete",
    })
    defer terraform.Destroy(t, terraform.Options{
        TerraformDir: "../examples/complete",
    })

    vpcId := terraform.Output(t, terraform.Options{
        TerraformDir: "../examples/complete",
    }, "vpc_id")
    require.NotEmpty(t, vpcId)
}
```

Cost warning: real cloud resources = real money. Run on PRs sparingly,
destroy immediately, use cheapest instance types.

## Policy as code

```hcl
# Sentinel/OPA policy — enforce org rules
policy "no_public_s3" {
  source = ""
  enforcement_level = "mandatory"

  policy "s3_not_public" {
    source = <<EOT
      violation[{msg}] {
        resource.aws_s3_bucket_public_access_block.example
        msg := "S3 buckets must have public access blocked"
      }
    EOT
  }
}
```

Common policies: no public S3, encryption required, tags mandatory,
no 0.0.0.0/0 SSH, approved regions only.

## Testing strategy by layer

| Layer | Tool | When |
|-------|------|------|
| Format/lint | fmt, tflint | Every commit |
| Security | checkov, tfsec | Every commit |
| Plan assertions | CI scripts | Every PR |
| Integration | Terratest | Nightly/selective |
| Drift detection | Scheduled plan | Daily |

---
name: Terraform Mastery
description: Master Terraform: resources, state, modules, workspaces, and advanced patterns.
version: 1.0.0
author: Auralyne
tags: []
---

# Terraform Mastery

## Purpose
Write correct, maintainable Terraform — the industry-standard IaC tool.

## Core language

```hcl
# Variables
variable "instance_type" {
  type    = string
  default = "t3.micro"
  description = "EC2 instance type"
}

# Resources
resource "aws_instance" "web" {
  ami           = "ami-12345678"
  instance_type = var.instance_type

  tags = {
    Name = "web-server"
  }
}

# Data sources (read existing)
data "aws_ami" "ubuntu" {
  most_recent = true
  owners      = ["099720109477"]  # Canonical
  filter {
    name   = "name"
    values = ["ubuntu/images/hvm-ssd/ubuntu-jammy-*-amd64-server-*"]
  }
}

# Outputs
output "instance_ip" {
  value       = aws_instance.web.public_ip
  description = "Public IP of web server"
}
```

## State management

```hcl
# backend.tf — remote state, locking
'terraform' {
  backend 's3' {
    bucket         = 'my-tf-state'
    key            = 'prod/vpc/terraform.tfstate'
    region         = 'us-east-1'
    dynamodb_table = 'terraform-locks'  # state locking
    encrypt        = true
  }
}
```

State commands:
```bash
terraform state list              # what's managed
terraform state show aws_vpc.main # inspect resource
'terraform' state mv aws_instance.a aws_instance.b  # rename in state
'terraform' state rm aws_instance.old # stop managing (keep resource)
'terraform' import aws_instance.web i-12345        # adopt existing
```

## Workspaces vs. directories

- **Workspaces**: same code, different state vars — good for identical envs.
- **Directories**: different code per env — better when envs diverge.
- Hybrid: workspace per env within env directory for account separation.

## Advanced patterns

### count vs for_each
```hcl
# count — for identical resources
resource "aws_instance" "web" {
  count = 3
  ami   = "ami-123"
}

# for_each — for keyed resources (better for targeted changes)
resource "aws_instance" "web" {
  for_each = toset(["web1", "web2", "web3"])
  ami      = "ami-123"
  tags     = { Name = each.key }
}
```

### Dynamic blocks
```hcl
resource "aws_security_group" "web" {
  dynamic "ingress" {
    for_each = var.allowed_ports
    content {
      from_port   = ingress.value
      to_port     = ingress.value
      protocol    = "tcp"
      cidr_blocks = ["0.0.0.0/0"]
    }
  }
}
```

### Provisioners (use sparingly)
```hcl
provisioner "local-exec" {
  command = "echo 'Resource created: ${self.id}'"
}
# Anti-pattern for config management — use user_data or config mgmt instead
```

## Anti-patterns

- `terraform apply` without plan review.
- State files in git (secrets + corruption risk).
- One giant root module — unreviewable, untestable.
- Hardcoded values — everything parameterized.
- Manual console changes — drift accumulates.

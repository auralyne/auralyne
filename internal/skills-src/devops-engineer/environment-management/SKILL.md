---
name: Environment Management
description: Manage environments: development, staging, production configuration, secrets, and infrastructure.
version: 1.0.0
author: Auralyne
tags: []
---

# Environment Management

## Purpose
Manage different deployment environments — dev, staging, prod — with
appropriate configuration and isolation.

## Environment types

### Development
- **Purpose**: Local development, experimentation.
- **Access**: Developers only.
- **Data**: Test/synthetic data.
- **Config**: Debug mode, verbose logging, hot reload.

### Staging
- **Purpose**: Pre-production testing, QA.
- **Access**: QA team, stakeholders.
- **Data**: Production-like (anonymized).
- **Config**: Production-like but with test endpoints.

### Production
- **Purpose**: Live users.
- **Access**: End users only.
- **Data**: Real user data.
- **Config**: Optimized, secure, monitored.

## Configuration management

### Environment-specific config
```yaml
# config/development.yaml
app:
  debug: true
  log_level: debug
  database_url: sqlite:///./dev.db
  api_url: http://localhost:3000

# config/staging.yaml
app:
  debug: false
  log_level: info
  database_url: postgresql://staging-db
  api_url: https://staging-api.example.com

# config/production.yaml
app:
  debug: false
  log_level: warn
  database_url: ${DATABASE_URL}  # From secret manager
  api_url: https://api.example.com
```

### Environment variables
```bash
# Development (.env)
APP_ENV=development
DEBUG=true
LOG_LEVEL=debug
DATABASE_URL=sqlite:///./dev.db

# Production (secret manager)
APP_ENV=production
DEBUG=false
LOG_LEVEL=warn
DATABASE_URL=postgresql://user:pass@prod-db
```

### Config validation
```python
from pydantic import BaseSettings, validator

class Settings(BaseSettings):
    app_env: str
    debug: bool
    database_url: str
    api_url: str

    @validator('app_env')
    def validate_env(cls, v):
        if v not in ['development', 'staging', 'production']:
            raise ValueError('Invalid environment')
        return v

    @validator('debug')
    def validate_debug(cls, v, values):
        if values['app_env'] == 'production' and v:
            raise ValueError('Debug must be false in production')
        return v

settings = Settings()
```

## Secrets management

### Never commit secrets
```bash
# .gitignore
.env
*.pem
*.key
secrets/
```

### Secret managers
- **AWS Secrets Manager**: managed secret storage.
- **HashiCorp Vault**: secrets management platform.
- **Azure Key Vault**: cloud secret storage.
- **Docker Secrets**: container secret management.

```python
# AWS Secrets Manager
import boto3

client = boto3.client('secretsmanager')
response = client.get_secret_value(SecretId='prod/api-key')
API_KEY = response['SecretString']
```

## Infrastructure as Code

### Terraform
```hcl
resource "aws_instance" "app" {
  ami           = "ami-12345678"
  instance_type = "t3.medium"

  tags = {
    Name = "auralyne-app"
    Env  = "production"
  }
}
```

### Kubernetes manifests
```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: auralyne
spec:
  replicas: 3
  selector:
    matchLabels:
      app: auralyne
  template:
    metadata:
      labels:
        app: auralyne
    spec:
      containers:
      - name: auralyne
        image: auralyne:latest
        env:
        - name: APP_ENV
          value: "production"
        - name: DATABASE_URL
          valueFrom:
            secretKeyRef:
              name: auralyne-secrets
              key: database-url
```

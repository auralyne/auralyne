---
name: Secret Management
description: Manage secrets securely: environment variables, secret stores, rotation, and preventing leaks.
version: 1.0.0
author: Auralyne
tags: []
---

# Secret Management

## Purpose
Protect sensitive data — API keys, passwords, tokens — from exposure.

## Secret storage

### Environment variables (basic)
```python
# Good: read from environment
API_KEY = os.environ.get('API_KEY')
if not API_KEY:
    raise ValueError("API_KEY environment variable not set")

# Bad: hardcoded
API_KEY = "sk-1234567890abcdef"  # NEVER DO THIS
```

### .env files (development)
```bash
# .env (NEVER commit this!)
API_KEY=sk-1234567890abcdef
DATABASE_URL=postgresql://user:pass@localhost/db
```

```python
# .env.example (commit this)
API_KEY=your_api_key_here
DATABASE_URL=postgresql://user:password@localhost/dbname
```

### Secret managers (production)
- **AWS Secrets Manager**: managed secret storage.
- **HashiCorp Vault**: secrets management platform.
- **Azure Key Vault**: cloud secret storage.
- **Docker Secrets**: container secret management.

```python
# AWS Secrets Manager example
import boto3

client = boto3.client('secretsmanager')
response = client.get_secret_value(SecretId='my-secret')
secret = json.loads(response['SecretString'])
API_KEY = secret['api_key']
```

## Secret rotation

### Why rotate?
- Limit damage from compromised secrets.
- Compliance requirements.
- Regular security hygiene.

### Rotation strategy
```python
# Support multiple secrets during rotation
API_KEYS = [
    os.environ.get('API_KEY_CURRENT'),
    os.environ.get('API_KEY_PREVIOUS'),  # For grace period
]

# Try current first, fallback to previous
def get_api_key():
    for key in API_KEYS:
        if key:
            return key
    raise ValueError("No API key configured")
```

## Preventing secret leaks

### 1. Never commit secrets
```bash
# .gitignore
.env
*.pem
*.key
secrets/
config/local.json
```

### 2. Scan for secrets
```bash
# Install and run
pip install detect-secrets
detect-secrets scan

# Or use git-secrets
git secrets --install
git secrets --register-aws
```

### 3. Don't log secrets
```python
# Bad: logging sensitive data
logger.info(f"API call with key: {api_key}")
logger.debug(f"Request headers: {headers}")  # May contain auth

# Good: redact sensitive data
def redact_secrets(data):
    if isinstance(data, dict):
        return {k: '[REDACTED]' if 'key' in k.lower() or 'token' in k.lower() else redact_secrets(v) for k, v in data.items()}
    return data

logger.info(f"API call: {redact_secrets(request_data)}")
```

### 4. Don't expose in errors
```python
# Bad: error message contains secret
raise ValueError(f"Invalid API key: {api_key}")

# Good: generic error message
raise ValueError("Invalid API key")
```

## Secret access patterns

### Lazy loading
```python
class Config:
    def __init__(self):
        self._api_key = None

    @property
    def api_key(self):
        if self._api_key is None:
            self._api_key = os.environ.get('API_KEY')
            if not self._api_key:
                raise ValueError("API_KEY not set")
        return self._api_key
```

### Dependency injection
```python
class APIClient:
    def __init__(self, api_key: str):
        self.api_key = api_key

# In main
api_client = APIClient(os.environ['API_KEY'])
```

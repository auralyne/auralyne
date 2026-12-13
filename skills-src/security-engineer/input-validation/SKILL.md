---
name: Input Validation
description: Validate and sanitize all input: type checking, length limits, format validation, and allowlisting.
version: 1.0.0
author: Auralyne
tags: []
---

# Input Validation

## Purpose
Never trust user input — validate everything at the boundary.

## Validation principles

### 1. Validate at the boundary
```python
# Bad: validation scattered throughout code
@app.route('/skills')
def create_skill():
    name = request.json.get('name')
    if not name:
        return error
    if len(name) > 100:
        return error
    # ... more validation
```

```python
# Good: centralized validation
from marshmallow import Schema, fields, validate

class SkillSchema(Schema):
    name = fields.Str(
        required=True,
        validate=[validate.Length(min=1, max=100)]
    )
    description = fields.Str(
        required=True,
        validate=[validate.Length(min=1, max=2000)]
    )
    tags = fields.List(
        fields.Str(),
        required=False,
        validate=[validate.Length(max=20)]
    )

@app.route('/skills', methods=['POST'])
def create_skill():
    try:
        data = SkillSchema().load(request.json)
    except ValidationError as e:
        return {'error': e.messages}, 400
    # data is now validated
```

### 2. Allowlist over blocklist
```python
# Bad: blocklist (blacklist)
BAD_CHARS = ['<', '>', '&', '"', "'"]
for char in BAD_CHARS:
    if char in user_input:
        return error

# Good: allowlist (whitelist)
ALLOWED_CHARS = set('abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 -_')
if not all(c in ALLOWED_CHARS for c in user_input):
    return error
```

### 3. Validate types and formats
```python
# Type validation
if not isinstance(user_id, int):
    return error

# Format validation
import re
EMAIL_REGEX = r'^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$'
if not re.match(EMAIL_REGEX, email):
    return error

# Range validation
if not (0 <= age <= 150):
    return error
```

## Common validation patterns

### String validation
```python
def validate_username(username):
    if not isinstance(username, str):
        return False, "Username must be a string"
    if len(username) < 3 or len(username) > 30:
        return False, "Username must be 3-30 characters"
    if not re.match(r'^[a-zA-Z0-9_-]+$', username):
        return False, "Username can only contain letters, numbers, underscores, hyphens"
    return True, None
```

### File upload validation
```python
def validate_file_upload(file):
    # Check file type
    allowed_types = {'image/png', 'image/jpeg', 'application/pdf'}
    if file.content_type not in allowed_types:
        return False, "Invalid file type"

    # Check file size
    max_size = 10 * 1024 * 1024  # 10MB
    if file.content_length > max_size:
        return False, "File too large"

    # Check file extension
    allowed_extensions = {'.png', '.jpg', '.pdf'}
    if not any(file.filename.endswith(ext) for ext in allowed_extensions):
        return False, "Invalid file extension"

    # Scan for malware (in production)
    # virus_scan(file)

    return True, None
```

### SQL injection prevention
```python
# Bad: string concatenation
query = f"SELECT * FROM users WHERE name = '{name}'"

# Good: parameterized query
query = "SELECT * FROM users WHERE name = ?"
cursor.execute(query, (name,))

# Or ORM
user = User.query.filter_by(name=name).first()
```

## Validation libraries

- **Python**: marshmallow, pydantic, cerberus.
- **JavaScript**: zod, joi, yup.
- **Rust**: serde, validator.
- **Go**: validator, go-playground.

## Anti-patterns

- **Client-side only validation**: always validate server-side too.
- **Blacklist validation**: use allowlists instead.
- **Trusting file extensions**: check actual file content (MIME type).
- **Ignoring validation errors**: log and alert on validation failures.

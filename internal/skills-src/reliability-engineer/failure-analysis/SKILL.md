---
name: Failure Analysis
description: Analyze failures: failure modes, root cause analysis, blast radius assessment, and learning from incidents.
version: 1.0.0
author: Auralyne
tags: []
---

# Failure Analysis

## Purpose
Understand failures systematically — learn from incidents, prevent
recurrence.

## Failure mode analysis (FMA)

### Identify failure modes
For each component, ask:
```markdown
## Component: Skill downloader

### Failure modes
1. **Network failure**: Can't reach GitHub
   - Impact: Can't download skills
   - Likelihood: Medium
   - Detection: Timeout errors
   - Recovery: Retry, use cache

2. **Corrupted download**: File integrity check fails
   - Impact: Installation fails
   - Likelihood: Low
   - Detection: SHA-256 mismatch
   - Recovery: Re-download

3. **Disk full**: Can't write files
   - Impact: Installation fails
   - Likelihood: Low
   - Detection: Write errors
   - Recovery: Free space, notify user

4. **Process crash**: Unexpected termination
   - Impact: Partial installation
   - Likelihood: Low
   - Detection: Process monitoring
   - Recovery: Rollback, restart
```

### Analyze dependencies
```
Skill downloader depends on:
- Network (GitHub API)
- File system (disk space)
- Hash library (SHA-256)
- Zip extractor

If network fails → downloader fails
If disk full → downloader fails
If hash library fails → downloader fails
If zip extractor fails → downloader fails
```

### Assess blast radius
How much is affected when component fails?
- Single user vs. all users.
- Single feature vs. entire system.
- Temporary vs. permanent.

## Root cause analysis (RCA)

### 5 Whys technique
```
Problem: Skill installation failed
Why? → Download failed
Why? → Network timeout
Why? → GitHub API slow
Why? → Rate limiting
Why? → Too many requests from same IP

Root cause: No rate limiting on our side
```

### Fishbone diagram
```
                    ┌─ People
        ┌───────────┼───────────┐
        │           │           │
   ┌────┴────┐  ┌───┴───┐  ┌───┴───┐
   │ Process │  │Technology│ Data │
   └─────────┘  └───────┘  └─────┘
```

Categories: People, Process, Technology, Environment, Materials, Measurement.

## Learning from failures

### Blameless postmortems
```markdown
## Postmortem: Skill catalog sync failure

### What happened
Catalog sync failed for 2 hours due to GitHub API rate limiting.

### Impact
- Users couldn't install new skills
- ~500 users affected
- 2 hours downtime

### Root cause
No rate limiting on our side, GitHub API has strict limits.

### What went well
- Monitoring detected issue quickly
- Workaround implemented within 30 minutes

### What went poorly
- No rate limiting implemented
- No fallback mechanism
- Poor error messages to users

### Action items
- [ ] Implement rate limiting (owner: backend, due: next week)
- [ ] Add fallback to cached catalog (owner: backend, due: next week)
- [ ] Improve error messages (owner: frontend, due: next sprint)
- [ ] Add rate limit monitoring (owner: devops, due: next month)
```

### Action items
- Specific, actionable tasks.
- Assigned owners.
- Due dates.
- Track completion.

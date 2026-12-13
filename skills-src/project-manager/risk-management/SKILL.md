---
name: Risk Management
description: Identify, assess, and mitigate project risks: probability-impact analysis, contingency planning, and escalation.
version: 1.0.0
author: Auralyne
tags: []
---

# Risk Management

## Purpose
Risks are future problems — managing them now is cheaper than firefighting
later.

## Risk identification sources

- Past project postmortems.
- Team knowledge ("what could go wrong?" sessions).
- External factors: dependencies, vendors, holidays, unknowns.
- Technical unknowns: "we've never done X before."

## Risk register format

```markdown
| ID | Risk | Likelihood (1-5) | Impact (1-5) | Score | Mitigation | Contingency | Owner |
|----|------|------------------|--------------|-------|------------|-------------|-------|
| R1 | GitHub API rate limits block sync | 3 | 3 | 9 | Cache aggressively, batch requests | Manual sync trigger | Backend |
| R2 | Zip format edge cases break install | 4 | 4 | 16 | Extensive test corpus | Fallback manual install | Backend |
| R3 | Release timeline slips | 3 | 4 | 12 | Weekly milestone reviews | Descope non-critical features | PM |
```

Score = likelihood × impact. Top scores get attention first.

## Mitigation vs contingency

- **Mitigation**: reduce probability or impact BEFORE it happens.
- **Contingency**: plan for when it happens anyway.

Both needed: mitigation lowers risk, contingency limits damage.

## Risk review cadence

- **Weekly**: review register, add new risks, update scores.
- **Per milestone**: deep review before go/no-go.
- **Post-incident**: every surprise becomes a registered risk pattern.

## Escalation

Define upfront: "risk score >15 escalates to stakeholder within 24h." Risk
visibility early = more options; late = only damage control.

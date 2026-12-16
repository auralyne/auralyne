---
name: Feature Prioritization
description: Prioritize features: RICE scoring, MoSCoW, cost of delay, and stakeholder alignment.
version: 1.0.0
author: Auralyne
tags: []
---

# Feature Prioritization

## Purpose
Say no to good ideas so you can say yes to great ones — prioritization is
the core PM skill.

## RICE scoring

```python
def rice(reach, impact, confidence, effort_person_months):
    # impact: 3=massive, 2=high, 1=medium, 0.5=low, 0.25=minimal
    # confidence: 100%=high, 80%=medium, 50%=low
    return (reach * impact * (confidence/100)) / effort_person_months

# Example: catalog search
# reach=500 users/mo, impact=1, confidence=80%, effort=1mo
# score = (500 * 1 * 0.8) / 1 = 400
```

RICE weaknesses: reach estimation is fuzzy, ignores dependencies and
strategic value. Use as input, not gospel.

## Cost of Delay

```
CD3 = (User Business Value × Time Criticality × Risk Reduction/Opportunity Enablement) / Duration
```

Prioritize by cost-of-delay ÷ duration — WSJF (SAFe). Best when comparing
features of different sizes fairly.

## MoSCoW for releases

```
Must: catalog works end-to-end (no release without it)
Should: search, filters (important, workarounds exist)
Could: skill ratings, recommendations (nice)
Won't: user skill publishing (next quarter)
```

## Prioritization anti-patterns

- **HiPPO**: senior voice wins regardless of evidence.
- **Squeaky wheel**: loudest stakeholder, not most valuable feature.
- **No cost of NOT building**: every "no" frees capacity — quantify it.
- **Prioritizing by effort alone**: easy+low-value beats hard+high-value
  wrongly.
- **Annual roadmaps set in stone**: revisit quarterly with new data.

## Alignment techniques

- Show the framework + scores, not just the conclusion.
- Include the "what we're NOT doing" list — makes trade-offs visible.
- Review priorities monthly — new information changes math.

---
name: Feature Exploration
description: Explore feature possibilities: user journeys, pain points, opportunities, and feature ideation.
version: 1.0.0
author: Auralyne
tags: []
---

# Feature Exploration

## Purpose
Discover feature opportunities — look beyond obvious solutions.

## User journey mapping

Map the complete user experience:

```markdown
## User journey: Install skill from catalog

### Awareness
- User discovers Auralyne has skill catalog
- User hears about useful skills

### Consideration
- User browses catalog
- User reads skill descriptions
- User checks compatibility

### Decision
- User decides to install skill X
- User clicks install button

### Action
- Download starts
- Progress indicator shows
- Installation completes

### Post-action
- Skill appears in list
- User tries skill
- User provides feedback
```

### Identify pain points
At each stage, ask:
- What frustrates users?
- Where do they drop off?
- What workarounds do they use?
- What would delight them?

### Find opportunities
Pain points → feature ideas:
- "Can't find skills" → search, filters, recommendations.
- "Don't know which to install" → curated collections, ratings.
- "Install is slow" → progress indicator, background install.
- "No updates" → auto-update, update notifications.

## Feature ideation techniques

### Jobs to be done
What is user trying to accomplish?
- "When I want to [job], help me [solution] so I can [outcome]."

Example: "When I want to extend my AI assistant, help me install skills
so I can customize its capabilities."

### Opportunity solution tree
```
Outcome: Increase skill adoption
├── Discovery
│   ├── Better search
│   ├── Curated collections
│   └── Skill recommendations
├── Evaluation
│   ├── Skill ratings
│   ├── Preview before install
│   └── Skill comparisons
└── Installation
    ├── One-click install
    ├── Background install
    └── Auto-update
```

### Adjacent features
What features are adjacent to existing ones?
- Have: skill catalog → Add: skill dependencies.
- Have: MCP connectors → Add: skill-MCP integration.
- Have: local models → Add: skill-model recommendations.

## Feature evaluation

Before building, assess:
- **User value**: how many users benefit?
- **Business value**: does it support goals?
- **Feasibility**: can we build it?
- **Cost**: effort vs. impact.
- **Risk**: what could go wrong?

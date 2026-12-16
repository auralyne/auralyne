---
name: Idea Generation
description: Generate technical ideas: brainstorming, SCAMPER, TRIZ, first principles, and adjacent possible thinking.
version: 1.0.0
author: Auralyne
tags: []
---

# Idea Generation

## Purpose
Generate creative technical solutions — quantity first, quality through
iteration.

## Brainstorming rules

1. **Defer judgment**: no criticism during generation.
2. **Quantity goal**: aim for 20+ ideas, not 3.
3. **Build on ideas**: "Yes, and..." not "Yes, but..."
4. **Time-box**: 15-30 minutes max.
5. **Diverse perspectives**: include different roles/expertise.

## SCAMPER technique

Apply to existing solutions:

- **S**ubstitute: What can be substituted?
  - "GitHub releases" → "What if we used IPFS?"

- **C**ombine: What can be combined?
  - "Catalog + marketplace" → "What if skills and models shared catalog?"

- **A**dapt: What can be adapted from elsewhere?
  - "Package managers (npm, cargo)" → "What if skills had semver?"

- **M**odify: What can be modified?
  - "JSON catalog" → "What if it was a database?"

- **P**ut to other uses: How else can it be used?
  - "Skill files" → "What if they were executable scripts?"

- **E**liminate: What can be eliminated?
  - "Remove version numbers" → "What if skills were always latest?"

- **R**everse: What if reversed?
  - "Push model (server → client)" → "What if client pulls?"

## TRIZ principles

Common principles for technical contradictions:

- **Segmentation**: divide into parts (microservices).
- **Merging**: combine functions (all-in-one tool).
- **Asymmetry**: change shape (different UI for mobile/desktop).
- **Dynamization**: make static dynamic (feature flags).
- **Prior action**: do work before needed (precompute, cache).
- **Continuity**: make uninterrupted (streaming vs batch).

## First principles thinking

Break down to fundamentals:

```
Problem: "How to distribute skills?"

First principles:
- Skills are files (Markdown + resources)
- Users need to discover them
- Users need to install them
- Users need updates

Solutions from first principles:
- File hosting (S3, GitHub)
- Discovery (search, catalog)
- Installation (download, extract, place)
- Updates (version check, download new)
```

## Adjacent possible

What becomes possible with small changes?

```
Current: Skill catalog with 50 official skills
Adjacent: Community skills, skill dependencies, skill templates,
          skill sharing, skill analytics
```

Each adjacent possibility is a potential feature.

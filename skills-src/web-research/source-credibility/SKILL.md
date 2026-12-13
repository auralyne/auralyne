---
name: Source Credibility
description: Evaluate source credibility: domain authority, bias detection, primary vs secondary sources, and citation hygiene.
version: 1.0.0
author: Auralyne
tags: []
---

# Source Credibility

## Purpose
Judge whether a source deserves trust — credibility determines how
much weight a claim gets.

## Source hierarchy

```
1. Primary: official docs, RFCs, specs, source code, papers
2. Secondary: reputable analysis, engineering blogs, conference talks
3. Tertiary: forums, SO answers, comments, social media
4. Unreliable: SEO farms, AI-content farms, anonymous claims
```

Prefer the highest tier that answers the question.

## Domain signals

| Domain type | Credibility |
|-------------|-------------|
| Official project/vendor docs | Very high |
| `.gov`, `.edu` research | High |
| Known engineering orgs (AWS, Google blogs) | Medium-high (check bias) |
| Independent expert blogs | Medium (check date, depth) |
| Stack Overflow | Medium (community-vetted but can be stale) |
| Random `.com` tutorials | Low-medium |
| Content farms / listicles | Low |

## Bias detection

Ask of every source:

- **Who benefits?** Vendor docs promote the product; that's fine for
  facts, suspect for comparisons.
- **What's the incentive?** Affiliate links, course sales, engagement
  farming.
- **What's missing?** Balanced pieces mention drawbacks; pure hype
  doesn't.
- **Author expertise?** Named expert with history > anonymous post.

## Version & date awareness

- Check publication/update date — tech moves fast.
- Check version references in content ("in v1..." vs "in v2...").
- Deprecated advice is worse than no advice.

## Citation hygiene

- Cite what you actually used: URL + what it supported.
- Don't cite a source for a claim it doesn't contain.
- When summarizing, keep claims traceable: "per [source], X".
- Mark unverified claims explicitly rather than laundering them
  through weak citations.

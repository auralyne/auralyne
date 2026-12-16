---
name: Visual Hierarchy
description: Organize visual elements to guide attention: size, color, position, whitespace and typography.
version: 1.0.0
author: Auralyne
tags: []
---

# Visual Hierarchy

## Purpose
Control what users see first, second, third — guide their attention to what
matters.

## Hierarchy techniques

### Size
Larger elements draw attention:
```css
/* Primary heading — largest */
.h1 { font-size: 2.5rem; font-weight: 700; }

/* Secondary heading — medium */
.h2 { font-size: 1.5rem; font-weight: 600; }

/* Body text — smallest */
.body { font-size: 1rem; font-weight: 400; }
```

### Color & contrast
High contrast = high attention:
```css
/* Primary action — high contrast */
.button-primary {
  background: #2563eb;
  color: white;
}

/* Secondary action — lower contrast */
.button-secondary {
  background: transparent;
  color: #2563eb;
  border: 1px solid #2563eb;
}
```

### Position
- **Top-left**: first attention (Western reading).
- **Center**: focal point for important content.
- **Edges**: navigation, secondary actions.

### Whitespace
Space creates grouping and emphasis:
```css
/* Related items grouped */
.group {
  display: flex;
  gap: 8px;  /* Tight grouping */
}

/* Separate groups */
.section {
  margin-bottom: 32px;  /* Generous spacing */
}
```

### Typography
Font weight, size, and style create hierarchy:
```css
/* Bold for emphasis */
strong { font-weight: 700; }

/* Italic for secondary */
em { font-style: italic; }

/* Uppercase for labels */
.label {
  text-transform: uppercase;
  font-size: 0.75rem;
  letter-spacing: 0.05em;
}
```

## Z-pattern and F-pattern

### Z-pattern (landing pages)
```
1. Top-left: Logo/brand
2. Top-right: Navigation/CTA
3. Bottom-left: Secondary info
4. Bottom-right: Primary CTA
```

### F-pattern (content-heavy pages)
```
1. Top horizontal scan
2. Down left side
3. Horizontal scan (shorter)
4. Down left side
```

## Application example

```html
<div class="card">
  <!-- High priority: title -->
  <h2 class="card-title">Install Skill</h2>

  <!-- Medium priority: description -->
  <p class="card-description">This skill helps you...</p>

  <!-- Low priority: metadata -->
  <span class="card-meta">v1.0.0 • 2.3 MB</span>

  <!-- High priority: action -->
  <button class="button-primary">Install</button>
</div>
```

```css
.card-title {
  font-size: 1.25rem;
  font-weight: 600;
  color: #1a1a1a;
}

.card-description {
  font-size: 0.875rem;
  color: #666;
  margin: 8px 0;
}

.card-meta {
  font-size: 0.75rem;
  color: #999;
}

.button-primary {
  background: #2563eb;
  color: white;
  font-weight: 600;
}
```

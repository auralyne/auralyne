---
name: Responsive Design
description: Build interfaces that work across devices: mobile-first CSS, fluid layouts, breakpoints, and touch optimization.
version: 1.0.0
author: Auralyne
tags: []
---

# Responsive Design

## Purpose
Create interfaces that adapt to any screen size — from 320px phones to 4K
desktops.

## Mobile-first approach

Start with mobile styles, enhance for larger screens:

```css
/* Base: mobile (320px+) */
.container {
  padding: 1rem;
  display: flex;
  flex-direction: column;
}

/* Tablet (768px+) */
@media (min-width: 768px) {
  .container {
    flex-direction: row;
    gap: 2rem;
  }
}

/* Desktop (1024px+) */
@media (min-width: 1024px) {
  .container {
    max-width: 1200px;
    margin: 0 auto;
  }
}
```

## Fluid layouts

### CSS Grid
```css
.skills-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 1.5rem;
}
```

### Flexbox
```css
.header {
  display: flex;
  flex-wrap: wrap;
  gap: 1rem;
  justify-content: space-between;
}
```

### Fluid typography
```css
font-size: clamp(1rem, 0.5rem + 2vw, 1.5rem);
```

## Breakpoint strategy

Common breakpoints:
- **320px**: small phones
- **768px**: tablets
- **1024px**: laptops
- **1440px**: desktops

But don't design FOR breakpoints — design fluid layouts that work everywhere,
use breakpoints only when fluid isn't enough.

## Touch optimization

- **Touch targets**: minimum 44×44px.
- **Spacing**: adequate space between interactive elements.
- **No hover-dependent UI**: provide tap alternatives.
- **Gesture support**: swipe, pinch where appropriate.

## Testing

- **Real devices**: browsers' device emulation is approximate.
- **Responsive testing tools**: Chrome DevTools, Responsively App.
- **Viewport meta tag**: `<meta name="viewport" content="width=device-width, initial-scale=1">`.

## Anti-patterns

- **Fixed widths**: `width: 1200px` breaks on smaller screens.
- **Desktop-first**: designing for desktop then "making it responsive" is
  harder than mobile-first.
- **Too many breakpoints**: 3-4 is enough — more creates maintenance burden.
- **Ignoring touch**: hover states don't work on touch devices.

---
name: Micro-interactions
description: Design subtle animations and transitions that provide feedback, guide users, and add delight.
version: 1.0.0
author: Auralyne
tags: []
---

# Micro-interactions

## Purpose
Small animations that make interfaces feel responsive and alive — every
interaction should feel considered.

## Principles

### Purposeful
Every animation has a reason:
- **Feedback**: confirm action was received.
- **Guidance**: direct attention to important elements.
- **Delight**: add personality without distraction.
- **Continuity**: show relationship between states.

### Subtle
- **Duration**: 200-300ms for most interactions.
- **Easing**: ease-out for entrances, ease-in for exits.
- **Distance**: small movements (4-8px), not dramatic.

### Consistent
Same interactions animate the same way everywhere.

## Common micro-interactions

### Button press
```css
.button {
  transition: transform 0.1s ease;
}
.button:active {
  transform: scale(0.98);
}
```

### Hover lift
```css
.card {
  transition: transform 0.2s ease, box-shadow 0.2s ease;
}
.card:hover {
  transform: translateY(-2px);
  box-shadow: 0 4px 12px rgba(0,0,0,0.1);
}
```

### Loading states
```css
/* Spinner */
@keyframes spin {
  to { transform: rotate(360deg); }
}
.spinner {
  animation: spin 1s linear infinite;
}

/* Skeleton */
.skeleton {
  background: linear-gradient(90deg, #f0f0f0 25%, #e0e0e0 50%, #f0f0f0 75%);
  background-size: 200% 100%;
  animation: shimmer 1.5s infinite;
}
@keyframes shimmer {
  to { background-position: -200% 0; }
}
```

### Success/error feedback
```css
/* Checkmark draw */
@keyframes draw-check {
  to { stroke-dashoffset: 0; }
}
.check-mark path {
  stroke-dasharray: 100;
  stroke-dashoffset: 100;
  animation: draw-check 0.3s ease-out forwards;
}

/* Error shake */
@keyframes shake {
  0%, 100% { transform: translateX(0); }
  25% { transform: translateX(-5px); }
  75% { transform: translateX(5px); }
}
.error-shake {
  animation: shake 0.3s ease-in-out;
}
```

### Page transitions
```css
/* Fade in */
@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}
.fade-in {
  animation: fadeIn 0.3s ease-out;
}

/* Slide in */
@keyframes slideIn {
  from { transform: translateY(10px); opacity: 0; }
  to { transform: translateY(0); opacity: 1; }
}
.slide-in {
  animation: slideIn 0.3s ease-out;
}
```

## Reduced motion

```css
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
  }
}
```

## Performance

- **Transform and opacity only**: GPU-accelerated, no layout thrashing.
- **Avoid animating**: width, height, top, left (causes reflow).
- **Use `will-change`**: hint browser about upcoming animations.
- **Keep animations short**: <300ms for interactions.

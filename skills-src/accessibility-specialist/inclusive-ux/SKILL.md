---
name: Inclusive Ux
description: Design inclusive UX: cognitive accessibility, neurodiversity, motor impairments, and universal design principles.
version: 1.0.0
author: Auralyne
tags: []
---

# Inclusive UX

## Purpose
Design for ALL users — including those with cognitive, motor, or
situational disabilities.

## Cognitive accessibility

### Clear language
- Simple vocabulary, short sentences.
- Define jargon and acronyms.
- Active voice, concrete examples.
- Consistent terminology.

### Predictable behavior
- Consistent navigation patterns.
- No unexpected changes (auto-playing media, pop-ups).
- Clear feedback for all actions.
- Undo/redo for destructive actions.

### Reduced cognitive load
- Chunk information into small steps.
- Progressive disclosure (show details on demand).
- Visual hierarchy guides attention.
- Error prevention over error correction.

## Motor accessibility

### Larger touch targets
```css
/* Minimum 44x44px */
button {
  min-width: 44px;
  min-height: 44px;
  padding: 12px 16px;
}
```

### Adequate spacing
```css
/* Space between interactive elements */
.button-group {
  display: flex;
  gap: 16px; /* Not 8px */
}
```

### Alternative input methods
- Voice control support.
- Switch access compatibility.
- Keyboard alternatives to complex gestures.

## Situational disabilities

### Temporary impairments
- One-handed use (holding baby, coffee).
- Noisy environment (can't hear audio).
- Bright sunlight (can't see screen).
- Slow connection (limited bandwidth).

### Design for situations
- Large touch targets help one-handed use.
- Captions help noisy environments.
- High contrast helps bright sunlight.
- Graceful degradation for slow connections.

## Universal design principles

1. **Equitable use**: useful to people with diverse abilities.
2. **Flexibility**: accommodates range of preferences.
3. **Simple and intuitive**: easy to understand.
4. **Perceptible information**: communicates effectively.
5. **Tolerance for error**: minimizes hazards.
6. **Low physical effort**: efficient and comfortable.
7. **Size and space**: appropriate for approach, reach, manipulation.

## Testing with diverse users

- Users with disabilities.
- Users with different devices.
- Users in different environments.
- Users with different skill levels.

## Inclusive design checklist

- [ ] Language is clear and simple.
- [ ] Navigation is predictable.
- [ ] Touch targets are large enough.
- [ ] Information isn't color-only.
- [ ] Errors are preventable and recoverable.
- [ ] Content works with assistive technologies.
- [ ] Design works in various situations.

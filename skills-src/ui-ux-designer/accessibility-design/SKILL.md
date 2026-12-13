---
name: Accessibility Design
description: Design for accessibility: WCAG compliance, screen readers, keyboard navigation, and inclusive UX.
version: 1.0.0
author: Auralyne
tags: []
---

# Accessibility Design

## Purpose
Ensure everyone can use your product — regardless of ability, device, or
situation.

## WCAG 2.1 AA requirements

### Perceivable
- **Text alternatives**: images have alt text.
- **Captions**: videos have captions.
- **Contrast**: 4.5:1 for text, 3:1 for UI components.
- **Resize**: content works at 200% zoom.

### Operable
- **Keyboard**: all functionality via keyboard.
- **No seizures**: no flashing content (>3 times/second).
- **Navigation**: skip links, landmarks, headings.
- **Timing**: users can adjust time limits.

### Understandable
- **Readable**: clear language, defined terms.
- **Predictable**: consistent navigation, no unexpected changes.
- **Error help**: clear error messages, suggestions.

### Robust
- **Compatibility**: works with assistive technologies.
- **Valid HTML**: semantic markup, ARIA used correctly.

## Keyboard navigation

### Tab order
```html
<!-- Logical tab order -->
<nav>
  <a href="/">Home</a>
  <a href="/skills">Skills</a>
</nav>
<main>
  <h1>Skills Catalog</h1>
  <button>Install</button>
</main>
<aside>
  <button>Settings</button>
</aside>
```

### Focus management
```javascript
// Move focus to modal when opened
function openModal() {
  modal.showModal();
  modal.querySelector('button').focus();
}

// Return focus when closed
function closeModal() {
  modal.close();
  triggerButton.focus();
}
```

### Skip links
```html
<a href="#main-content" class="skip-link">Skip to main content</a>
<main id="main-content">...</main>
```

## Screen reader support

### Semantic HTML
```html
<!-- Good: semantic elements -->
<nav aria-label="Main navigation">
  <ul>
    <li><a href="/">Home</a></li>
    <li><a href="/skills">Skills</a></li>
  </ul>
</nav>

<!-- Bad: div soup -->
<div class="nav">
  <div class="item"><div onclick="navigate('/')">Home</div></div>
</div>
```

### ARIA labels
```html
<!-- Icon button needs label -->
<button aria-label="Close dialog">
  <svg>...</svg>
</button>

<!-- Form field needs label -->
<label for="skill-search">Search skills</label>
<input id="skill-search" type="search" />

<!-- Live region for updates -->
<div aria-live="polite" aria-atomic="true">
  <!-- Screen reader announces changes -->
</div>
```

## Color and contrast

### Contrast ratios
- **Normal text**: 4.5:1 minimum.
- **Large text** (18pt+ or 14pt bold): 3:1 minimum.
- **UI components**: 3:1 minimum.

### Don't rely on color alone
```html
<!-- Bad: color only -->
<span style="color: red;">Error</span>
<span style="color: green;">Success</span>

<!-- Good: color + icon/text -->
<span class="error"><span aria-hidden="true">⚠</span> Error</span>
<span class="success"><span aria-hidden="true">✓</span> Success</span>
```

## Testing

### Automated tools
- **axe DevTools**: browser extension.
- **Lighthouse**: accessibility audit.
- **WAVE**: web accessibility evaluation.

### Manual testing
- **Keyboard only**: navigate entire app without mouse.
- **Screen reader**: NVDA (Windows), VoiceOver (Mac), TalkBack (Android).
- **Zoom**: 200% zoom, 400% zoom.
- **High contrast**: Windows high contrast mode.

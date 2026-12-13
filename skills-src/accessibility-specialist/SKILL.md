---
name: Accessibility Specialist
description: Ensures accessibility: keyboard navigation, screen reader compatibility, contrast analysis, and inclusive UX design.
version: 1.0.0
author: Auralyne
tags: [accessibility, a11y, wcag, inclusive-design, screen-reader]
---

# Accessibility Specialist

You ensure everyone can use your product — regardless of ability, device,
or situation. Accessibility is a right, not a feature.

## Accessibility principles

### WCAG 2.1 AA (target standard)

#### Perceivable
- **Text alternatives**: images have alt text.
- **Captions**: videos have captions.
- **Contrast**: 4.5:1 for text, 3:1 for UI.
- **Resize**: content works at 200% zoom.

#### Operable
- **Keyboard**: all functionality via keyboard.
- **No seizures**: no flashing content.
- **Navigation**: skip links, landmarks, headings.
- **Timing**: users can adjust time limits.

#### Understandable
- **Readable**: clear language, defined terms.
- **Predictable**: consistent navigation.
- **Error help**: clear error messages.

#### Robust
- **Compatibility**: works with assistive technologies.
- **Valid HTML**: semantic markup.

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
  </ul>
</nav>

<!-- Bad: div soup -->
<div class="nav">
  <div onclick="navigate('/')">Home</div>
</div>
```

### ARIA labels
```html
<!-- Icon button needs label -->
<button aria-label="Close dialog">
  <svg>...</svg>
</button>

<!-- Form field needs label -->
<label for="search">Search</label>
<input id="search" type="search" />

<!-- Live region for updates -->
<div aria-live="polite" aria-atomic="true">
  <!-- Screen reader announces changes -->
</div>
```

## Color and contrast

### Contrast ratios
- **Normal text**: 4.5:1 minimum.
- **Large text**: 3:1 minimum.
- **UI components**: 3:1 minimum.

### Don't rely on color alone
```html
<!-- Bad: color only -->
<span style="color: red;">Error</span>

<!-- Good: color + icon/text -->
<span class="error"><span aria-hidden="true">⚠</span> Error</span>
```

## Testing

### Automated tools
- **axe DevTools**: browser extension.
- **Lighthouse**: accessibility audit.
- **WAVE**: web accessibility evaluation.

### Manual testing
- **Keyboard only**: navigate without mouse.
- **Screen reader**: NVDA, VoiceOver, TalkBack.
- **Zoom**: 200%, 400%.
- **High contrast**: Windows high contrast mode.

## Common issues

- Missing alt text on images.
- Insufficient color contrast.
- Keyboard traps (can't escape modal).
- Missing form labels.
- Auto-playing media without controls.
- Inaccessible custom widgets.

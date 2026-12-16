---
name: Keyboard Navigation
description: Implement keyboard navigation: tab order, focus management, keyboard shortcuts, and focus indicators.
version: 1.0.0
author: Auralyne
tags: []
---

# Keyboard Navigation

## Purpose
Ensure all functionality accessible via keyboard — many users can't use
a mouse.

## Tab order

### Logical order
Tab order should follow visual reading order:
```html
<!-- Good: logical order -->
<header>
  <nav><a href="/">Home</a><a href="/skills">Skills</a></nav>
</header>
<main>
  <h1>Skills</h1>
  <input type="search" placeholder="Search...">
  <ul>
    <li><button>Install</button></li>
  </ul>
</main>
<footer><a href="/about">About</a></footer>
```

### Custom tab order
```html
<!-- Use tabindex sparingly -->
<button tabindex="1">First</button>
<button tabindex="2">Second</button>
<button tabindex="-1">Not in tab order (programmatic focus only)</button>
```

## Focus management

### Visible focus indicators
```css
/* Don't remove focus outlines */
button:focus {
  outline: 2px solid #2563eb;
  outline-offset: 2px;
}

/* Custom focus style */
button:focus-visible {
  box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.5);
}
```

### Focus trapping in modals
```javascript
function trapFocus(modal) {
  const focusable = modal.querySelectorAll(
    'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])'
  );
  const first = focusable[0];
  const last = focusable[focusable.length - 1];

  modal.addEventListener('keydown', (e) => {
    if (e.key === 'Tab') {
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  });
}
```

### Skip links
```html
<a href="#main" class="skip-link">Skip to main content</a>
<main id="main">...</main>
```

```css
.skip-link {
  position: absolute;
  left: -9999px;
}
.skip-link:focus {
  left: 0;
  top: 0;
  z-index: 1000;
}
```

## Keyboard shortcuts

```javascript
// Common shortcuts
document.addEventListener('keydown', (e) => {
  // Ctrl+K: focus search
  if (e.ctrlKey && e.key === 'k') {
    e.preventDefault();
    searchInput.focus();
  }
  // Escape: close modal
  if (e.key === 'Escape') {
    closeModal();
  }
  // Enter: submit form
  if (e.key === 'Enter' && e.target.tagName === 'INPUT') {
    submitForm();
  }
});
```

## Testing

- Navigate entire app using only Tab, Shift+Tab, Enter, Space, Escape.
- Check focus visible on all interactive elements.
- Test with screen reader (NVDA, VoiceOver).
- Use axe DevTools browser extension.

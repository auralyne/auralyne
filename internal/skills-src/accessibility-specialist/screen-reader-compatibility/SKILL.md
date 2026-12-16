---
name: Screen Reader Compatibility
description: Ensure screen reader compatibility: semantic HTML, ARIA attributes, live regions, and testing with actual screen readers.
version: 1.0.0
author: Auralyne
tags: []
---

# Screen Reader Compatibility

## Purpose
Make content accessible to screen reader users — semantic HTML is the
foundation.

## Semantic HTML

### Landmarks
```html
<header>Navigation, logo</header>
<nav aria-label="Main">Main navigation</nav>
<main>Main content</main>
<aside>Sidebar content</aside>
<footer>Footer content</footer>
```

### Headings
```html
<h1>Page title (only one per page)</h1>
<h2>Section</h2>
<h3>Subsection</h3>
<!-- Don't skip levels: h1 → h3 is bad -->
```

### Lists
```html
<ul>
  <li>Item 1</li>
  <li>Item 2</li>
</ul>

<!-- Screen reader announces "list, 2 items" -->
```

### Tables
```html
<table>
  <caption>Skill catalog</caption>
  <thead>
    <tr>
      <th scope="col">Name</th>
      <th scope="col">Version</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td>Code Reviewer</td>
      <td>1.0.0</td>
    </tr>
  </tbody>
</table>
```

## ARIA attributes

### Labels
```html
<!-- Button with icon only -->
<button aria-label="Close dialog">
  <svg aria-hidden="true">...</svg>
</button>

<!-- Form field -->
<label for="email">Email</label>
<input id="email" type="email" />
```

### Live regions
```html
<!-- Announce dynamic content changes -->
<div aria-live="polite" aria-atomic="true">
  <!-- Screen reader announces when content changes -->
</div>

<!-- Assertive for urgent messages -->
<div aria-live="assertive">
  Error: form submission failed
</div>
```

### States
```html
<button aria-expanded="false" aria-controls="menu">
  Menu
</button>
<div id="menu" role="menu" aria-hidden="true">
  <!-- Menu items -->
</div>
```

## Testing with screen readers

### NVDA (Windows, free)
- Download from nvaccess.org.
- Use with Firefox or Chrome.
- Navigate with arrow keys, Tab.

### VoiceOver (Mac, built-in)
- Enable in System Preferences → Accessibility.
- Use with Safari.
- Navigate with Ctrl+Option+arrow keys.

### TalkBack (Android)
- Built into Android accessibility settings.
- Swipe gestures for navigation.

## Common issues

- Missing alt text on images.
- Form fields without labels.
- Dynamic content not announced.
- Custom widgets without ARIA roles.
- Color-only information.

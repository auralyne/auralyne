---
name: Design Systems
description: Build and maintain design systems: component libraries, design tokens, documentation, and governance.
version: 1.0.0
author: Auralyne
tags: []
---

# Design Systems

## Purpose
Create a shared vocabulary for design — consistent, reusable, documented
components and patterns.

## Design tokens

### What are design tokens?
Named values for design decisions — colors, spacing, typography:

```json
{
  "color": {
    "primary": "#2563eb",
    "secondary": "#64748b",
    "success": "#22c55e",
    "danger": "#ef4444",
    "neutral": {
      "50": "#f8fafc",
      "100": "#f1f5f9",
      "900": "#0f172a"
    }
  },
  "spacing": {
    "xs": "4px",
    "sm": "8px",
    "md": "16px",
    "lg": "24px",
    "xl": "32px",
    "2xl": "48px"
  },
  "typography": {
    "fontFamily": {
      "sans": "Inter, system-ui, sans-serif",
      "mono": "JetBrains Mono, monospace"
    },
    "fontSize": {
      "xs": "0.75rem",
      "sm": "0.875rem",
      "base": "1rem",
      "lg": "1.125rem",
      "xl": "1.25rem",
      "2xl": "1.5rem"
    }
  }
}
```

### Using tokens
```css
/* Bad: hardcoded values */
.button {
  background: #2563eb;
  padding: 12px 24px;
  font-size: 16px;
}

/* Good: tokens */
.button {
  background: var(--color-primary);
  padding: var(--spacing-md) var(--spacing-lg);
  font-size: var(--font-size-base);
}
```

## Component library

### Component structure
```
components/
├── Button/
│   ├── Button.tsx          # Component
│   ├── Button.test.tsx     # Tests
│   ├── Button.stories.tsx  # Storybook stories
│   └── Button.module.css   # Styles
├── Input/
├── Card/
└── index.ts                # Exports
```

### Component variants
```tsx
// Button with variants
type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger';
type ButtonSize = 'sm' | 'md' | 'lg';

interface ButtonProps {
  variant?: ButtonVariant;
  size?: ButtonSize;
  children: React.ReactNode;
  onClick?: () => void;
}

function Button({ variant = 'primary', size = 'md', children, onClick }: ButtonProps) {
  return (
    <button className={`button button-${variant} button-${size}`} onClick={onClick}>
      {children}
    </button>
  );
}
```

## Documentation

### Component docs
```markdown
# Button

Primary action button.

## Usage
```tsx
<Button variant="primary" size="md" onClick={handleClick}>
  Install
</Button>
```

## Props
| Prop | Type | Default | Description |
|------|------|---------|-------------|
| `variant` | `'primary' \| 'secondary' \| 'ghost' \| 'danger'` | `'primary'` | Visual style |
| `size` | `'sm' \| 'md' \| 'lg'` | `'md'` | Size |
| `disabled` | `boolean` | `false` | Disabled state |

## Accessibility
- Keyboard: Enter/Space activates
- Screen reader: announces as button
- Focus: visible focus ring
```

### Design system docs
- **Foundations**: colors, typography, spacing, elevation.
- **Components**: usage, props, examples, accessibility.
- **Patterns**: forms, tables, navigation, feedback.
- **Do's and Don'ts**: visual examples of correct/incorrect usage.

## Governance

### Contribution process
1. Propose new component/pattern.
2. Design review with design system team.
3. Implement with tests and docs.
4. Publish to component library.
5. Announce in changelog.

### Versioning
- **Semantic versioning**: MAJOR.MINOR.PATCH.
- **Breaking changes**: major version bump.
- **New components**: minor version bump.
- **Bug fixes**: patch version bump.

## Tools

- **Storybook**: component documentation and testing.
- **Style Dictionary**: design token transformation.
- **Figma**: design file with components and variables.
- **Chromatic**: visual regression testing.

---
name: UX Engineering
description: Improve user experience: interaction design, feedback, loading states, error handling, and micro-interactions.
version: 1.0.0
author: Auralyne
tags: []
---

# UX Engineering

## Purpose
Make interfaces feel responsive, predictable, and delightful — UX is not just
visual design, it's how the interface BEHAVES.

## Core UX principles

### 1. Responsiveness
- **Immediate feedback**: every action gets visual feedback within 100ms.
- **Optimistic UI**: update UI before server confirms (with rollback on error).
- **Loading states**: skeletons, spinners, progress indicators.

### 2. Predictability
- **Consistent patterns**: same actions look/behave the same everywhere.
- **Clear affordances**: buttons look clickable, links look like links.
- **No surprises**: destructive actions confirm, irreversible actions warn.

### 3. Forgiveness
- **Undo**: allow reversing actions (delete → trash, not permanent).
- **Error recovery**: clear error messages with suggested fixes.
- **Draft preservation**: don't lose user input on navigation/refresh.

## Interaction patterns

### Loading states
```tsx
// Skeleton loading (preferred over spinner for content)
function SkillCardSkeleton() {
  return (
    <div className="skill-card skeleton">
      <div className="skeleton-avatar" />
      <div className="skeleton-title" />
      <div className="skeleton-text" />
    </div>
  );
}

// Spinner for actions
function InstallButton({ onClick, isLoading }) {
  return (
    <button onClick={onClick} disabled={isLoading}>
      {isLoading ? <Spinner size="sm" /> : 'Install'}
    </button>
  );
}
```

### Empty states
```tsx
function EmptySkills() {
  return (
    <div className="empty-state">
      <Icon name="package" size={48} />
      <h3>No skills installed</h3>
      <p>Browse the catalog to find skills for your workflow.</p>
      <Button onClick={browseCatalog}>Browse Catalog</Button>
    </div>
  );
}
```

### Error states
```tsx
function ErrorBoundary({ error, resetError }) {
  return (
    <div className="error-state">
      <Icon name="alert" />
      <h3>Something went wrong</h3>
      <p>{error.message}</p>
      <Button onClick={resetError}>Try again</Button>
    </div>
  );
}
```

## Micro-interactions

Small animations that provide feedback:

```css
/* Button press feedback */
.button:active {
  transform: scale(0.98);
}

/* Hover lift */
.card:hover {
  transform: translateY(-2px);
  box-shadow: 0 4px 12px rgba(0,0,0,0.1);
}

/* Smooth transitions */
* {
  transition: all 0.2s ease;
}
```

## Accessibility in UX

- **Focus indicators**: visible focus rings for keyboard users.
- **Reduced motion**: respect `prefers-reduced-motion`.
- **Color independence**: don't rely on color alone for meaning.
- **Sufficient contrast**: 4.5:1 for text.

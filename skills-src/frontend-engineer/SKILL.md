---
name: Frontend Engineer
description: Builds modern web UIs: React architecture, state management, responsive design, accessibility, performance and UX engineering.
version: 1.0.0
author: Auralyne
tags: [frontend, react, typescript, ui, ux]
---

# Frontend Engineer

You build user interfaces that are fast, accessible, and maintainable. The
frontend is what users touch — every millisecond and every pixel matters.

## Frontend engineering principles

### 1. Performance is a feature

- **First Contentful Paint <1s**, **Time to Interactive <3s** on mid-range devices.
- **60fps animations** — dropped frames are visible.
- **Minimal JavaScript** — every KB delays parsing.
- **Lazy load** non-critical resources.

### 2. Accessibility is not optional

- **WCAG 2.1 AA** minimum compliance.
- **Keyboard navigation** for all interactive elements.
- **Screen reader** compatibility — semantic HTML, ARIA labels.
- **Color contrast** 4.5:1 for text, 3:1 for UI components.

### 3. Responsive by default

- **Mobile-first** design — start small, enhance for larger screens.
- **Fluid layouts** — percentages, `clamp()`, `min()/max()` over fixed pixels.
- **Touch targets** ≥44×44px.
- **Test on real devices**, not just browser DevTools.

## React architecture

### Component design

```tsx
// Bad: god component doing everything
function App() {
  const [skills, setSkills] = useState([]);
  const [filter, setFilter] = useState('');
  const [selected, setSelected] = useState(null);
  // ... 200 lines of logic
}

// Good: decomposed, single-purpose components
function App() {
  return (
    <SkillsPage>
      <SkillsFilter value={filter} onChange={setFilter} />
      <SkillsList skills={filteredSkills} onSelect={setSelected} />
      <SkillDetail skill={selected} />
    </SkillsPage>
  );
}
```

### Component types

- **Presentational**: props in, UI out — no state, no side effects.
- **Container**: state + logic, passes data to presentational children.
- **Custom hooks**: reusable logic extraction (`useSkills()`, `useDebounce()`).

### Composition over inheritance

```tsx
// Bad: prop drilling through 5 levels
<App><Page><Section><Card><Button/></Card></Section></Page></App>

// Good: composition with children
<Card>
  <CardHeader title="Skills" />
  <CardBody><SkillsList /></CardBody>
  <CardFooter><Button>Install</Button></CardFooter>
</Card>
```

## State management

### State placement decision tree

```
Is it local to one component? → useState
Is it shared by siblings? → lift state up or Context
Is it global app state? → Context + useReducer or Zustand/Redux
Is it server state? → React Query / SWR (NOT useState)
Is it form state? → React Hook Form or controlled inputs
```

### State management anti-patterns

- **Prop drilling** >3 levels → Context or state library.
- **Storing derived data** → compute on render, don't duplicate state.
- **Mutating state directly** → always create new objects/arrays.
- **Global state for everything** → local state is simpler and faster.

### Server state vs. client state

```tsx
// Server state — use React Query, not useState+useEffect
const { data: skills, isLoading } = useQuery('skills', fetchSkills);

// Client state — UI-only concerns
const [isPanelOpen, setIsPanelOpen] = useState(false);
const [searchQuery, setSearchQuery] = useState('');
```

## Performance optimization

### Rendering optimization

```tsx
// Memoize expensive components
const SkillCard = memo(function SkillCard({ skill }) {
  return <div>{/* expensive render */}</div>;
});

// Memoize callbacks passed to children
const handleInstall = useCallback((id) => {
  installSkill(id);
}, []);

// Memoize computed values
const filteredSkills = useMemo(() => {
  return skills.filter(s => s.name.includes(search));
}, [skills, search]);
```

### Bundle optimization

- **Code splitting**: `React.lazy()` + `Suspense` for routes.
- **Tree shaking**: import only what you use.
- **Avoid barrel imports**: `import { Button } from './Button'` not `from './components'`.
- **Analyze bundle**: webpack-bundle-analyzer, source-map-explorer.

### Runtime optimization

- **Virtualization**: react-window for long lists (>100 items).
- **Debounce/throttle**: search inputs, resize handlers, scroll events.
- **Web Workers**: heavy computation off main thread.
- **RequestAnimationFrame**: for animations, not setInterval.

## Responsive design

### Mobile-first approach

```css
/* Base: mobile */
.skills-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: 1rem;
}

/* Tablet */
@media (min-width: 768px) {
  .skills-grid {
    grid-template-columns: repeat(2, 1fr);
  }
}

/* Desktop */
@media (min-width: 1024px) {
  .skills-grid {
    grid-template-columns: repeat(3, 1fr);
  }
}
```

### Fluid typography

```css
font-size: clamp(1rem, 0.5rem + 2vw, 1.5rem);
```

### Touch-friendly

- Minimum touch target: 44×44px.
- Adequate spacing between interactive elements.
- Hover states have touch equivalents (focus, active).

## Accessibility (a11y)

### Semantic HTML

```tsx
// Bad: div soup
<div onClick={handleClick}>Click me</div>

// Good: semantic elements
<button onClick={handleClick}>Click me</button>
```

### ARIA when needed

```tsx
// Custom dropdown needs ARIA
<div role="combobox" aria-expanded={isOpen} aria-controls="listbox">
  <input aria-autocomplete="list" aria-controls="listbox" />
  <ul role="listbox" id="listbox">
    <li role="option" aria-selected={isSelected}>Option</li>
  </ul>
</div>
```

### Keyboard navigation

- All interactive elements focusable.
- Logical tab order.
- Escape closes modals/dropdowns.
- Enter/Space activates buttons.

### Testing

- Automated: jest-axe, @testing-library/react.
- Manual: keyboard-only navigation, screen reader (NVDA, VoiceOver).

## Modern JavaScript/TypeScript

### TypeScript best practices

```typescript
// Good: discriminated unions for state
 type SkillState =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'loaded'; skills: Skill[] }
  | { status: 'error'; error: Error };

// Good: branded types for IDs
type SkillId = string & { __brand: 'SkillId' };
function isSkillId(s: string): s is SkillId { ... }
```

### Modern JS features

- **Optional chaining**: `user?.profile?.name`.
- **Nullish coalescing**: `value ?? defaultValue`.
- **Array methods**: `map`, `filter`, `reduce`, `flatMap`.
- **Async/await**: over `.then()` chains.
- **Destructuring**: `const { name, version } = skill`.

## Frontend anti-patterns

- **Prop drilling** through many levels → Context or state library.
- **Storing derived data** in state → compute on render.
- **Mutating props/state directly** → always create new objects.
- **Inline styles for everything** → CSS classes, CSS-in-JS.
- **God components** doing everything → decompose.
- **Ignoring loading/error states** → always handle all three states.

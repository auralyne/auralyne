---
name: React Architecture
description: Structure React applications: component hierarchy, hooks patterns, context, and code organization.
version: 1.0.0
author: Auralyne
tags: []
---

# React Architecture

## Purpose
Organize React code so it scales — components stay small, state stays
manageable, and features stay isolated.

## Project structure

```
src/
├── components/          # Reusable UI components
│   ├── Button/
│   │   ├── Button.tsx
│   │   ├── Button.test.tsx
│   │   └── Button.module.css
│   └── SkillsList/
├── features/            # Feature modules (self-contained)
│   ├── skills/
│   │   ├── components/
│   │   ├── hooks/
│   │   ├── api.ts
│   │   └── types.ts
│   └── settings/
├── hooks/               # Shared custom hooks
├── lib/                 # Utilities, helpers
├── types/               # TypeScript types
└── App.tsx
```

## Component patterns

### Container/Presentational
```tsx
// Container: logic + state
function SkillsContainer() {
  const { skills, isLoading } = useSkills();
  return <SkillsList skills={skills} isLoading={isLoading} />;
}

// Presentational: UI only
function SkillsList({ skills, isLoading }) {
  if (isLoading) return <Spinner />;
  return <ul>{skills.map(s => <SkillItem key={s.id} skill={s} />)}</ul>;
}
```

### Compound components
```tsx
<Card>
  <Card.Header>Title</Card.Header>
  <Card.Body>Content</Card.Body>
  <Card.Footer>Actions</Card.Footer>
</Card>
```

### Render props / children as function
```tsx
<DataFetcher url="/api/skills">
  {(data, loading) => loading ? <Spinner /> : <SkillsList skills={data} />}
</DataFetcher>
```

## Custom hooks

Extract reusable logic:

```typescript
// useLocalStorage — persist state to localStorage
function useLocalStorage<T>(key: string, initialValue: T) {
  const [value, setValue] = useState(() => {
    const stored = localStorage.getItem(key);
    return stored ? JSON.parse(stored) : initialValue;
  });

  useEffect(() => {
    localStorage.setItem(key, JSON.stringify(value));
  }, [key, value]);

  return [value, setValue] as const;
}

// Usage
const [theme, setTheme] = useLocalStorage('theme', 'light');
```

## Context patterns

```tsx
// Create context
const SkillsContext = createContext<SkillsContextValue | null>(null);

// Provider
function SkillsProvider({ children }) {
  const [skills, setSkills] = useState([]);
  const value = useMemo(() => ({ skills, setSkills }), [skills]);
  return <SkillsContext.Provider value={value}>{children}</SkillsContext.Provider>;
}

// Hook for consumption
function useSkills() {
  const ctx = useContext(SkillsContext);
  if (!ctx) throw new Error('useSkills must be used within SkillsProvider');
  return ctx;
}
```

## Performance patterns

- **Code splitting**: `React.lazy(() => import('./SkillsPage'))`.
- **Memoization**: `memo`, `useMemo`, `useCallback` for expensive renders.
- **Virtualization**: react-window for long lists.
- **Suspense**: for data fetching and lazy loading.

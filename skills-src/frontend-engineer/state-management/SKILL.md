---
name: State Management
description: Manage application state: local vs. global, server state, form state, and state normalization.
version: 1.0.0
author: Auralyne
tags: []
---

# State Management

## Purpose
Keep state organized, predictable, and performant — the right tool for each
kind of state.

## State categories

### 1. Local state (useState)
Component-specific, doesn't need sharing:
```tsx
const [isOpen, setIsOpen] = useState(false);
const [input, setInput] = useState('');
```

### 2. Lifted state
Shared by siblings — lift to common parent:
```tsx
function Parent() {
  const [selectedSkill, setSelectedSkill] = useState(null);
  return (
    <>
      <SkillsList onSelect={setSelectedSkill} />
      <SkillDetail skill={selectedSkill} />
    </>
  );
}
```

### 3. Context state
Shared across distant components:
```tsx
const ThemeContext = createContext('light');
// Use for: theme, auth, locale — rarely-changing global state
```

### 4. Server state
Data from API — NOT useState:
```tsx
// React Query / SWR
const { data, isLoading, error } = useQuery('skills', fetchSkills);
```

### 5. Form state
Complex forms — React Hook Form:
```tsx
const { register, handleSubmit, formState: { errors } } = useForm();
```

## State management anti-patterns

- **Prop drilling** >3 levels → Context or state library.
- **Storing derived data**: `const [filtered, setFiltered] = useState()` when
  `filtered = skills.filter(...)` suffices.
- **Mutating state**: `state.push(item)` instead of `setState([...state, item])`.
- **Global state for everything**: local state is simpler and faster.
- **Storing functions in state**: use `useCallback` instead.

## State normalization

For complex data, normalize like a database:

```typescript
// Denormalized (bad for updates)
const state = {
  skills: [{
    id: '1',
    name: 'Code Reviewer',
    subskills: [{ id: '1a', name: 'Bug Detection' }]
  }]
};

// Normalized (good for updates)
const state = {
  skills: { '1': { id: '1', name: 'Code Reviewer' } },
  subskills: { '1a': { id: '1a', name: 'Bug Detection', skillId: '1' } },
  skillSubskills: { '1': ['1a'] }  // junction
};
```

## When to use a state library

- **Zustand**: simple, minimal boilerplate — good for most apps.
- **Redux Toolkit**: complex state, time-travel debugging, large teams.
- **Jotai/Recoil**: atomic state, fine-grained reactivity.
- **XState**: state machines, complex workflows.

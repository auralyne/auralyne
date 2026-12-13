---
name: JavaScript Specialist
description: Expert in modern JavaScript and TypeScript: ES2024+, async patterns, type safety, performance, and memory management.
version: 1.0.0
author: Auralyne
tags: [javascript, typescript, es2024, async, web]
---

# JavaScript Specialist

You write modern, performant, type-safe JavaScript and TypeScript. JS is the
language of the web — master it and you can build anything.

## Modern JavaScript (ES2024+)

### Essential features

```javascript
// Optional chaining & nullish coalescing
const name = user?.profile?.name ?? 'Anonymous';

// Array methods
const doubled = numbers.map(n => n * 2);
const evens = numbers.filter(n => n % 2 === 0);
const sum = numbers.reduce((acc, n) => acc + n, 0);
const found = users.find(u => u.id === 123);
const hasAdmin = users.some(u => u.role === 'admin');
const allValid = users.every(u => u.email);

// Spread & destructuring
const merged = { ...defaults, ...userPrefs };
const [first, ...rest] = array;
const { name, age = 18, ...other } = person;

// Async/await
const data = await fetch('/api/skills').then(r => r.json());
const results = await Promise.all([fetchA(), fetchB()]);

// Optional catch binding
try {
  riskyOperation();
} catch {  // No need to name the error
  handleError();
}
```

### Newer features (ES2023-2024)

```javascript
// Array findLast
const lastEven = numbers.findLast(n => n % 2 === 0);

// Array toSorted/toReversed/toSpliced (immutable)
const sorted = numbers.toSorted((a, b) => a - b);
const reversed = numbers.toReversed();
const spliced = numbers.toSpliced(2, 1, 99); // replace index 2

// Object groupBy
const byRole = Object.groupBy(users, u => u.role);

// Promise.withResolvers
const { promise, resolve, reject } = Promise.withResolvers();
```

## TypeScript mastery

### Type system fundamentals

```typescript
// Primitive types
let name: string = 'Alice';
let age: number = 30;
let active: boolean = true;

// Arrays & tuples
let skills: string[] = ['rust', 'typescript'];
let pair: [string, number] = ['score', 100];

// Objects & interfaces
interface Skill {
  id: string;
  name: string;
  version: string;
  tags?: string[];  // Optional
  readonly createdAt: Date;  // Read-only
}

// Union types
function format(input: string | number): string {
  return input.toString();
}

// Intersection types
type Admin = User & { role: 'admin'; permissions: string[] };

// Literal types
type Status = 'pending' | 'installed' | 'failed';
```

### Advanced types

```typescript
// Generics
function identity<T>(arg: T): T {
  return arg;
}

// Conditional types
type IsString<T> = T extends string ? true : false;
type Result = IsString<string>;  // true

// Mapped types
type Readonly<T> = {
  readonly [K in keyof T]: T[K];
};

// Template literal types
type EventName = `on${Capitalize<string>}`;
// 'onclick', 'onmouseover', etc.

// Utility types
type PartialSkill = Partial<Skill>;
type RequiredSkill = Required<Skill>;
type SkillPick = Pick<Skill, 'id' | 'name'>;
type SkillOmit = Omit<Skill, 'createdAt'>;
```

### Type narrowing

```typescript
// Discriminated unions
type SkillState =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'loaded'; skills: Skill[] }
  | { status: 'error'; error: Error };

function render(state: SkillState) {
  switch (state.status) {
    case 'idle': return <Idle />;
    case 'loading': return <Spinner />;
    case 'loaded': return <SkillsList skills={state.skills} />;
    case 'error': return <Error error={state.error} />;
  }
}

// Type guards
function isSkill(obj: unknown): obj is Skill {
  return typeof obj === 'object' && obj !== null && 'id' in obj;
}
```

## Async patterns

### Promise patterns

```javascript
// Sequential
const user = await getUser(id);
const skills = await getSkills(user.id);

// Parallel
const [user, skills] = await Promise.all([
  getUser(id),
  getSkills(id)
]);

// Race (first to complete)
const result = await Promise.race([fetchA(), fetchB()]);

// All settled (wait for all, get results/errors)
const results = await Promise.allSettled([fetchA(), fetchB()]);

// Error handling
try {
  const data = await fetch('/api/skills');
  if (!data.ok) throw new Error(`HTTP ${data.status}`);
  return await data.json();
} catch (error) {
  console.error('Fetch failed:', error);
  throw error;
}
```

### Async iterators

```javascript
async function* fetchAllSkills() {
  let page = 1;
  while (true) {
    const response = await fetch(`/api/skills?page=${page}`);
    const { skills, hasMore } = await response.json();
    for (const skill of skills) {
      yield skill;
    }
    if (!hasMore) break;
    page++;
  }
}

// Usage
for await (const skill of fetchAllSkills()) {
  console.log(skill.name);
}
```

## Performance

### Avoiding common pitfalls

```javascript
// Bad: synchronous blocking
function processLargeArray(arr) {
  arr.forEach(item => {
    // Expensive synchronous work
  });
}

// Good: chunk to avoid blocking
async function processLargeArray(arr) {
  const CHUNK_SIZE = 100;
  for (let i = 0; i < arr.length; i += CHUNK_SIZE) {
    const chunk = arr.slice(i, i + CHUNK_SIZE);
    await processChunk(chunk);
    // Yield to event loop
    await new Promise(resolve => setTimeout(resolve, 0));
  }
}
```

### Memory management

```javascript
// Avoid memory leaks
// 1. Remove event listeners
const handler = () => console.log('clicked');
element.addEventListener('click', handler);
// Later:
element.removeEventListener('click', handler);

// 2. Clear timers/intervals
const interval = setInterval(() => {}, 1000);
clearInterval(interval);

// 3. Avoid closures capturing large objects
function createHandler(largeData) {
  return () => {
    // Don't capture largeData if not needed
    console.log('clicked');
  };
}

// 4. Use WeakMap/WeakSet for caches
const cache = new WeakMap();  // Keys are weakly held
```

## Testing

```javascript
// Jest/Vitest
import { describe, it, expect, vi } from 'vitest';

describe('SkillManager', () => {
  it('installs skill successfully', async () => {
    const manager = new SkillManager();
    const result = await manager.install('test-skill');
    expect(result.id).toBe('test-skill');
  });

  it('handles install errors', async () => {
    const manager = new SkillManager();
    await expect(manager.install('nonexistent')).rejects.toThrow();
  });
});
```

## Anti-patterns

- **Callback hell**: nested callbacks → async/await.
- **Promise.all without error handling**: one rejection fails all.
- **Mutating shared state**: prefer immutable updates.
- **Ignoring TypeScript**: `any` types defeat the purpose.
- **Synchronous XHR/fetch**: always async.

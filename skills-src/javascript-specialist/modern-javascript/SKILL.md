---
name: Modern JavaScript
description: Master ES2024+: new syntax, array methods, async patterns, modules, and modern idioms.
version: 1.0.0
author: Auralyne
tags: []
---

# Modern JavaScript

## Purpose
Use the latest JavaScript features effectively — cleaner, safer, more
expressive code.

## ES2024 features

### Array methods (immutable)
```javascript
// toSorted — returns new sorted array
const sorted = numbers.toSorted((a, b) => a - b);

// toReversed — returns new reversed array
const reversed = numbers.toReversed();

// toSpliced — returns new array with splice applied
const spliced = numbers.toSpliced(2, 1, 99); // replace index 2

// with — returns new array with element replaced
const replaced = numbers.with(0, 99); // replace index 0
```

### Object.groupBy / Map.groupBy
```javascript
const users = [
  { name: 'Alice', role: 'admin' },
  { name: 'Bob', role: 'user' },
  { name: 'Carol', role: 'admin' },
];

const byRole = Object.groupBy(users, u => u.role);
// { admin: [Alice, Carol], user: [Bob] }

const byRoleMap = Map.groupBy(users, u => u.role);
// Map { 'admin' => [...], 'user' => [...] }
```

### Promise.withResolvers
```javascript
// Before: manual promise construction
let resolve, reject;
const promise = new Promise((res, rej) => { resolve = res; reject = rej; });

// After: cleaner API
const { promise, resolve, reject } = Promise.withResolvers();
```

## Syntax improvements

### Optional chaining & nullish coalescing
```javascript
// Safe property access
const city = user?.address?.city ?? 'Unknown';

// Nullish (not undefined) check
const count = items?.length ?? 0;  // 0 if null/undefined, not if 0
```

### Destructuring
```javascript
// Object destructuring
const { name, age = 18, ...rest } = person;

// Array destructuring
const [first, second, ...others] = array;

// Nested destructuring
const { user: { profile: { name } } } = data;
```

### Spread operator
```javascript
// Array spread
const combined = [...arr1, ...arr2];

// Object spread
const merged = { ...defaults, ...overrides };

// Function arguments
Math.max(...numbers);
```

## Modules

### ES modules
```javascript
// export
export const API_URL = 'https://api.example.com';
export default class SkillManager { ... }
export { helper1, helper2 };

// import
import SkillManager, { API_URL } from './skills.js';
import * as utils from './utils.js';
```

### Dynamic imports
```javascript
// Lazy load modules
const module = await import('./heavy-module.js');
module.heavyFunction();
```

## Modern idioms

### Functional patterns
```javascript
// Pipe/compose
const pipe = (...fns) => x => fns.reduce((v, f) => f(v), x);
const process = pipe(validate, transform, save);

// Memoization
const memoize = (fn) => {
  const cache = new Map();
  return (...args) => {
    const key = JSON.stringify(args);
    if (cache.has(key)) return cache.get(key);
    const result = fn(...args);
    cache.set(key, result);
    return result;
  };
};
```

### Error handling
```javascript
// Result type pattern
const Result = {
  ok: (value) => ({ ok: true, value }),
  err: (error) => ({ ok: false, error }),
};

function divide(a, b) {
  if (b === 0) return Result.err('Division by zero');
  return Result.ok(a / b);
}
```

---
name: Async Patterns
description: Async JavaScript mastery: promises, async/await, error handling, concurrency, and cancellation.
version: 1.0.0
author: Auralyne
tags: []
---

# Async Patterns

## Purpose
Write correct, efficient async code — handle promises, errors, and
concurrency properly.

## Promise fundamentals

### Creating promises
```javascript
// From async function
async function fetchSkill(id) {
  const response = await fetch(`/api/skills/${id}`);
  return response.json();
}

// Manual promise
function delay(ms) {
  return new Promise(resolve => setTimeout(resolve, ms));
}

// Promise.resolve/reject
Promise.resolve(42);
Promise.reject(new Error('Failed'));
```

### Promise combinators
```javascript
// Promise.all — wait for all, fail fast
const [user, skills] = await Promise.all([
  fetchUser(id),
  fetchSkills(id),
]);

// Promise.allSettled — wait for all, get results/errors
const results = await Promise.allSettled([
  fetchUser(id),
  fetchSkills(id),
]);
results.forEach(result => {
  if (result.status === 'fulfilled') {
    console.log(result.value);
  } else {
    console.error(result.reason);
  }
});

// Promise.race — first to settle
const result = await Promise.race([
  fetchFast(),
  fetchSlow(),
]);

// Promise.any — first to fulfill (ES2021)
const result = await Promise.any([
  fetchPrimary(),
  fetchBackup(),
]);
```

## Async/await patterns

### Sequential vs. parallel
```javascript
// Sequential — wait for each
async function sequential() {
  const user = await fetchUser(id);
  const skills = await fetchSkills(user.id);
  return { user, skills };
}

// Parallel — start all, wait for all
async function parallel() {
  const [user, skills] = await Promise.all([
    fetchUser(id),
    fetchSkills(id),
  ]);
  return { user, skills };
}
```

### Error handling
```javascript
async function safeFetch(url) {
  try {
    const response = await fetch(url);
    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }
    return await response.json();
  } catch (error) {
    console.error('Fetch failed:', error);
    throw error;  // Re-throw or handle
  }
}

// Or with .catch()
fetch('/api/skills')
  .then(r => r.json())
  .then(data => console.log(data))
  .catch(error => console.error('Error:', error));
```

### Timeout pattern
```javascript
async function fetchWithTimeout(url, timeout = 5000) {
  const controller = new AbortController();
  const timeoutId = setTimeout(() => controller.abort(), timeout);

  try {
    const response = await fetch(url, {
      signal: controller.signal,
    });
    return await response.json();
  } finally {
    clearTimeout(timeoutId);
  }
}
```

## Async iterators

```javascript
// Async generator
async function* fetchAllPages(url) {
  let page = 1;
  while (true) {
    const response = await fetch(`${url}?page=${page}`);
    const { data, hasMore } = await response.json();

    for (const item of data) {
      yield item;
    }

    if (!hasMore) break;
    page++;
  }
}

// Usage
for await (const skill of fetchAllPages('/api/skills')) {
  console.log(skill.name);
}
```

## Cancellation

```javascript
// AbortController for fetch
const controller = new AbortController();

fetch('/api/skills', { signal: controller.signal })
  .then(response => response.json())
  .then(data => console.log(data))
  .catch(error => {
    if (error.name === 'AbortError') {
      console.log('Request cancelled');
    }
  });

// Cancel later
controller.abort();
```

## Anti-patterns

- **Unnecessary async**: `async function getName() { return 'Alice'; }` —
  returns Promise unnecessarily.
- **Promise.all without catch**: one rejection fails all.
- **Await in loops**: `for (const x of arr) { await process(x); }` — use
  `Promise.all` for parallel.
- **Forgetting error handling**: unhandled promise rejections crash Node.

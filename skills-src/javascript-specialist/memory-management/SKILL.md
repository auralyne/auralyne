---
name: Memory Management
description: Understand JavaScript memory: garbage collection, leaks, closures, and optimization strategies.
version: 1.0.0
author: Auralyne
tags: []
---

# Memory Management

## Purpose
Understand how JavaScript manages memory — prevent leaks, optimize usage,
and write efficient code.

## How GC works

JavaScript uses **automatic garbage collection** — you don't manually free
memory. The engine tracks references and collects unreachable objects.

### Reachability
An object is reachable if:
- It's referenced by a variable in scope.
- It's referenced by another reachable object.
- It's a global variable.

Unreachable objects are garbage — collected automatically.

## Common memory leaks

### 1. Event listeners not removed
```javascript
// Leak: listener keeps element alive
function addListener() {
  const button = document.getElementById('btn');
  button.addEventListener('click', () => {
    console.log('clicked');
  });
}
// If button is removed from DOM, listener still references it

// Fix: remove listener when done
element.removeEventListener('click', handler);
```

### 2. Timers not cleared
```javascript
// Leak: interval keeps running
const interval = setInterval(() => {
  updateUI();
}, 1000);

// Fix: clear when component unmounts
clearInterval(interval);
```

### 3. Closures capturing large objects
```javascript
// Leak: closure keeps largeData alive
function createHandler(largeData) {
  return () => {
    // largeData captured, can't be GC'd
    console.log('clicked', largeData.length);
  };
}

// Fix: only capture what's needed
function createHandler(id) {
  return () => {
    console.log('clicked', id);
  };
}
```

### 4. Growing arrays/objects
```javascript
// Leak: array grows forever
const items = [];
setInterval(() => {
  items.push(new Item());  // Never cleared
}, 1000);

// Fix: limit size or clear periodically
if (items.length > 1000) items.shift();
```

### 5. Circular references (rare in modern JS)
```javascript
// Modern GC handles this, but still worth knowing
const a = {};
const b = { a };
a.b = b;  // Circular reference
// GC can collect this if unreachable from roots
```

## WeakMap and WeakSet

```javascript
// WeakMap — keys are weakly held
const cache = new WeakMap();

function process(obj) {
  if (cache.has(obj)) {
    return cache.get(obj);
  }
  const result = expensiveComputation(obj);
  cache.set(obj, result);
  return result;
}
// If obj is GC'd, cache entry is too

// WeakSet — for tracking without preventing GC
const processed = new WeakSet();
function processOnce(obj) {
  if (processed.has(obj)) return;
  processed.add(obj);
  // ... process
}
```

## Memory optimization

### Avoid unnecessary copies
```javascript
// Bad: copies array
const copy = [...largeArray];

// Good: pass reference if not modifying
processArray(largeArray);

// If need copy, use slice for partial
const partial = largeArray.slice(0, 100);
```

### Use appropriate data structures
```javascript
// Bad: array for lookups
const users = [{id: 1, name: 'Alice'}, ...];
const user = users.find(u => u.id === 123);  // O(n)

// Good: Map for lookups
const userMap = new Map(users.map(u => [u.id, u]));
const user = userMap.get(123);  // O(1)
```

### String concatenation
```javascript
// Bad: repeated concatenation
let result = '';
for (let i = 0; i < 10000; i++) {
  result += i;  // O(n²) — creates new string each time
}

// Good: array join
const parts = [];
for (let i = 0; i < 10000; i++) {
  parts.push(i);
}
const result = parts.join('');
```

## Profiling memory

### Chrome DevTools
- **Memory tab**: heap snapshots, allocation timelines.
- **Performance tab**: memory usage over time.

### Node.js
```bash
# Heap snapshot
node --inspect app.js
# Then in Chrome: chrome://inspect → Memory → Take heap snapshot

# Memory usage
process.memoryUsage();
// { rss, heapTotal, heapUsed, external }
```

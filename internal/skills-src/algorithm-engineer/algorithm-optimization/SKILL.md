---
name: Algorithm Optimization
description: Optimize algorithms: bottleneck identification, caching, parallelization, and space-time tradeoffs.
version: 1.0.0
author: Auralyne
tags: []
---

# Algorithm Optimization

## Purpose
Make algorithms faster without sacrificing correctness — optimization is
measured, not guessed.

## Optimization process

### 1. Profile first
```python
import cProfile
import pstats

cProfile.run('my_function()', 'profile_stats')
p = pstats.Stats('profile_stats')
p.sort_stats('cumulative').print_stats(10)
```

Find the actual bottleneck — don't optimize what isn't slow.

### 2. Algorithmic improvements
- Better complexity (O(n²) → O(n)).
- Better constants (simpler operations).
- Early termination (break when found).
- Pruning (skip branches that can't improve).

### 3. Caching & memoization
```python
from functools import lru_cache

@lru_cache(maxsize=None)
def fibonacci(n):
    if n <= 1:
        return n
    return fibonacci(n-1) + fibonacci(n-2)
# O(2ⁿ) → O(n) with memoization
```

### 4. Space-time tradeoffs
- Precompute lookup tables.
- Trade memory for speed (hash maps, indexes).
- Streaming algorithms (O(1) space) when memory constrained.

### 5. Parallelization
```python
from concurrent.futures import ProcessPoolExecutor

def process_chunk(chunk):
    return expensive_computation(chunk)

with ProcessPoolExecutor() as executor:
    results = list(executor.map(process_chunk, chunks))
```

### 6. Language-level optimizations
- Use built-in functions (C-optimized).
- Avoid unnecessary object creation.
- Use appropriate data structures.
- Compiler hints (where applicable).

## Optimization anti-patterns

- Optimizing before measuring.
- Optimizing the wrong thing (10% of runtime by 2x beats 90% by 10%).
- Premature optimization (optimize after correctness).

---
name: Complexity Analysis
description: Analyze algorithmic complexity: Big-O notation, identify dominant terms, and find optimization opportunities.
version: 1.0.0
author: Auralyne
tags: []
---

# Complexity Analysis

## Purpose
Determine how code scales with input size — the single most important
performance property.

## Big-O quick reference

| Notation | Name | Example |
|----------|------|---------|
| O(1) | Constant | HashMap lookup, array index |
| O(log n) | Logarithmic | Binary search, balanced tree |
| O(n) | Linear | Single loop, filter |
| O(n log n) | Linearithmic | Sort, merge sort |
| O(n²) | Quadratic | Nested loops, bubble sort |
| O(2ⁿ) | Exponential | Naive recursion (fib) |

## Analysis procedure

1. **Identify input size `n`** — what grows? (rows, files, users, bytes)
2. **Count operations per input element** — inner loop body cost.
3. **Multiply by iterations** — nested loops multiply complexity.
4. **State the result**: "This function is O(n²) in the number of skills
   because it compares every skill to every other skill."

## Finding better algorithms

| Slow pattern | Fast replacement | Complexity gain |
|--------------|------------------|-----------------|
| Nested loop search | HashMap lookup | O(n²)→O(n) |
| Sort then search repeatedly | Sort once + binary search | O(n² log n)→O(n log n) |
| Recompute per item | Prefix sums / memoization | O(n²)→O(n) |
| String concat in loop | StringBuilder/join | O(n²)→O(n) |
| Recursive without memo | Dynamic programming | O(2ⁿ)→O(n) |

## Space complexity

Don't forget memory:

- O(1) extra space: in-place algorithms.
- O(n) extra: hash maps, queues, recursion stack.
- O(n²): adjacency matrices, all-pairs computations.
- Trade-off: more space for less time is usually worth it (hash map vs
  nested loop).

## Practical analysis

```python
# O(n²) — compares all pairs
def find_duplicates(items):
    dups = []
    for i in range(len(items)):
        for j in range(i+1, len(items)):
            if items[i] == items[j]:
                dups.append(items[i])
    return dups

# O(n) — hash set tracks seen items
def find_duplicates(items):
    seen, dups = set(), set()
    for item in items:
        if item in seen: dups.add(item)
        seen.add(item)
    return list(dups)
```

At n=10,000: O(n²) = 50M comparisons (~seconds); O(n) = 10K (~ms). The
algorithm choice matters more than any micro-optimization.

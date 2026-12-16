---
name: Complexity Analysis
description: Analyze algorithmic complexity: Big-O notation, amortized analysis, space complexity, and practical bounds.
version: 1.0.0
author: Auralyne
tags: []
---

# Complexity Analysis

## Purpose
Predict how algorithms scale — complexity is the difference between
works-on-my-data and works-on-production-data.

## Big-O notation

Describes upper bound on growth rate:

```python
# O(n) — linear
def find_max(arr):
    max_val = arr[0]
    for x in arr:
        if x > max_val:
            max_val = x
    return max_val

# O(n²) — quadratic
def has_duplicate(arr):
    for i in range(len(arr)):
        for j in range(i + 1, len(arr)):
            if arr[i] == arr[j]:
                return True
    return False

# O(log n) — logarithmic (binary search)
def binary_search(arr, target):
    left, right = 0, len(arr) - 1
    while left <= right:
        mid = (left + right) // 2
        if arr[mid] == target:
            return mid
        elif arr[mid] < target:
            left = mid + 1
        else:
            right = mid - 1
    return -1
```

## Complexity rules

- Drop constants: O(2n) = O(n).
- Drop lower-order terms: O(n² + n) = O(n²).
- Different variables: O(n + m) stays.
- Nested loops multiply: O(n × m).

## Amortized analysis

Average cost over sequence of operations:

```python
# Array append — O(1) amortized
# Sometimes O(n) when resizing, but rare enough that average is O(1)
arr = []
for i in range(1000):
    arr.append(i)  # Mostly O(1), occasionally O(n) resize
```

## Space complexity

- O(1): constant extra space (in-place algorithms).
- O(n): linear extra space (hash maps, recursion stack).
- O(n²): quadratic (adjacency matrix).

## Practical complexity

Theoretical complexity assumes:
- Uniform memory access (cache effects ignored).
- Equal cost for all operations.
- Infinite memory.

In practice:
- Cache-friendly O(n) can beat cache-unfriendly O(log n).
- Constants matter for small n.
- Branch prediction affects real performance.

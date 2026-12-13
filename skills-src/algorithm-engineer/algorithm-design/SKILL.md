---
name: Algorithm Design
description: Design algorithms: problem decomposition, technique selection, correctness proofs, and complexity analysis.
version: 1.0.0
author: Auralyne
tags: []
---

# Algorithm Design

## Purpose
Create algorithms that solve problems efficiently and correctly — design
is about choosing the right approach, not just writing code.

## Design process

### 1. Understand the problem
- Input format, output format.
- Constraints (size, time, memory).
- Edge cases (empty, single, max, negative).

### 2. Identify the pattern
Common patterns map to common problems:

| Pattern | Problems |
|---------|----------|
| Divide & conquer | Merge sort, quicksort, binary search |
| Dynamic programming | Knapsack, longest common subsequence |
| Greedy | Activity selection, Huffman coding |
| Graph traversal | Shortest path, connected components |
| Sliding window | Substring problems |
| Two pointers | Pair/sum problems in sorted arrays |

### 3. Design the solution
Sketch before coding:
```
Algorithm: TwoSum
Input: sorted array arr, target sum
Output: indices (i, j) where arr[i] + arr[j] = target

Approach: Two pointers
1. left = 0, right = len(arr) - 1
2. While left < right:
   - sum = arr[left] + arr[right]
   - If sum == target: return (left, right)
   - If sum < target: left++
   - Else: right--
3. Return None

Complexity: O(n) time, O(1) space
```

### 4. Prove correctness
- **Loop invariants**: what is always true at each iteration?
- **Base cases**: does it work for edge cases?
- **Termination**: does it always stop?

### 5. Analyze complexity
- Time: count operations as function of n.
- Space: auxiliary space excluding input.
- Drop lower-order terms and constants.

## Common design mistakes

- Optimizing before understanding constraints.
- Choosing algorithm without considering data structure.
- Ignoring cache effects (theoretical O(n) can be slower than O(n log n)
  with better locality).
- Not handling edge cases.

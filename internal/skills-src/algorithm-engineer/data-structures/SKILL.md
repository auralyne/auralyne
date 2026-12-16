---
name: Data Structures
description: Choose and implement data structures: arrays, linked lists, trees, graphs, hash tables, and heaps.
version: 1.0.0
author: Auralyne
tags: []
---

# Data Structures

## Purpose
The right data structure makes algorithms fast — wrong choice makes even
simple algorithms slow.

## Core structures

### Arrays & Lists
```python
# Contiguous memory, O(1) access, O(n) insert/delete
arr = [1, 2, 3, 4, 5]
arr[0]        # O(1)
arr.append(6) # O(1) amortized
arr.insert(0, 0)  # O(n)
```

Use for: sequential access, random access, small insertions at end.

### Hash Tables
```python
# Key-value pairs, O(1) average lookup
hash_map = {}
hash_map['key'] = 'value'
hash_map['key']        # O(1) average
```

Use for: fast lookup, deduplication, frequency counting.
Watch for: hash collisions, iteration order.

### Linked Lists
```python
# Nodes with pointers, O(1) insert/delete at known position
# O(n) access
class Node:
    def __init__(self, val):
        self.val = val
        self.next = None
```

Use for: frequent insertions/deletions, unknown size.
Avoid for: random access (cache unfriendly).

### Trees
```python
# Hierarchical data, O(log n) balanced operations
class TreeNode:
    def __init__(self, val):
        self.val = val
        self.left = None
        self.right = None
```

Types: BST, AVL, Red-Black, B-Tree, Trie.
Use for: sorted data, range queries, hierarchical structures.

### Heaps
```python
# Priority queue, O(log n) insert/extract-min
import heapq
heap = [1, 3, 5, 7, 9]
heapq.heappush(heap, 2)  # O(log n)
min_val = heapq.heappop(heap)  # O(log n)
```

Use for: priority queues, top-k problems, Dijkstra's algorithm.

### Graphs
```python
# Nodes + edges, adjacency list representation
graph = {
    'A': ['B', 'C'],
    'B': ['D'],
    'C': ['D', 'E'],
    'D': ['F'],
    'E': ['F'],
    'F': []
}
```

Use for: networks, dependencies, social graphs, pathfinding.

---
name: Cpp Memory Management
description: Master C++ memory: stack vs heap, smart pointers, RAII, and avoiding memory leaks.
version: 1.0.0
author: Auralyne
tags: []
---

# C++ Memory Management

## Purpose
Manage memory correctly — C++ gives you control, which means responsibility.

## Stack vs. Heap

### Stack allocation
```cpp
// Automatic, fast, limited size
int x = 5;
int arr[100];
std::string s = "hello";  // SSO may keep small strings on stack

// Scope determines lifetime
void function() {
    int local = 42;  // Created on entry
    // ... use local
}  // Destroyed on exit
```

### Heap allocation
```cpp
// Manual — you must delete
int* ptr = new int(5);
delete ptr;  // Forget this = leak

// Smart pointers — automatic
std::unique_ptr<int> uptr = std::make_unique<int>(5);
std::shared_ptr<int> sptr = std::make_shared<int>(5);
std::weak_ptr<int> wptr = sptr;  // Non-owning
```

## Smart pointers

### unique_ptr — exclusive ownership
```cpp
std::unique_ptr<Resource> resource = std::make_unique<Resource>();

// Can't copy, only move
std::unique_ptr<Resource> resource2 = std::move(resource);
// resource is now nullptr
```

### shared_ptr — shared ownership
```cpp
std::shared_ptr<Resource> ptr1 = std::make_shared<Resource>();
std::shared_ptr<Resource> ptr2 = ptr1;  // Both own

// Reference counting — freed when last ptr destroyed
std::cout << "Use count: " << ptr1.use_count() << "
";  // 2
```

### weak_ptr — non-owning reference
```cpp
std::shared_ptr<Resource> shared = std::make_shared<Resource>();
std::weak_ptr<Resource> weak = shared;

// Check if still alive
if (auto locked = weak.lock()) {
    // Use locked (shared_ptr)
} else {
    // Object already destroyed
}
```

## RAII pattern

```cpp
class File {
public:
    File(const std::string& path) {
        file_ = fopen(path.c_str(), "r");
        if (!file_) throw std::runtime_error("Open failed");
    }

    ~File() {
        if (file_) fclose(file_);  // Automatic cleanup
    }

    // Prevent copying
    File(const File&) = delete;
    File& operator=(const File&) = delete;

    // Allow moving
    File(File&& other) noexcept : file_(other.file_) {
        other.file_ = nullptr;
    }

private:
    FILE* file_;
};

// Usage — no manual cleanup
void process() {
    File f("data.txt");  // Opens
    // ... use f
}  // f destructor runs — closes file
```

## Memory leak detection

```bash
# Valgrind
valgrind --leak-check=full ./program

# AddressSanitizer
g++ -fsanitize=address -g ./program

# Output:
# ERROR: LeakSanitizer: detected memory leaks
# Direct leak of 1024 byte(s) in 1 object(s) allocated from:
#     #0 operator new
#     #1 main
```

## Common pitfalls

- **Forgetting delete**: use smart pointers.
- **Double delete**: use unique_ptr or check nullptr.
- **Use after free**: dangling pointers — use smart pointers.
- **Memory fragmentation**: allocate large blocks, reuse.
- **Stack overflow**: large arrays on stack — use heap.

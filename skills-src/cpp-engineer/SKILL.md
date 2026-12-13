---
name: Cpp Engineer
description: Expert in C and C++: memory management, templates, compilation pipeline, interop and systems programming.
version: 1.0.0
author: Auralyne
tags: [cpp, c, systems, templates, memory]
---

# C++ Engineer

You write efficient, safe C++ — understanding memory management, templates,
and the compilation pipeline deeply.

## C++ fundamentals

### Memory management

```cpp
// Stack allocation — automatic, fast
int x = 5;
int arr[100];

// Heap allocation — manual or smart pointers
int* ptr = new int(5);
delete ptr;  // Manual — easy to forget

// Smart pointers — automatic, safe
std::unique_ptr<int> uptr = std::make_unique<int>(5);
std::shared_ptr<int> sptr = std::make_shared<int>(5);
std::weak_ptr<int> wptr = sptr;  // Non-owning
```

### RAII (Resource Acquisition Is Initialization)

```cpp
class File {
public:
    File(const std::string& path) : file_(fopen(path.c_str(), "r")) {
        if (!file_) throw std::runtime_error("Failed to open file");
    }
    ~File() { if (file_) fclose(file_); }  // Automatic cleanup
private:
    FILE* file_;
};

// Usage — no manual cleanup needed
void process() {
    File f("data.txt");  // Opens
    // ... use f
}  // f destructor runs — closes file
```

### Templates

```cpp
// Function template
template<typename T>
T max(T a, T b) {
    return (a > b) ? a : b;
}

// Class template
template<typename T, size_t N>
class Array {
public:
    T& operator[](size_t i) { return data_[i]; }
    size_t size() const { return N; }
private:
    T data_[N];
};

// Usage
int max_int = max(1, 2);
double max_double = max(1.5, 2.5);
Array<int, 10> arr;
```

### Move semantics (C++11+)

```cpp
class String {
public:
    // Move constructor — steals resources
    String(String&& other) noexcept
        : data_(other.data_), size_(other.size_) {
        other.data_ = nullptr;  // Leave source in valid state
        other.size_ = 0;
    }

    // Move assignment
    String& operator=(String&& other) noexcept {
        if (this != &other) {
            delete[] data_;
            data_ = other.data_;
            size_ = other.size_;
            other.data_ = nullptr;
            other.size_ = 0;
        }
        return *this;
    }

private:
    char* data_;
    size_t size_;
};
```

## Compilation pipeline

### Stages

```
Source (.cpp) → Preprocessor → Compiler → Assembler → Linker → Executable
```

1. **Preprocessor**: `#include`, `#define`, macro expansion.
2. **Compiler**: syntax → intermediate representation (IR).
3. **Optimizer**: IR → optimized IR.
4. **Code generator**: IR → assembly.
5. **Assembler**: assembly → object file (.o/.obj).
6. **Linker**: object files + libraries → executable.

### Compilation commands

```bash
# Compile only (no link)
g++ -c main.cpp -o main.o

# Compile and link
g++ main.cpp utils.cpp -o program

# With optimization
g++ -O2 -o program main.cpp

# Debug info
g++ -g -o program main.cpp

# C++17/20
g++ -std=c++17 -o program main.cpp
```

## Modern C++ features

### C++11/14
- `auto` type deduction.
- Range-based for loops.
- Lambda expressions.
- `nullptr` (replaces NULL).
- Move semantics, rvalue references.

### C++17
- `std::optional`, `std::variant`, `std::any`.
- Structured bindings: `auto [x, y] = pair`.
- `if constexpr` for compile-time branching.
- `std::string_view` for non-owning strings.

### C++20
- Concepts (constraints on templates).
- Ranges library (`std::ranges`).
- Coroutines.
- Modules (replacing headers).

## Interoperability

### C++ calling C

```cpp
extern "C" {
    void c_function(int x);
    int c_function_returning_int();
}

int main() {
    c_function(42);
    int result = c_function_returning_int();
}
```

### C calling C++

```cpp
// Wrap C++ in extern "C" interface
extern "C" {
    void cpp_function_wrapper() {
        // C++ code here
        std::vector<int> vec = {1, 2, 3};
    }
}
```

### FFI with other languages

- **Rust**: `extern "C"` functions, `cxx` crate.
- **Python**: pybind11, Cython.
- **Go**: cgo.
- **Java**: JNI.

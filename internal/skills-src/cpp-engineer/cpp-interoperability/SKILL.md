---
name: Cpp Interoperability
description: Interoperate with other languages: C FFI, Rust, Python, and system APIs.
version: 1.0.0
author: Auralyne
tags: []
---

# Interoperability

## Purpose
C++ excels at interop — connect with C, Rust, Python, and system APIs.

## C++ calling C

### extern "C" linkage
```cpp
// Declare C functions
extern "C" {
    void c_function(int x);
    int c_function_returning_int();
    void* c_malloc(size_t size);
    void c_free(void* ptr);
}

int main() {
    c_function(42);
    int result = c_function_returning_int();
    return 0;
}
```

### C header in C++
```cpp
// mylib.h (C header)
#ifndef MYLIB_H
#define MYLIB_H

#ifdef __cplusplus
extern "C" {
#endif

void c_function(int x);
int c_function_returning_int();

#ifdef __cplusplus
}
#endif

#endif
```

```cpp
// mylib.cpp (C implementation)
#include "mylib.h"

void c_function(int x) {
    // C code
}
```

```cpp
// main.cpp (C++ usage)
#include "mylib.h"

int main() {
    c_function(42);  // Calls C function
    return 0;
}
```

## C calling C++

### Wrapper approach
```cpp
// C++ implementation
class MyClass {
public:
    void doSomething() { /* C++ code */ }
};

// C-compatible wrapper
extern "C" {
    void* myclass_create() {
        return new MyClass();
    }

    void myclass_do_something(void* obj) {
        static_cast<MyClass*>(obj)->doSomething();
    }

    void myclass_destroy(void* obj) {
        delete static_cast<MyClass*>(obj);
    }
}
```

```c
// C code
#include <stdio.h>

extern void* myclass_create();
extern void myclass_do_something(void* obj);
extern void myclass_destroy(void* obj);

int main() {
    void* obj = myclass_create();
    myclass_do_something(obj);
    myclass_destroy(obj);
    return 0;
}
```

## Rust interop

### Rust calling C++
```rust
// Rust code
extern "C" {
    fn cpp_function(x: i32) -> i32;
}

fn main() {
    let result = unsafe { cpp_function(42) };
    println!("Result: {}", result);
}
```

### C++ calling Rust
```rust
// Rust code with #[no_mangle]
#[no_mangle]
pub extern "C" fn rust_function(x: i32) -> i32 {
    x * 2
}
```

```cpp
// C++ code
extern "C" {
    int rust_function(int x);
}

int main() {
    int result = rust_function(21);  // Returns 42
    return 0;
}
```

## Python interop (pybind11)

```cpp
#include <pybind11/pybind11.h>

namespace py = pybind11;

int add(int a, int b) {
    return a + b;
}

PYBIND11_MODULE(my_module, m) {
    m.def("add", &add, "Add two numbers");
}
```

```python
import my_module
result = my_module.add(2, 3)  # 5
```

## System APIs

### POSIX (Linux/macOS)
```cpp
#include <unistd.h>
#include <sys/stat.h>

int main() {
    // Get current directory
    char cwd[PATH_MAX];
    getcwd(cwd, sizeof(cwd));

    // File operations
    struct stat st;
    if (stat("file.txt", &st) == 0) {
        printf("File size: %ld
", st.st_size);
    }
}
```

### Windows API
```cpp
#include <windows.h>

int main() {
    // Get system info
    SYSTEM_INFO sysInfo;
    GetSystemInfo(&sysInfo);

    // File operations
    HANDLE hFile = CreateFile("file.txt", GENERIC_READ, 0, NULL,
                              OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (hFile != INVALID_HANDLE_VALUE) {
        CloseHandle(hFile);
    }
}
```

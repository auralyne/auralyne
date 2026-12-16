---
name: Compilation and Build
description: Understand C++ compilation: preprocessing, compilation, linking, build systems, and debugging.
version: 1.0.0
author: Auralyne
tags: []
---

# Compilation & Build

## Purpose
Understand how C++ code becomes executables — and how to debug build issues.

## Compilation pipeline

```
Source (.cpp)
    ↓
Preprocessor (.i)
    ↓ #include, #define, macro expansion
Compiler (.s)
    ↓ Syntax → Assembly
Assembler (.o)
    ↓ Assembly → Object file
Linker
    ↓ Object files + Libraries → Executable
```

## Compilation commands

### Basic compilation
```bash
# Compile only (no link)
g++ -c main.cpp -o main.o

# Compile and link
g++ main.cpp -o program

# Multiple files
g++ main.cpp utils.cpp -o program
```

### Optimization levels
```bash
-O0    # No optimization (debugging)
-O1    # Basic optimization
-O2    # Recommended for release
-O3    # Aggressive optimization
-Os    # Optimize for size
```

### Debug info
```bash
-g      # Include debug symbols
gdb ./program  # Debug with GDB
```

### C++ standard
```bash
-std=c++11
-std=c++14
-std=c++17
-std=c++20
```

## Build systems

### Make
```makefile
CXX = g++
CXXFLAGS = -std=c++17 -O2 -Wall -Wextra
TARGET = program
SRCS = main.cpp utils.cpp
OBJS = $(SRCS:.cpp=.o)

$(TARGET): $(OBJS)
	$(CXX) $(CXXFLAGS) -o $@ $^

%.o: %.cpp
	$(CXX) $(CXXFLAGS) -c $< -o $@

clean:
	rm -f $(OBJS) $(TARGET)
```

### CMake
```cmake
cmake_minimum_required(VERSION 3.16)
project(MyProject CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_executable(program
    src/main.cpp
    src/utils.cpp
)

target_include_directories(program PRIVATE include/)
target_link_libraries(program PRIVATE pthread)
```

```bash
mkdir build && cd build
cmake ..
make
```

### Meson (modern alternative)
```meson
project('myproject', 'cpp')

executable('program',
    'src/main.cpp',
    'src/utils.cpp',
    dependencies: dependency('threads')
)
```

## Debugging techniques

### Compiler warnings
```bash
-Wall        # Enable all warnings
-Wextra      # Extra warnings
-Werror      # Treat warnings as errors
-Wpedantic   # Strict ISO compliance
```

### Sanitizers
```bash
# AddressSanitizer — memory errors
-fsanitize=address

# UndefinedBehaviorSanitizer — UB detection
-fsanitize=undefined

# ThreadSanitizer — data races
-fsanitize=thread

# Combined
g++ -fsanitize=address,undefined -g program.cpp
```

### Debugger (GDB)
```bash
gdb ./program
(gdb) break main
(gdb) run
(gdb) next
(gdb) print variable
(gdb) backtrace
```

## Common build issues

### Undefined reference
```
undefined reference to `function_name'
```
- Missing source file in build.
- Function declared but not defined.
- Linking order wrong (libraries after objects).

### Multiple definition
```
multiple definition of `variable'
```
- Same symbol defined in multiple files.
- Missing `inline` or `static`.

### Header not found
```
fatal error: header.h: No such file or directory
```
- Missing include path: `-I/path/to/include`.
- Header file not in include directory.

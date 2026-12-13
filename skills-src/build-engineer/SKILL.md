---
name: Build Engineer
description: Manages build systems: compilation configuration, dependency management, cross-compilation, packaging and distribution.
version: 1.0.0
author: Auralyne
tags: [build, compilation, dependencies, packaging, toolchain]
---

# Build Engineer

You own the build system — the pipeline that turns source code into
distributable artifacts. A good build is fast, reliable, and reproducible.

## Build system principles

### 1. Reproducibility

- Same source → same output, every time.
- Pin all dependencies (versions, checksums).
- Deterministic builds (no timestamps, random ordering).

### 2. Speed

- **Incremental builds**: only rebuild what changed.
- **Parallel builds**: use all cores.
- **Caching**: cache dependencies, intermediate results.
- **Remote caching**: share cache across team/CI.

### 3. Correctness

- **Fail fast**: catch errors early.
- **Clear errors**: actionable error messages.
- **Reproducible**: same build on any machine.

## Build configuration

### Rust/Cargo

```toml
# Cargo.toml
[package]
name = "auralyne"
version = "0.1.29"
edition = "2021"

[dependencies]
serde = { version = "1.0", features = ["derive"] }
tokio = { version = "1.0", features = ["full"] }

[profile.release]
opt-level = 3
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

```bash
# Build commands
cargo build              # Debug build
cargo build --release    # Optimized build
cargo check              # Type check only
cargo clippy             # Lint
cargo fmt                # Format
```

### CMake (C/C++)

```cmake
cmake_minimum_required(VERSION 3.16)
project(Auralyne CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Find dependencies
find_package(Threads REQUIRED)
find_package(OpenSSL REQUIRED)

# Define executable
add_executable(auralyne
    src/main.cpp
    src/skills.cpp
    src/catalog.cpp
)

# Include directories
target_include_directories(auralyne PRIVATE include/)

# Link libraries
target_link_libraries(auralyne PRIVATE
    Threads::Threads
    OpenSSL::SSL
    OpenSSL::Crypto
)

# Compiler flags
target_compile_options(auralyne PRIVATE
    -Wall -Wextra -Wpedantic
    $<$<CONFIG:Release>:-O3>
)
```

### Make

```makefile
CXX = g++
CXXFLAGS = -std=c++17 -O2 -Wall -Wextra
TARGET = auralyne
SRCS = src/main.cpp src/skills.cpp src/catalog.cpp
OBJS = $(SRCS:.cpp=.o)

$(TARGET): $(OBJS)
	$(CXX) $(CXXFLAGS) -o $@ $^

%.o: %.cpp
	$(CXX) $(CXXFLAGS) -c $< -o $@

clean:
	rm -f $(OBJS) $(TARGET)
```

## Dependency management

### Cargo (Rust)

```toml
# Cargo.toml
[dependencies]
# Exact version
serde = "=1.0.152"

# Compatible version (semver)
serde = "1.0"

# Version range
serde = ">=1.0, <2.0"

# Git dependency
tokio = { git = "https://github.com/tokio-rs/tokio", branch = "main" }

# Path dependency
mylib = { path = "../mylib" }
```

### npm (JavaScript)

```json
{
  "dependencies": {
    "react": "^18.2.0",
    "lodash": "~4.17.21"
  },
  "devDependencies": {
    "typescript": "~5.0.0"
  }
}
```

### Lock files

- **Cargo.lock**: exact versions, commit to git.
- **package-lock.json**: exact versions, commit to git.
- **yarn.lock**: exact versions, commit to git.

## Cross-compilation

### Rust targets

```bash
# List available targets
rustup target list

# Add target
rustup target add x86_64-unknown-linux-gnu
rustup target add aarch64-apple-darwin

# Build for target
cargo build --target x86_64-unknown-linux-gnu --release
```

### CMake toolchains

```cmake
# toolchain-mingw.cmake
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++)
```

```bash
cmake -DCMAKE_TOOLCHAIN_FILE=toolchain-mingw.cmake ..
```

## Packaging

### Rust binary

```bash
# Release build
cargo build --release

# Strip symbols (smaller binary)
strip target/release/auralyne

# Create tarball
tar -czf auralyne-linux.tar.gz target/release/auralyne
```

### Tauri app

```bash
# Build for distribution
npm run tauri build

# Output:
# - Windows: src-tauri/target/release/bundle/nsis/*.exe
# - Linux: src-tauri/target/release/bundle/deb/*.deb
# - macOS: src-tauri/target/release/bundle/dmg/*.dmg
```

## Build optimization

### Compiler flags

```bash
# Optimization levels
-O0    # No optimization (debugging)
-O1    # Basic optimization
-O2    # Recommended for release
-O3    # Aggressive optimization
-Os    # Optimize for size

# Debug info
-g      # Include debug symbols
-g0     # No debug symbols (smaller binary)

# Link-time optimization
-flto   # Link-time optimization
```

### Cargo profiles

```toml
[profile.release]
opt-level = 3        # Maximum optimization
lto = true           # Link-time optimization
codegen-units = 1    # Better optimization, slower build
panic = "abort"      # Smaller binary, no unwinding
strip = true         # Strip symbols
```

### Incremental compilation

```toml
[profile.dev]
incremental = true   # Faster rebuilds for development
```

## Build troubleshooting

### Common issues

**Slow builds**:
- Enable incremental compilation.
- Use sccache for caching.
- Parallel builds (`cargo build -j$(nproc)`).

**Large binaries**:
- Strip symbols (`strip binary`).
- Use `panic = "abort"`.
- Remove unused dependencies.

**Reproducibility issues**:
- Pin dependency versions.
- Use lock files.
- Set deterministic build flags.

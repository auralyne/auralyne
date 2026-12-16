---
name: Build Configuration
description: Configure build systems: compiler flags, optimization levels, feature flags, and build profiles.
version: 1.0.0
author: Auralyne
tags: []
---

# Build Configuration

## Purpose
Configure builds for different scenarios — development, testing,
production.

## Rust/Cargo profiles

### Development profile (default)
```toml
[profile.dev]
opt-level = 0          # No optimization (fast compile)
debug = true           # Debug symbols
overflow-checks = true # Runtime overflow checks
incremental = true     # Faster rebuilds
```

### Release profile
```toml
[profile.release]
opt-level = 3          # Maximum optimization
lto = true             # Link-time optimization
codegen-units = 1      # Better optimization
panic = "abort"        # Smaller binary, no unwinding
strip = true           # Strip symbols
debug = false          # No debug symbols
```

### Custom profiles
```toml
[profile.bench]
inherits = "release"
debug = true           # Keep debug symbols for profiling
```

## Compiler flags

### GCC/Clang
```bash
# Optimization
-O0    # No optimization (debugging)
-O1    # Basic optimization
-O2    # Recommended for release
-O3    # Aggressive optimization
-Os    # Optimize for size

# Debug info
-g      # Include debug symbols
-g0     # No debug symbols

# Warnings
-Wall   # Enable all warnings
-Wextra # Extra warnings
-Werror # Treat warnings as errors
-Wpedantic # Strict ISO compliance

# Link-time optimization
-flto   # Link-time optimization
```

### MSVC (Windows)
```bash
# Optimization
/O2     # Maximum speed
/O1     # Minimum size
/Od     # Disable optimization (debugging)

# Debug info
/Z7     # C7 format debug info
/Zi     # Program database debug info

# Warnings
/W4     # Warning level 4
/WX     # Treat warnings as errors
```

## Feature flags

### Cargo features
```toml
[features]
default = ["std"]
std = []
serde = ["dep:serde"]
async = ["tokio"]

[dependencies]
serde = { version = "1.0", optional = true }
tokio = { version = "1.0", optional = true }
```

```bash
# Build with specific features
cargo build --features serde
cargo build --no-default-features --features async
```

### CMake options
```cmake
option(BUILD_TESTS "Build tests" ON)
option(BUILD_DOCS "Build documentation" OFF)
option(USE_OPENSSL "Use OpenSSL" ON)

if(BUILD_TESTS)
    enable_testing()
    add_subdirectory(tests)
endif()
```

```bash
cmake -DBUILD_TESTS=OFF -DUSE_OPENSSL=OFF ..
```

## Environment-specific builds

### Development
```bash
cargo build                    # Debug build
cargo run                      # Build and run
cargo test                     # Build and test
```

### Testing
```bash
cargo test --release           # Optimized tests
cargo bench                    # Benchmarks
```

### Production
```bash
cargo build --release          # Optimized build
strip target/release/binary    # Strip symbols
tar -czf release.tar.gz target/release/binary
```

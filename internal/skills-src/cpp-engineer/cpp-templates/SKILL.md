---
name: Cpp Templates
description: Template metaprogramming: function/class templates, SFINAE, concepts, and compile-time computation.
version: 1.0.0
author: Auralyne
tags: []
---

# C++ Templates

## Purpose
Write generic code that works with any type — templates are C++'s generics.

## Function templates

```cpp
template<typename T>
T max(T a, T b) {
    return (a > b) ? a : b;
}

// Usage
int result1 = max(1, 2);
double result2 = max(1.5, 2.5);
std::string result3 = max(std::string("a"), std::string("b"));
```

## Class templates

```cpp
template<typename T, size_t N>
class Array {
public:
    T& operator[](size_t i) { return data_[i]; }
    size_t size() const { return N; }

private:
    T data_[N];
};

// Usage
Array<int, 10> intArray;
Array<std::string, 5> stringArray;
```

## Template specialization

```cpp
// Primary template
template<typename T>
struct TypeName {
    static const char* name() { return "unknown"; }
};

// Specialization for int
template<>
struct TypeName<int> {
    static const char* name() { return "int"; }
};

// Specialization for double
template<>
struct TypeName<double> {
    static const char* name() { return "double"; }
};

// Usage
std::cout << TypeName<int>::name() << "
";    // "int"
std::cout << TypeName<double>::name() << "
"; // "double"
```

## SFINAE (Substitution Failure Is Not An Error)

```cpp
// Enable function only for integral types
template<typename T>
typename std::enable_if<std::is_integral<T>::value, T>::type
double_it(T value) {
    return value * 2;
}

// Won't compile for non-integral types
double_it(5);      // OK — int
double_it(5.5);    // ERROR — double is not integral
```

## Concepts (C++20)

```cpp
// Define concept
template<typename T>
concept Numeric = std::is_arithmetic_v<T>;

// Use concept
template<Numeric T>
T add(T a, T b) {
    return a + b;
}

// Constrain template
template<typename T>
    requires Numeric<T>
T multiply(T a, T b) {
    return a * b;
}
```

## Template metaprogramming

```cpp
// Compile-time factorial
template<int N>
struct Factorial {
    static const int value = N * Factorial<N - 1>::value;
};

template<>
struct Factorial<0> {
    static const int value = 1;
};

// Usage
std::cout << Factorial<5>::value << "
";  // 120
```

## Common patterns

### Perfect forwarding
```cpp
template<typename T>
void process(T&& arg) {  // Forwarding reference
    // arg can be lvalue or rvalue
    use(std::forward<T>(arg));
}
```

### Variadic templates
```cpp
template<typename... Args>
void print(Args... args) {
    (std::cout << ... << args) << "
";
}

// Usage
print(1, "hello", 3.14);  // 1hello3.14
```

### CRTP (Curiously Recurring Template Pattern)
```cpp
template<typename Derived>
class Base {
public:
    void interface() {
        static_cast<Derived*>(this)->implementation();
    }
};

class MyClass : public Base<MyClass> {
public:
    void implementation() {
        std::cout << "MyClass implementation
";
    }
};
```

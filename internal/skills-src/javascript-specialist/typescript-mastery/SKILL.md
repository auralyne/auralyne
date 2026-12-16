---
name: TypeScript Mastery
description: Advanced TypeScript: generics, conditional types, mapped types, type guards, and strict configuration.
version: 1.0.0
author: Auralyne
tags: []
---

# TypeScript Mastery

## Purpose
Use TypeScript's type system to catch errors at compile time and improve
developer experience.

## Strict configuration

```json
{
  "compilerOptions": {
    "strict": true,
    "noImplicitAny": true,
    "strictNullChecks": true,
    "strictFunctionTypes": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noImplicitReturns": true,
    "noFallthroughCasesInSwitch": true
  }
}
```

## Advanced types

### Generics
```typescript
// Basic generic
function identity<T>(arg: T): T {
  return arg;
}

// Generic constraints
function getProperty<T, K extends keyof T>(obj: T, key: K): T[K] {
  return obj[key];
}

// Generic interfaces
interface Repository<T> {
  find(id: string): Promise<T | null>;
  save(entity: T): Promise<void>;
  delete(id: string): Promise<void>;
}

// Generic classes
class Stack<T> {
  private items: T[] = [];
  push(item: T): void { this.items.push(item); }
  pop(): T | undefined { return this.items.pop(); }
}
```

### Conditional types
```typescript
// Extract return type
type ReturnType<T> = T extends (...args: any[]) => infer R ? R : never;
type Fn = () => string;
type Result = ReturnType<Fn>;  // string

// Exclude types
type NonNullable<T> = T extends null | undefined ? never : T;
type Result = NonNullable<string | null>;  // string

// Infer in conditional types
type ElementType<T> = T extends (infer U)[] ? U : never;
type Num = ElementType<number[]>;  // number
```

### Mapped types
```typescript
// Make all properties optional
type Partial<T> = {
  [K in keyof T]?: T[K];
};

// Make all properties required
type Required<T> = {
  [K in keyof T]-?: T[K];
};

// Make all properties readonly
type Readonly<T> = {
  readonly [K in keyof T]: T[K];
};

// Pick/omit
type Pick<T, K extends keyof T> = {
  [P in K]: T[P];
};

type Omit<T, K extends keyof any> = Pick<T, Exclude<keyof T, K>>;
```

### Template literal types
```typescript
// Event handler types
type EventName = `on${Capitalize<string>}`;
// 'onclick', 'onmouseover', 'onfocus', etc.

// API endpoint types
type Endpoint = `/api/${string}`;
// '/api/skills', '/api/users', etc.

// CSS property types
type CssProperty = `${string}-${string}`;
// 'font-size', 'background-color', etc.
```

## Type guards & narrowing

```typescript
// Type predicate
function isSkill(obj: unknown): obj is Skill {
  return (
    typeof obj === 'object' &&
    obj !== null &&
    'id' in obj &&
    'name' in obj
  );
}

// Usage
if (isSkill(data)) {
  console.log(data.id);  // TypeScript knows it's Skill
}

// Discriminated unions
type Shape =
  | { kind: 'circle'; radius: number }
  | { kind: 'rectangle'; width: number; height: number };

function area(shape: Shape): number {
  switch (shape.kind) {
    case 'circle': return Math.PI * shape.radius ** 2;
    case 'rectangle': return shape.width * shape.height;
  }
}
```

## Utility types in practice

```typescript
interface Skill {
  id: string;
  name: string;
  description: string;
  version: string;
  tags: string[];
  createdAt: Date;
  updatedAt: Date;
}

// For API responses (omit internal fields)
type SkillResponse = Omit<Skill, 'createdAt' | 'updatedAt'>;

// For forms (all optional except required)
type SkillForm = Partial<Pick<Skill, 'name' | 'description'>> & {
  name: string;  // Required
};

// For readonly API data
type ReadonlySkill = Readonly<Skill>;
```

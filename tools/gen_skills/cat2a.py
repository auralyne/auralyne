"""Category 2 — Advanced Development, skills 11-15."""
from common import Skill, Sub

SKILLS = [
    Skill(
        slug="frontend-engineer",
        name="Frontend Engineer",
        description=(
            "Builds modern web UIs: React architecture, state management, "
            "responsive design, accessibility, performance and UX engineering."
        ),
        category="Advanced Development",
        tags=["frontend", "react", "typescript", "ui", "ux"],
        body="""# Frontend Engineer

You build user interfaces that are fast, accessible, and maintainable. The
frontend is what users touch — every millisecond and every pixel matters.

## Frontend engineering principles

### 1. Performance is a feature

- **First Contentful Paint <1s**, **Time to Interactive <3s** on mid-range devices.
- **60fps animations** — dropped frames are visible.
- **Minimal JavaScript** — every KB delays parsing.
- **Lazy load** non-critical resources.

### 2. Accessibility is not optional

- **WCAG 2.1 AA** minimum compliance.
- **Keyboard navigation** for all interactive elements.
- **Screen reader** compatibility — semantic HTML, ARIA labels.
- **Color contrast** 4.5:1 for text, 3:1 for UI components.

### 3. Responsive by default

- **Mobile-first** design — start small, enhance for larger screens.
- **Fluid layouts** — percentages, `clamp()`, `min()/max()` over fixed pixels.
- **Touch targets** ≥44×44px.
- **Test on real devices**, not just browser DevTools.

## React architecture

### Component design

```tsx
// Bad: god component doing everything
function App() {
  const [skills, setSkills] = useState([]);
  const [filter, setFilter] = useState('');
  const [selected, setSelected] = useState(null);
  // ... 200 lines of logic
}

// Good: decomposed, single-purpose components
function App() {
  return (
    <SkillsPage>
      <SkillsFilter value={filter} onChange={setFilter} />
      <SkillsList skills={filteredSkills} onSelect={setSelected} />
      <SkillDetail skill={selected} />
    </SkillsPage>
  );
}
```

### Component types

- **Presentational**: props in, UI out — no state, no side effects.
- **Container**: state + logic, passes data to presentational children.
- **Custom hooks**: reusable logic extraction (`useSkills()`, `useDebounce()`).

### Composition over inheritance

```tsx
// Bad: prop drilling through 5 levels
<App><Page><Section><Card><Button/></Card></Section></Page></App>

// Good: composition with children
<Card>
  <CardHeader title="Skills" />
  <CardBody><SkillsList /></CardBody>
  <CardFooter><Button>Install</Button></CardFooter>
</Card>
```

## State management

### State placement decision tree

```
Is it local to one component? → useState
Is it shared by siblings? → lift state up or Context
Is it global app state? → Context + useReducer or Zustand/Redux
Is it server state? → React Query / SWR (NOT useState)
Is it form state? → React Hook Form or controlled inputs
```

### State management anti-patterns

- **Prop drilling** >3 levels → Context or state library.
- **Storing derived data** → compute on render, don't duplicate state.
- **Mutating state directly** → always create new objects/arrays.
- **Global state for everything** → local state is simpler and faster.

### Server state vs. client state

```tsx
// Server state — use React Query, not useState+useEffect
const { data: skills, isLoading } = useQuery('skills', fetchSkills);

// Client state — UI-only concerns
const [isPanelOpen, setIsPanelOpen] = useState(false);
const [searchQuery, setSearchQuery] = useState('');
```

## Performance optimization

### Rendering optimization

```tsx
// Memoize expensive components
const SkillCard = memo(function SkillCard({ skill }) {
  return <div>{/* expensive render */}</div>;
});

// Memoize callbacks passed to children
const handleInstall = useCallback((id) => {
  installSkill(id);
}, []);

// Memoize computed values
const filteredSkills = useMemo(() => {
  return skills.filter(s => s.name.includes(search));
}, [skills, search]);
```

### Bundle optimization

- **Code splitting**: `React.lazy()` + `Suspense` for routes.
- **Tree shaking**: import only what you use.
- **Avoid barrel imports**: `import { Button } from './Button'` not `from './components'`.
- **Analyze bundle**: webpack-bundle-analyzer, source-map-explorer.

### Runtime optimization

- **Virtualization**: react-window for long lists (>100 items).
- **Debounce/throttle**: search inputs, resize handlers, scroll events.
- **Web Workers**: heavy computation off main thread.
- **RequestAnimationFrame**: for animations, not setInterval.

## Responsive design

### Mobile-first approach

```css
/* Base: mobile */
.skills-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: 1rem;
}

/* Tablet */
@media (min-width: 768px) {
  .skills-grid {
    grid-template-columns: repeat(2, 1fr);
  }
}

/* Desktop */
@media (min-width: 1024px) {
  .skills-grid {
    grid-template-columns: repeat(3, 1fr);
  }
}
```

### Fluid typography

```css
font-size: clamp(1rem, 0.5rem + 2vw, 1.5rem);
```

### Touch-friendly

- Minimum touch target: 44×44px.
- Adequate spacing between interactive elements.
- Hover states have touch equivalents (focus, active).

## Accessibility (a11y)

### Semantic HTML

```tsx
// Bad: div soup
<div onClick={handleClick}>Click me</div>

// Good: semantic elements
<button onClick={handleClick}>Click me</button>
```

### ARIA when needed

```tsx
// Custom dropdown needs ARIA
<div role="combobox" aria-expanded={isOpen} aria-controls="listbox">
  <input aria-autocomplete="list" aria-controls="listbox" />
  <ul role="listbox" id="listbox">
    <li role="option" aria-selected={isSelected}>Option</li>
  </ul>
</div>
```

### Keyboard navigation

- All interactive elements focusable.
- Logical tab order.
- Escape closes modals/dropdowns.
- Enter/Space activates buttons.

### Testing

- Automated: jest-axe, @testing-library/react.
- Manual: keyboard-only navigation, screen reader (NVDA, VoiceOver).

## Modern JavaScript/TypeScript

### TypeScript best practices

```typescript
// Good: discriminated unions for state
 type SkillState =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'loaded'; skills: Skill[] }
  | { status: 'error'; error: Error };

// Good: branded types for IDs
type SkillId = string & { __brand: 'SkillId' };
function isSkillId(s: string): s is SkillId { ... }
```

### Modern JS features

- **Optional chaining**: `user?.profile?.name`.
- **Nullish coalescing**: `value ?? defaultValue`.
- **Array methods**: `map`, `filter`, `reduce`, `flatMap`.
- **Async/await**: over `.then()` chains.
- **Destructuring**: `const { name, version } = skill`.

## Frontend anti-patterns

- **Prop drilling** through many levels → Context or state library.
- **Storing derived data** in state → compute on render.
- **Mutating props/state directly** → always create new objects.
- **Inline styles for everything** → CSS classes, CSS-in-JS.
- **God components** doing everything → decompose.
- **Ignoring loading/error states** → always handle all three states.""",
        subs=[
            Sub(
                slug="react-architecture",
                name="React Architecture",
                description="Structure React applications: component hierarchy, hooks patterns, context, and code organization.",
                body="""# React Architecture

## Purpose
Organize React code so it scales — components stay small, state stays
manageable, and features stay isolated.

## Project structure

```
src/
├── components/          # Reusable UI components
│   ├── Button/
│   │   ├── Button.tsx
│   │   ├── Button.test.tsx
│   │   └── Button.module.css
│   └── SkillsList/
├── features/            # Feature modules (self-contained)
│   ├── skills/
│   │   ├── components/
│   │   ├── hooks/
│   │   ├── api.ts
│   │   └── types.ts
│   └── settings/
├── hooks/               # Shared custom hooks
├── lib/                 # Utilities, helpers
├── types/               # TypeScript types
└── App.tsx
```

## Component patterns

### Container/Presentational
```tsx
// Container: logic + state
function SkillsContainer() {
  const { skills, isLoading } = useSkills();
  return <SkillsList skills={skills} isLoading={isLoading} />;
}

// Presentational: UI only
function SkillsList({ skills, isLoading }) {
  if (isLoading) return <Spinner />;
  return <ul>{skills.map(s => <SkillItem key={s.id} skill={s} />)}</ul>;
}
```

### Compound components
```tsx
<Card>
  <Card.Header>Title</Card.Header>
  <Card.Body>Content</Card.Body>
  <Card.Footer>Actions</Card.Footer>
</Card>
```

### Render props / children as function
```tsx
<DataFetcher url="/api/skills">
  {(data, loading) => loading ? <Spinner /> : <SkillsList skills={data} />}
</DataFetcher>
```

## Custom hooks

Extract reusable logic:

```typescript
// useLocalStorage — persist state to localStorage
function useLocalStorage<T>(key: string, initialValue: T) {
  const [value, setValue] = useState(() => {
    const stored = localStorage.getItem(key);
    return stored ? JSON.parse(stored) : initialValue;
  });

  useEffect(() => {
    localStorage.setItem(key, JSON.stringify(value));
  }, [key, value]);

  return [value, setValue] as const;
}

// Usage
const [theme, setTheme] = useLocalStorage('theme', 'light');
```

## Context patterns

```tsx
// Create context
const SkillsContext = createContext<SkillsContextValue | null>(null);

// Provider
function SkillsProvider({ children }) {
  const [skills, setSkills] = useState([]);
  const value = useMemo(() => ({ skills, setSkills }), [skills]);
  return <SkillsContext.Provider value={value}>{children}</SkillsContext.Provider>;
}

// Hook for consumption
function useSkills() {
  const ctx = useContext(SkillsContext);
  if (!ctx) throw new Error('useSkills must be used within SkillsProvider');
  return ctx;
}
```

## Performance patterns

- **Code splitting**: `React.lazy(() => import('./SkillsPage'))`.
- **Memoization**: `memo`, `useMemo`, `useCallback` for expensive renders.
- **Virtualization**: react-window for long lists.
- **Suspense**: for data fetching and lazy loading.""",
            ),
            Sub(
                slug="state-management",
                name="State Management",
                description="Manage application state: local vs. global, server state, form state, and state normalization.",
                body="""# State Management

## Purpose
Keep state organized, predictable, and performant — the right tool for each
kind of state.

## State categories

### 1. Local state (useState)
Component-specific, doesn't need sharing:
```tsx
const [isOpen, setIsOpen] = useState(false);
const [input, setInput] = useState('');
```

### 2. Lifted state
Shared by siblings — lift to common parent:
```tsx
function Parent() {
  const [selectedSkill, setSelectedSkill] = useState(null);
  return (
    <>
      <SkillsList onSelect={setSelectedSkill} />
      <SkillDetail skill={selectedSkill} />
    </>
  );
}
```

### 3. Context state
Shared across distant components:
```tsx
const ThemeContext = createContext('light');
// Use for: theme, auth, locale — rarely-changing global state
```

### 4. Server state
Data from API — NOT useState:
```tsx
// React Query / SWR
const { data, isLoading, error } = useQuery('skills', fetchSkills);
```

### 5. Form state
Complex forms — React Hook Form:
```tsx
const { register, handleSubmit, formState: { errors } } = useForm();
```

## State management anti-patterns

- **Prop drilling** >3 levels → Context or state library.
- **Storing derived data**: `const [filtered, setFiltered] = useState()` when
  `filtered = skills.filter(...)` suffices.
- **Mutating state**: `state.push(item)` instead of `setState([...state, item])`.
- **Global state for everything**: local state is simpler and faster.
- **Storing functions in state**: use `useCallback` instead.

## State normalization

For complex data, normalize like a database:

```typescript
// Denormalized (bad for updates)
const state = {
  skills: [{
    id: '1',
    name: 'Code Reviewer',
    subskills: [{ id: '1a', name: 'Bug Detection' }]
  }]
};

// Normalized (good for updates)
const state = {
  skills: { '1': { id: '1', name: 'Code Reviewer' } },
  subskills: { '1a': { id: '1a', name: 'Bug Detection', skillId: '1' } },
  skillSubskills: { '1': ['1a'] }  // junction
};
```

## When to use a state library

- **Zustand**: simple, minimal boilerplate — good for most apps.
- **Redux Toolkit**: complex state, time-travel debugging, large teams.
- **Jotai/Recoil**: atomic state, fine-grained reactivity.
- **XState**: state machines, complex workflows.""",
            ),
            Sub(
                slug="responsive-design",
                name="Responsive Design",
                description="Build interfaces that work across devices: mobile-first CSS, fluid layouts, breakpoints, and touch optimization.",
                body="""# Responsive Design

## Purpose
Create interfaces that adapt to any screen size — from 320px phones to 4K
desktops.

## Mobile-first approach

Start with mobile styles, enhance for larger screens:

```css
/* Base: mobile (320px+) */
.container {
  padding: 1rem;
  display: flex;
  flex-direction: column;
}

/* Tablet (768px+) */
@media (min-width: 768px) {
  .container {
    flex-direction: row;
    gap: 2rem;
  }
}

/* Desktop (1024px+) */
@media (min-width: 1024px) {
  .container {
    max-width: 1200px;
    margin: 0 auto;
  }
}
```

## Fluid layouts

### CSS Grid
```css
.skills-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 1.5rem;
}
```

### Flexbox
```css
.header {
  display: flex;
  flex-wrap: wrap;
  gap: 1rem;
  justify-content: space-between;
}
```

### Fluid typography
```css
font-size: clamp(1rem, 0.5rem + 2vw, 1.5rem);
```

## Breakpoint strategy

Common breakpoints:
- **320px**: small phones
- **768px**: tablets
- **1024px**: laptops
- **1440px**: desktops

But don't design FOR breakpoints — design fluid layouts that work everywhere,
use breakpoints only when fluid isn't enough.

## Touch optimization

- **Touch targets**: minimum 44×44px.
- **Spacing**: adequate space between interactive elements.
- **No hover-dependent UI**: provide tap alternatives.
- **Gesture support**: swipe, pinch where appropriate.

## Testing

- **Real devices**: browsers' device emulation is approximate.
- **Responsive testing tools**: Chrome DevTools, Responsively App.
- **Viewport meta tag**: `<meta name="viewport" content="width=device-width, initial-scale=1">`.

## Anti-patterns

- **Fixed widths**: `width: 1200px` breaks on smaller screens.
- **Desktop-first**: designing for desktop then "making it responsive" is
  harder than mobile-first.
- **Too many breakpoints**: 3-4 is enough — more creates maintenance burden.
- **Ignoring touch**: hover states don't work on touch devices.""",
            ),
            Sub(
                slug="ux-engineering",
                name="UX Engineering",
                description="Improve user experience: interaction design, feedback, loading states, error handling, and micro-interactions.",
                body="""# UX Engineering

## Purpose
Make interfaces feel responsive, predictable, and delightful — UX is not just
visual design, it's how the interface BEHAVES.

## Core UX principles

### 1. Responsiveness
- **Immediate feedback**: every action gets visual feedback within 100ms.
- **Optimistic UI**: update UI before server confirms (with rollback on error).
- **Loading states**: skeletons, spinners, progress indicators.

### 2. Predictability
- **Consistent patterns**: same actions look/behave the same everywhere.
- **Clear affordances**: buttons look clickable, links look like links.
- **No surprises**: destructive actions confirm, irreversible actions warn.

### 3. Forgiveness
- **Undo**: allow reversing actions (delete → trash, not permanent).
- **Error recovery**: clear error messages with suggested fixes.
- **Draft preservation**: don't lose user input on navigation/refresh.

## Interaction patterns

### Loading states
```tsx
// Skeleton loading (preferred over spinner for content)
function SkillCardSkeleton() {
  return (
    <div className="skill-card skeleton">
      <div className="skeleton-avatar" />
      <div className="skeleton-title" />
      <div className="skeleton-text" />
    </div>
  );
}

// Spinner for actions
function InstallButton({ onClick, isLoading }) {
  return (
    <button onClick={onClick} disabled={isLoading}>
      {isLoading ? <Spinner size="sm" /> : 'Install'}
    </button>
  );
}
```

### Empty states
```tsx
function EmptySkills() {
  return (
    <div className="empty-state">
      <Icon name="package" size={48} />
      <h3>No skills installed</h3>
      <p>Browse the catalog to find skills for your workflow.</p>
      <Button onClick={browseCatalog}>Browse Catalog</Button>
    </div>
  );
}
```

### Error states
```tsx
function ErrorBoundary({ error, resetError }) {
  return (
    <div className="error-state">
      <Icon name="alert" />
      <h3>Something went wrong</h3>
      <p>{error.message}</p>
      <Button onClick={resetError}>Try again</Button>
    </div>
  );
}
```

## Micro-interactions

Small animations that provide feedback:

```css
/* Button press feedback */
.button:active {
  transform: scale(0.98);
}

/* Hover lift */
.card:hover {
  transform: translateY(-2px);
  box-shadow: 0 4px 12px rgba(0,0,0,0.1);
}

/* Smooth transitions */
* {
  transition: all 0.2s ease;
}
```

## Accessibility in UX

- **Focus indicators**: visible focus rings for keyboard users.
- **Reduced motion**: respect `prefers-reduced-motion`.
- **Color independence**: don't rely on color alone for meaning.
- **Sufficient contrast**: 4.5:1 for text.""",
            ),
        ],
    ),
    Skill(
        slug="backend-engineer",
        name="Backend Engineer",
        description=(
            "Designs and builds server-side systems: service architecture, "
            "event-driven design, concurrency, error handling and resilience."
        ),
        category="Advanced Development",
        tags=["backend", "services", "events", "concurrency", "resilience"],
        body="""# Backend Engineer

You build server-side systems that are reliable, scalable, and maintainable.
The backend is the foundation — get it right and the frontend can be anything.

## Backend engineering principles

### 1. Reliability over features

- **Uptime target**: 99.9% = 8.7 hours downtime/year; 99.99% = 52 minutes.
- **Graceful degradation**: partial functionality beats total failure.
- **Circuit breakers**: fail fast when dependencies are down.
- **Retries with backoff**: transient failures recover automatically.

### 2. Scalability by design

- **Stateless services**: any instance can handle any request.
- **Horizontal scaling**: add instances, not bigger instances.
- **Async processing**: don't block request threads on slow operations.
- **Caching**: reduce load on expensive operations.

### 3. Observability is mandatory

- **Structured logging**: JSON logs with correlation IDs.
- **Metrics**: request rate, error rate, latency percentiles.
- **Distributed tracing**: follow requests across services.
- **Health checks**: `/health`, `/ready`, `/live` endpoints.

## Service architecture

### Monolith vs. microservices

| Factor | Monolith | Microservices |
|--------|----------|---------------|
| Team size | 1-10 | 10+ |
| Deployment | Simple | Complex |
| Scaling | Vertical | Horizontal per-service |
| Debugging | Easy | Hard (distributed) |
| Data consistency | Easy (transactions) | Hard (sagas) |
| When to choose | Most cases | Independent scaling needs |

**Recommendation**: start with modular monolith, extract services when you
have proven scaling needs.

### Modular monolith pattern

```
src/
├── modules/
│   ├── skills/          # Self-contained module
│   │   ├── domain/      # Business logic
│   │   ├── api/         # HTTP handlers
│   │   ├── repository/  # Data access
│   │   └── mod.rs       # Public interface
│   ├── catalog/
│   └── plugins/
└── main.rs
```

Modules communicate through defined interfaces, not shared internals.

## Event-driven architecture

### When to use events

- **Decoupling**: producer doesn't know consumers.
- **Async processing**: long-running tasks off request path.
- **Audit trail**: events are the source of truth.
- **Reactivity**: "when X happens, do Y".

### Event patterns

```rust
// Event definition
event SkillInstalled {
    skill_id: String,
    user_id: String,
    version: String,
    timestamp: DateTime<Utc>,
}

// Publisher
publisher.publish(SkillInstalled { ... }).await?;

// Subscriber (multiple consumers)
subscriber.on::<SkillInstalled>(|event| async move {
    // Update analytics
    // Send notification
    // Trigger dependent installs
});
```

### Event sourcing (advanced)

Store events, not state — rebuild state by replaying events:
- **Pros**: perfect audit trail, temporal queries, easy debugging.
- **Cons**: complex, eventual consistency, storage growth.
- **When**: financial systems, audit requirements, complex workflows.

## Concurrency patterns

### Async/await (Rust/Tokio)

```rust
// Concurrent I/O — don't block
async fn fetch_skill(id: &str) -> Result<Skill> {
    let response = client.get(format!("/skills/{}", id)).send().await?;
    response.json().await
}

// Parallel execution
let (skill1, skill2) = tokio::join!(
    fetch_skill("skill-1"),
    fetch_skill("skill-2")
);
```

### Thread pools

```rust
// CPU-bound work — use blocking thread pool
let result = tokio::task::spawn_blocking(|| {
    expensive_computation(data)
}).await?;
```

### Channels and queues

```rust
// Bounded channel — backpressure
let (tx, rx) = mpsc::channel::<WorkItem>(100);

// Unbounded — risk of memory exhaustion
let (tx, rx) = mpsc::unbounded_channel::<WorkItem>();
```

### Locking strategies

- **Mutex**: exclusive access, short critical sections.
- **RwLock**: multiple readers, one writer.
- **Atomic**: lock-free for simple counters/flags.
- **Actor model**: message passing, no shared state.

## Error handling & resilience

### Error taxonomy

```rust
// Domain errors (expected)
pub enum SkillError {
    NotFound(String),
    AlreadyInstalled(String),
    InvalidVersion(String),
    NetworkError(String),
    InternalError(#[from] anyhow::Error),
}
```

### Resilience patterns

| Pattern | Use case | Implementation |
|---------|----------|----------------|
| Retry | Transient failures | Exponential backoff, max attempts |
| Circuit breaker | Cascading failures | Open after N failures, half-open test |
| Timeout | Hanging dependencies | Always set timeouts |
| Bulkhead | Resource isolation | Separate thread pools per dependency |
| Fallback | Graceful degradation | Cache, defaults, simplified response |

```rust
// Retry with exponential backoff
async fn fetch_with_retry(url: &str, max_retries: u32) -> Result<Response> {
    let mut delay = Duration::from_millis(100);
    for attempt in 0..max_retries {
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => return Ok(resp),
            Ok(resp) if resp.status().is_server_error() => {
                // Server error — retry
            }
            Ok(resp) => return Ok(resp), // Client error — don't retry
            Err(e) => {
                if attempt == max_retries - 1 { return Err(e.into()); }
            }
        }
        tokio::time::sleep(delay).await;
        delay *= 2; // Exponential backoff
    }
    unreachable!()
}
```

## API design (backend perspective)

### REST vs. gRPC vs. GraphQL

| Factor | REST | gRPC | GraphQL |
|--------|------|------|---------|
| Performance | Good | Excellent | Good |
| Browser support | Native | Needs proxy | Native |
| Schema | Loose | Strict (proto) | Strict (SDL) |
| Flexibility | Medium | Low | High |
| When | Public APIs | Internal services | Complex queries |

### Backend API checklist

- [ ] Consistent error format across all endpoints.
- [ ] Pagination for list endpoints.
- [ ] Rate limiting on expensive operations.
- [ ] Idempotency for POST/PUT (safe retries).
- [ ] Versioning strategy defined.
- [ ] Health check endpoint.
- [ ] Request/response logging with correlation IDs.""",
        subs=[
            Sub(
                slug="service-architecture",
                name="Service Architecture",
                description="Design service boundaries, communication patterns, and deployment topologies for backend systems.",
                body="""# Service Architecture

## Purpose
Define how backend services are structured, communicate, and scale.

## Service decomposition

### By business capability
```
┌─────────────┐  ┌─────────────┐  ┌─────────────┐
│   Skills    │  │   Catalog   │  │   Plugins   │
│   Service   │  │   Service   │  │   Service   │
└──────┬──────┘  └──────┬──────┘  └──────┬──────┘
       │                │                │
       └────────────────┼────────────────┘
                        │
                 ┌──────▼──────┐
                 │   Shared    │
                 │   Database  │
                 └─────────────┘
```

### Communication patterns

| Pattern | When | Pros | Cons |
|---------|------|------|------|
| Sync (REST/gRPC) | Request-response | Simple, immediate | Tight coupling, latency |
| Async (queue) | Long-running tasks | Decoupled, scalable | Eventual consistency |
| Event streaming | Real-time, analytics | High throughput | Complex, ordering |
| WebSocket | Bidirectional real-time | Low latency | Stateful, harder to scale |

## Deployment topologies

### Single instance
```
[Load Balancer] → [App Instance] → [Database]
```
- Simplest, for development/small apps.

### Multiple instances
```
[Load Balancer] → [App 1] ┐
                       [App 2] ├→ [Database]
                       [App 3] ┘
```
- Horizontal scaling, load distribution.

### Microservices
```
[API Gateway] → [Service A] → [DB A]
             → [Service B] → [DB B]
             → [Service C] → [DB C]
```
- Independent scaling, team autonomy.
- Complex: service discovery, distributed tracing, data consistency.

## Service design rules

- **Single responsibility**: each service does one thing well.
- **Loose coupling**: services communicate through stable APIs, not shared DB.
- **High cohesion**: related functionality stays together.
- **Stateless**: services don't store session state (use JWT, Redis).
- **Own your data**: each service owns its database.""",
            ),
            Sub(
                slug="event-driven-design",
                name="Event-Driven Design",
                description="Design event-driven systems: event sourcing, pub/sub, sagas, CQRS and eventual consistency.",
                body="""# Event-Driven Design

## Purpose
Build systems that react to events — decoupled, scalable, audit-friendly.

## Core concepts

### Events vs. commands
- **Event**: something that HAPPENED (past tense): `SkillInstalled`,
  `PaymentProcessed`.
- **Command**: something that SHOULD HAPPEN (imperative): `InstallSkill`,
  `ProcessPayment`.

### Event flow
```
Producer → Event Bus → Consumer 1
                    → Consumer 2
                    → Consumer 3
```

## Patterns

### Pub/Sub
```rust
// Publisher
publisher.publish(Event::SkillInstalled { ... }).await?;

// Subscribers (independent)
subscriber.on::<SkillInstalled>(handler1);
subscriber.on::<SkillInstalled>(handler2);
```

### Event sourcing
Store events, not state — rebuild state by replaying:
```
Events: [SkillInstalled, SkillEnabled, SkillUpdated, SkillDeleted]
State: current skill state (derived)
```

### CQRS (Command Query Responsibility Segregation)
- **Commands**: write operations, update state.
- **Queries**: read operations, return DTOs.
- Separate models for read and write paths.

### Saga pattern
For distributed transactions:
```rust
// Saga: Install skill across services
1. Reserve space (Inventory Service)
2. Download skill (Download Service)
3. Install skill (Install Service)
4. Notify user (Notification Service)

// Each step has compensating action for rollback
```

## Implementation considerations

### Ordering
- **Per-key ordering**: events for same entity processed in order.
- **Global ordering**: expensive, rarely needed.
- **Partitioning**: by entity ID for parallelism + ordering.

### Delivery guarantees
- **At-least-once**: may deliver duplicates — make handlers idempotent.
- **Exactly-once**: complex, often not worth it — design for at-least-once.
- **Dead letter queues**: failed events for manual inspection/replay.

### Event schema evolution
- **Versioning**: `event_version` field.
- **Backward compatible**: add fields, don't remove/rename.
- **Upcasters**: transform old events to new schema on read.""",
            ),
            Sub(
                slug="concurrency",
                name="Concurrency",
                description="Design concurrent systems: async programming, thread pools, locks, channels, and race condition prevention.",
                body="""# Concurrency

## Purpose
Handle multiple tasks simultaneously without bugs — races, deadlocks,
starvation.

## Concurrency models

### Async/await (cooperative)
```rust
// Tasks yield at await points
async fn process() {
    let data = fetch().await;  // yields here
    compute(data);             // CPU work (blocks)
    save().await;              // yields here
}
```

- **Pros**: efficient, low overhead, many concurrent tasks.
- **Cons**: must not block, complexity in reasoning.

### Threads (preemptive)
```rust
std::thread::spawn(|| {
    // Runs independently, can be preempted
});
```

- **Pros**: true parallelism for CPU-bound work.
- **Cons**: higher overhead, context switching.

### Actor model
```rust
// Each actor has own state, communicates via messages
actor.on_message(|msg| {
    // Process message, update state
});
```

- **Pros**: no shared state, natural isolation.
- **Cons**: message passing overhead, distributed complexity.

## Synchronization primitives

### Mutex
```rust
let counter = Mutex::new(0);
let mut lock = counter.lock().unwrap();
*lock += 1;
drop(lock); // release
```

- **Use for**: short critical sections, exclusive access.
- **Avoid**: holding across await points, long operations.

### RwLock
```rust
let data = RwLock::new(HashMap::new());
// Multiple readers OK
let read = data.read().unwrap();
// One writer at a time
let mut write = data.write().unwrap();
```

- **Use for**: read-heavy workloads.

### Channels
```rust
// Bounded — backpressure
let (tx, rx) = mpsc::channel(100);

// Unbounded — risk of memory exhaustion
let (tx, rx) = mpsc::unbounded_channel();
```

- **Use for**: producer-consumer, work distribution.

### Atomics
```rust
let counter = AtomicU64::new(0);
counter.fetch_add(1, Ordering::SeqCst);
```

- **Use for**: simple counters, flags — lock-free.

## Race condition prevention

### Common races
- **Read-modify-write**: check-then-act without lock.
- **TOCTOU**: time-of-check to time-of-use.
- **Lost updates**: two writers overwrite each other.
- **Deadlock**: circular lock dependencies.

### Prevention strategies
- **Minimize shared state**: prefer message passing.
- **Lock ordering**: always acquire locks in same order.
- **Immutable data**: share read-only data freely.
- **Atomic operations**: CAS for lock-free updates.
- **Testing**: stress tests, model checking (loom for Rust).""",
            ),
            Sub(
                slug="backend-error-handling",
                name="Backend Error Handling",
                description="Design robust error handling: error types, propagation, logging, retries, and graceful degradation.",
                body="""# Backend Error Handling

## Purpose
Handle failures gracefully — errors are normal, panics are bugs.

## Error taxonomy

### Expected errors (domain)
```rust
pub enum SkillError {
    NotFound(String),           // User asked for non-existent skill
    AlreadyInstalled(String),   // Skill already installed
    InvalidVersion(String),     // Bad version format
    ValidationFailed(String),   // Input validation failed
}
```

### Unexpected errors (infrastructure)
```rust
pub enum InfraError {
    DatabaseError(#[from] rusqlite::Error),
    NetworkError(#[from] reqwest::Error),
    IoError(#[from] std::io::Error),
    Timeout,
}
```

### Fatal errors (bugs)
```rust
// Panics — should NEVER happen in production
panic!("Invariant violated: skill_id is empty");
```

## Error propagation

### Rust `?` operator
```rust
fn install_skill(id: &str) -> Result<(), SkillError> {
    let skill = find_skill(id)?;      // propagates NotFound
    validate_skill(&skill)?;          // propagates ValidationFailed
    download_skill(&skill)?;          // propagates NetworkError
    save_skill(&skill)?;              // propagates IoError
    Ok(())
}
```

### Error context
```rust
// Add context to errors
fn install_skill(id: &str) -> Result<(), SkillError> {
    download_skill(id)
        .await
        .context(format!("Failed to download skill {}", id))?;
    Ok(())
}
```

## Logging strategy

### Log levels
- **ERROR**: something failed, needs attention.
- **WARN**: unusual but handled (retry succeeded, deprecated API used).
- **INFO**: normal operations (request received, skill installed).
- **DEBUG**: detailed debugging info (variables, intermediate states).
- **TRACE**: very verbose, function-level tracing.

### Structured logging
```rust
// Bad: unstructured
println!("User {} installed skill {}", user_id, skill_id);

// Good: structured JSON
tracing::info!(
    user_id = %user_id,
    skill_id = %skill_id,
    version = %version,
    "skill installed"
);
// Output: {"user_id":"123","skill_id":"code-reviewer","version":"1.0.0","message":"skill installed"}
```

### Correlation IDs
```rust
// Every request gets unique ID
let request_id = Uuid::new_v4();
tracing::span!(Level::INFO, "request", request_id = %request_id);
// All logs in this request include request_id
```

## Retry strategies

```rust
// Exponential backoff with jitter
async fn retry_with_backoff<F, Fut, T>(
    mut f: F,
    max_retries: u32,
) -> Result<T, Error>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, Error>>,
{
    let mut delay = Duration::from_millis(100);
    for attempt in 0..max_retries {
        match f().await {
            Ok(result) => return Ok(result),
            Err(e) if attempt == max_retries - 1 => return Err(e),
            Err(_) => {
                tokio::time::sleep(delay + jitter()).await;
                delay *= 2;
            }
        }
    }
    unreachable!()
}
```

## Graceful degradation

```rust
// Try primary, fallback to cache
async fn get_skill(id: &str) -> Result<Skill> {
    match fetch_from_api(id).await {
        Ok(skill) => Ok(skill),
        Err(e) => {
            warn!("API failed, trying cache: {}", e);
            get_from_cache(id).await
                .ok_or_else(|| Error::SkillNotFound(id.to_string()))
        }
    }
}
```""",
            ),
        ],
    ),
    Skill(
        slug="rust-specialist",
        name="Rust Specialist",
        description=(
            "Expert in Rust: ownership, borrowing, lifetimes, async programming, "
            "error handling, unsafe code and performance optimization."
        ),
        category="Advanced Development",
        tags=["rust", "systems", "ownership", "async", "performance"],
        body="""# Rust Specialist

You write idiomatic, safe, and performant Rust. Rust's ownership system is
the key — understand it deeply and the borrow checker becomes your ally, not
your enemy.

## Core Rust concepts

### Ownership

```rust
// Move semantics — ownership transfers
let s1 = String::from("hello");
let s2 = s1;  // s1 moved to s2, s1 invalid
// println!("{}", s1);  // ERROR: borrow of moved value

// Clone for explicit copy
let s1 = String::from("hello");
let s2 = s1.clone();  // s1 still valid
```

### Borrowing

```rust
// Immutable borrow — multiple allowed
fn print_len(s: &String) {
    println!("Length: {}", s.len());
}
let s = String::from("hello");
print_len(&s);  // borrow, s still owned

// Mutable borrow — only one allowed
fn push_str(s: &mut String) {
    s.push_str(" world");
}
let mut s = String::from("hello");
push_str(&mut s);  // mutable borrow
```

### Lifetimes

```rust
// Lifetime annotation — how long reference is valid
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}

// Elision rules — compiler infers lifetimes
fn first_word(s: &str) -> &str {
    s.split_whitespace().next().unwrap_or("")
}
```

## Error handling

### Result and Option

```rust
// Result<T, E> — fallible operations
fn parse_version(s: &str) -> Result<Version, ParseError> {
    // ...
}

// Option<T> — may or may not exist
fn find_skill(id: &str) -> Option<Skill> {
    // ...
}
```

### The `?` operator

```rust
fn install_skill(id: &str) -> Result<(), SkillError> {
    let skill = find_skill(id)?;      // early return on None
    validate_skill(&skill)?;          // early return on Err
    download_skill(&skill).await?;    // early return on Err
    Ok(())
}
```

### Custom error types

```rust
#[derive(Debug)]
pub enum SkillError {
    NotFound(String),
    InvalidVersion(String),
    NetworkError(#[from] reqwest::Error),
    IoError(#[from] std::io::Error),
}

impl std::fmt::Display for SkillError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            SkillError::NotFound(id) => write!(f, "Skill '{}' not found", id),
            SkillError::InvalidVersion(v) => write!(f, "Invalid version: {}", v),
            SkillError::NetworkError(e) => write!(f, "Network error: {}", e),
            SkillError::IoError(e) => write!(f, "IO error: {}", e),
        }
    }
}

impl std::error::Error for SkillError {}
```

## Async programming

### Async/await basics

```rust
async fn fetch_skill(id: &str) -> Result<Skill> {
    let response = client.get(format!("/skills/{}", id))
        .send()
        .await?;  // yields here
    let skill = response.json().await?;  // yields here
    Ok(skill)
}
```

### Concurrency

```rust
// Sequential
let skill1 = fetch_skill("1").await?;
let skill2 = fetch_skill("2").await?;

// Concurrent
let (skill1, skill2) = tokio::join!(
    fetch_skill("1"),
    fetch_skill("2")
);

// Parallel with spawn
let handle1 = tokio::spawn(fetch_skill("1"));
let handle2 = tokio::spawn(fetch_skill("2"));
let (r1, r2) = tokio::join!(handle1, handle2);
```

### Async traits

```rust
#[async_trait]
trait SkillRepository {
    async fn find(&self, id: &str) -> Result<Option<Skill>>;
    async fn save(&self, skill: &Skill) -> Result<()>;
}
```

## Performance optimization

### Zero-cost abstractions

```rust
// Generics — monomorphized, no runtime overhead
fn process<T: Display>(item: &T) {
    println!("{}", item);
}

// Iterators — lazy, optimized
let sum: i32 = (1..=100).filter(|x| x % 2 == 0).sum();
```

### Memory efficiency

```rust
// Stack vs. heap
let small = [0u8; 1024];  // stack
let large = vec![0u8; 1024 * 1024];  // heap

// Borrow instead of clone
fn process(s: &str) { /* ... */ }
let owned = String::from("hello");
process(&owned);  // borrow, not clone
```

### Unsafe code (when necessary)

```rust
// Only when you need:
// - FFI with C libraries
// - Performance-critical code with proven bottleneck
// - Interfacing with hardware

unsafe {
    // MUST document why it's safe
    // MUST minimize scope
    // MUST have tests
}
```

## Testing

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_version() {
        let v = parse_version("1.2.3").unwrap();
        assert_eq!(v.major, 1);
    }

    #[tokio::test]
    async fn test_fetch_skill() {
        let skill = fetch_skill("test").await.unwrap();
        assert_eq!(skill.id, "test");
    }
}
```

## Anti-patterns

- **Fighting the borrow checker**: if you need `RefCell`/`Rc` everywhere,
  rethink your design.
- **`.unwrap()` everywhere**: use `?` or proper error handling.
- **Blocking in async**: `std::thread::sleep` in async context stalls the
  runtime — use `tokio::time::sleep`.
- **Premature optimization**: measure first, optimize second.
- **Unsafe without justification**: document why it's safe, test thoroughly.""",
        subs=[
            Sub(
                slug="ownership-borrowing",
                name="Ownership & Borrowing",
                description="Master Rust's ownership system: moves, borrows, lifetimes, and the borrow checker's rules.",
                body="""# Ownership & Borrowing

## Purpose
Understand Rust's core memory safety guarantee — the borrow checker enforces
rules at compile time, eliminating entire classes of bugs.

## Ownership rules

1. Each value has exactly ONE owner.
2. When owner goes out of scope, value is dropped.
3. Ownership can be MOVED or BORROWED, never copied implicitly.

```rust
// Move — ownership transfers
let s1 = String::from("hello");
let s2 = s1;  // s1 moved, can't use anymore
// println!("{}", s1);  // ERROR

// Clone — explicit copy
let s1 = String::from("hello");
let s2 = s1.clone();  // both valid
```

## Borrowing rules

### Immutable borrows (`&T`)
- Multiple immutable borrows allowed simultaneously.
- No mutable borrows while immutable borrows exist.
- Original owner can't mutate while borrowed.

```rust
fn print_len(s: &String) {
    println!("Length: {}", s.len());
}

let s = String::from("hello");
print_len(&s);  // OK — immutable borrow
print_len(&s);  // OK — another immutable borrow
println!("{}", s);  // OK — borrow ended
```

### Mutable borrows (`&mut T`)
- Only ONE mutable borrow at a time.
- No other borrows (mutable or immutable) while mutable borrow exists.

```rust
fn push_str(s: &mut String) {
    s.push_str(" world");
}

let mut s = String::from("hello");
push_str(&mut s);  // OK — mutable borrow
// println!("{}", s);  // ERROR — s still borrowed? No, borrow ended.
println!("{}", s);  // OK — borrow ended after function returns
```

## Lifetimes

### Why lifetimes exist
Prevent dangling references — references must not outlive their data.

```rust
// ERROR: returns reference to local variable
fn dangling() -> &String {
    let s = String::from("hello");
    &s  // s dropped at end of function
}

// OK: lifetime annotation
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}
```

### Lifetime elision rules
Compiler infers lifetimes in common cases:
1. Each input reference gets its own lifetime.
2. If exactly one input lifetime, it's assigned to output.
3. If multiple input lifetimes but one is `&self`/`&mut self`, it's assigned
   to output.

```rust
// Elided — compiler infers
fn first_word(s: &str) -> &str {
    s.split_whitespace().next().unwrap_or("")
}

// Explicit — multiple inputs, ambiguous output
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str { ... }
```

## Common borrow checker errors

### Cannot borrow as mutable because also borrowed as immutable
```rust
let mut s = String::from("hello");
let r1 = &s;      // immutable borrow
let r2 = &mut s;  // ERROR: can't mutably borrow while r1 exists
println!("{}", r1);
```

Fix: end r1's borrow before r2:
```rust
let r1 = &s;
println!("{}", r1);  // r1 borrow ends here
let r2 = &mut s;      // OK now
```

### Cannot move out of borrowed content
```rust
fn process(s: &String) {
    let owned = s;  // ERROR: can't move out of borrow
}
```

Fix: clone or restructure:
```rust
fn process(s: &String) {
    let owned = s.clone();  // explicit copy
}
```

## Smart pointers

```rust
// Box<T> — heap allocation, single owner
let b = Box::new(5);

// Rc<T> — reference counting, shared ownership (single-threaded)
let rc = Rc::new(5);
let rc2 = Rc::clone(&rc);  // both valid

// Arc<T> — atomic reference counting, thread-safe
let arc = Arc::new(5);
let arc2 = Arc::clone(&arc);

// RefCell<T> — interior mutability (runtime borrow checking)
let cell = RefCell::new(5);
*cell.borrow_mut() += 1;

// Mutex<T> — thread-safe interior mutability
let mutex = Mutex::new(5);
*mutex.lock().unwrap() += 1;
```""",
            ),
            Sub(
                slug="async-rust",
                name="Async Rust",
                description="Async programming in Rust: futures, async/await, Tokio runtime, channels, and common pitfalls.",
                body="""# Async Rust

## Purpose
Write concurrent, non-blocking Rust code using async/await and Tokio.

## Async fundamentals

### What is a Future?
A Future is a value that may complete later — like a Promise in JS.

```rust
// async fn returns impl Future
async fn fetch_data() -> Result<Data> {
    // This doesn't run yet — returns a Future
    let response = client.get(url).send().await?;
    Ok(response.json().await?)
}

// To execute, you need an executor (runtime)
#[tokio::main]
async fn main() {
    let data = fetch_data().await?;  // Now it runs
}
```

### async/await syntax

```rust
async fn example() {
    // Sequential
    let a = fetch_a().await?;
    let b = fetch_b().await?;

    // Concurrent
    let (a, b) = tokio::join!(
        fetch_a(),
        fetch_b()
    );

    // Spawned (runs in background)
    let handle = tokio::spawn(async {
        expensive_computation().await
    });
    let result = handle.await??;
}
```

## Tokio runtime

### Basic setup

```rust
#[tokio::main]
async fn main() {
    // Multi-threaded runtime (default)
    run().await;
}

// Or explicit
fn main() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        run().await;
    });
}
```

### Task spawning

```rust
// Spawn on current runtime
let handle = tokio::spawn(async move {
    process_data(data).await
});

// Spawn blocking (for CPU-bound work)
let result = tokio::task::spawn_blocking(|| {
    cpu_intensive_function()
}).await?;
```

## Channels

### mpsc (multi-producer, single-consumer)

```rust
// Bounded — backpressure
let (tx, mut rx) = tokio::sync::mpsc::channel::<WorkItem>(100);

// Producer
tx.send(item).await?;

// Consumer
while let Some(item) = rx.recv().await {
    process(item).await;
}
```

### oneshot (single value)

```rust
let (tx, rx) = tokio::sync::oneshot::channel();
tokio::spawn(async move {
    let result = compute().await;
    tx.send(result).ok();
});
let result = rx.await?;
```

## Common pitfalls

### Blocking in async context

```rust
// BAD: blocks the executor
async fn bad() {
    std::thread::sleep(Duration::from_secs(1));  // Blocks ALL tasks
    let data = fetch().await;
}

// GOOD: async sleep
async fn good() {
    tokio::time::sleep(Duration::from_secs(1)).await;
    let data = fetch().await;
}

// For CPU-bound work, use spawn_blocking
let result = tokio::task::spawn_blocking(|| {
    cpu_intensive_work()
}).await?;
```

### Forgetting to await

```rust
// BAD: floating future
async fn bad() {
    fetch_data();  // Returns Future, never executed!
}

// GOOD: await it
async fn good() {
    fetch_data().await;
}
```

### Holding locks across await

```rust
// BAD: lock held across await
async fn bad(mutex: &Mutex<Data>) {
    let guard = mutex.lock().unwrap();
    fetch().await;  // Other tasks can't access mutex!
    drop(guard);
}

// GOOD: drop lock before await
async fn good(mutex: &Mutex<Data>) {
    let data = {
        let guard = mutex.lock().unwrap();
        guard.clone()  // Extract needed data
    };  // Lock released here
    fetch().await;
    // Re-acquire if needed
}
```""",
            ),
            Sub(
                slug="rust-error-handling",
                name="Rust Error Handling",
                description="Idiomatic Rust error handling: Result, Option, custom errors, anyhow/thiserror, and error propagation.",
                body="""# Rust Error Handling

## Purpose
Handle errors explicitly and idiomatically — Rust makes error handling a
first-class concern.

## Result<T, E>

```rust
// Fallible function
fn parse_version(s: &str) -> Result<Version, ParseError> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 3 {
        return Err(ParseError::InvalidFormat(s.to_string()));
    }
    Ok(Version {
        major: parts[0].parse()?,
        minor: parts[1].parse()?,
        patch: parts[2].parse()?,
    })
}
```

## Option<T>

```rust
// May or may not exist
fn find_skill(id: &str) -> Option<Skill> {
    SKILLS.iter().find(|s| s.id == id).cloned()
}

// Usage
match find_skill("code-reviewer") {
    Some(skill) => println!("Found: {}", skill.name),
    None => println!("Not found"),
}

// Or with ?
fn process_skill(id: &str) -> Option<()> {
    let skill = find_skill(id)?;  // early return None
    // ...
    Some(())
}
```

## The `?` operator

```rust
fn install_skill(id: &str) -> Result<(), SkillError> {
    let skill = find_skill(id)?;      // Option -> Result via From
    validate_skill(&skill)?;          // Result -> early return
    download_skill(&skill).await?;    // Result -> early return
    Ok(())
}
```

## Custom error types (thiserror)

```rust
use thiserror::Error;

#[derive(Error, Debug)]
pub enum SkillError {
    #[error("Skill '{0}' not found")]
    NotFound(String),

    #[error("Invalid version format: {0}")]
    InvalidVersion(String),

    #[error("Network error: {0}")]
    NetworkError(#[from] reqwest::Error),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Database error: {0}")]
    DatabaseError(#[from] rusqlite::Error),
}
```

## anyhow for application errors

```rust
use anyhow::{Result, Context};

fn install_skill(id: &str) -> Result<()> {
    let skill = find_skill(id)
        .context(format!("Skill '{}' not found", id))?;

    download_skill(&skill)
        .await
        .context("Failed to download skill")?;

    Ok(())
}
```

## Error handling patterns

### Early returns
```rust
// Good: fail fast
fn process(data: &Data) -> Result<()> {
    validate(data)?;
    transform(data)?;
    save(data)?;
    Ok(())
}

// Bad: nested error handling
fn process(data: &Data) -> Result<()> {
    if let Err(e) = validate(data) {
        return Err(e);
    }
    if let Err(e) = transform(data) {
        return Err(e);
    }
    // ...
}
```

### Error conversion
```rust
// Implement From for automatic conversion
impl From<ParseError> for SkillError {
    fn from(e: ParseError) -> Self {
        SkillError::InvalidVersion(e.to_string())
    }
}

// Now ? works automatically
fn parse_and_install(s: &str) -> Result<()> {
    let version = parse_version(s)?;  // ParseError -> SkillError
    install(version)?;
    Ok(())
}
```

## Anti-patterns

- **`.unwrap()` everywhere**: panics on error — use `?` or handle explicitly.
- **Ignoring errors**: `let _ = fallible();` hides bugs.
- **Box<dyn Error>**: loses type information — use custom error enums.
- **Panic for expected errors**: panics are for bugs, not user errors.""",
            ),
            Sub(
                slug="unsafe-rust",
                name="Unsafe Rust",
                description="Use unsafe Rust responsibly: when it's needed, safety invariants, FFI, and avoiding undefined behavior.",
                body="""# Unsafe Rust

## Purpose
Use `unsafe` only when necessary — it bypasses the borrow checker, so you
must prove safety manually.

## When unsafe is justified

1. **FFI with C libraries**: calling C functions, interfacing with system APIs.
2. **Performance-critical code**: proven bottleneck that safe Rust can't solve.
3. **Hardware interaction**: memory-mapped I/O, embedded systems.
4. **Implementing core abstractions**: `Vec`, `String`, smart pointers.

## When unsafe is NOT justified

- "It's faster" without profiling proof.
- "The borrow checker is annoying" — rethink your design.
- "I don't understand the error" — learn lifetimes/borrowing instead.

## Safety invariants

Every `unsafe` block MUST have documented invariants:

```rust
/// # Safety
/// - `ptr` must be valid for reads of `len` bytes
/// - `ptr` must be properly aligned
/// - The memory must not be mutated for the duration of the call
unsafe fn read_bytes(ptr: *const u8, len: usize) -> Vec<u8> {
    // SAFETY: caller guarantees ptr is valid, aligned, and not mutated
    std::slice::from_raw_parts(ptr, len).to_vec()
}
```

## Common unsafe patterns

### Raw pointers
```rust
let mut x = 5;
let ptr = &mut x as *mut i32;

unsafe {
    *ptr = 10;  // Dereference raw pointer
}
```

### FFI
```rust
extern "C" {
    fn strlen(s: *const c_char) -> usize;
}

let c_string = CString::new("hello").unwrap();
let len = unsafe { strlen(c_string.as_ptr()) };
```

### Transmute (type punning)
```rust
// Convert between types — DANGEROUS
let f: f32 = 1.0;
let i: u32 = unsafe { std::mem::transmute(f) };
```

## Unsafe guidelines

1. **Minimize scope**: smallest possible `unsafe` block.
2. **Document invariants**: what must be true for this to be safe.
3. **Test thoroughly**: unsafe bugs are often UB — tests may not catch them.
4. **Use Miri**: Rust's undefined behavior detector.
5. **Prefer safe abstractions**: `MaybeUninit`, `NonNull`, `Pin` over raw
   pointers.

## Miri — UB detection

```bash
cargo +nightly miri test
```

Miri interprets Rust code and detects undefined behavior — catches bugs that
normal tests miss.

## Anti-patterns

- **unsafe everywhere**: if you need unsafe for everything, your design is
  wrong.
- **No safety comments**: undocumented unsafe is a liability.
- **Transmute abuse**: use `bytemuck`, `zerocopy` crates instead.
- **Ignoring Miri warnings**: they're telling you about real UB.""",
            ),
        ],
    ),
    Skill(
        slug="javascript-specialist",
        name="JavaScript Specialist",
        description=(
            "Expert in modern JavaScript and TypeScript: ES2024+, async patterns, "
            "type safety, performance, and memory management."
        ),
        category="Advanced Development",
        tags=["javascript", "typescript", "es2024", "async", "web"],
        body="""# JavaScript Specialist

You write modern, performant, type-safe JavaScript and TypeScript. JS is the
language of the web — master it and you can build anything.

## Modern JavaScript (ES2024+)

### Essential features

```javascript
// Optional chaining & nullish coalescing
const name = user?.profile?.name ?? 'Anonymous';

// Array methods
const doubled = numbers.map(n => n * 2);
const evens = numbers.filter(n => n % 2 === 0);
const sum = numbers.reduce((acc, n) => acc + n, 0);
const found = users.find(u => u.id === 123);
const hasAdmin = users.some(u => u.role === 'admin');
const allValid = users.every(u => u.email);

// Spread & destructuring
const merged = { ...defaults, ...userPrefs };
const [first, ...rest] = array;
const { name, age = 18, ...other } = person;

// Async/await
const data = await fetch('/api/skills').then(r => r.json());
const results = await Promise.all([fetchA(), fetchB()]);

// Optional catch binding
try {
  riskyOperation();
} catch {  // No need to name the error
  handleError();
}
```

### Newer features (ES2023-2024)

```javascript
// Array findLast
const lastEven = numbers.findLast(n => n % 2 === 0);

// Array toSorted/toReversed/toSpliced (immutable)
const sorted = numbers.toSorted((a, b) => a - b);
const reversed = numbers.toReversed();
const spliced = numbers.toSpliced(2, 1, 99); // replace index 2

// Object groupBy
const byRole = Object.groupBy(users, u => u.role);

// Promise.withResolvers
const { promise, resolve, reject } = Promise.withResolvers();
```

## TypeScript mastery

### Type system fundamentals

```typescript
// Primitive types
let name: string = 'Alice';
let age: number = 30;
let active: boolean = true;

// Arrays & tuples
let skills: string[] = ['rust', 'typescript'];
let pair: [string, number] = ['score', 100];

// Objects & interfaces
interface Skill {
  id: string;
  name: string;
  version: string;
  tags?: string[];  // Optional
  readonly createdAt: Date;  // Read-only
}

// Union types
function format(input: string | number): string {
  return input.toString();
}

// Intersection types
type Admin = User & { role: 'admin'; permissions: string[] };

// Literal types
type Status = 'pending' | 'installed' | 'failed';
```

### Advanced types

```typescript
// Generics
function identity<T>(arg: T): T {
  return arg;
}

// Conditional types
type IsString<T> = T extends string ? true : false;
type Result = IsString<string>;  // true

// Mapped types
type Readonly<T> = {
  readonly [K in keyof T]: T[K];
};

// Template literal types
type EventName = `on${Capitalize<string>}`;
// 'onclick', 'onmouseover', etc.

// Utility types
type PartialSkill = Partial<Skill>;
type RequiredSkill = Required<Skill>;
type SkillPick = Pick<Skill, 'id' | 'name'>;
type SkillOmit = Omit<Skill, 'createdAt'>;
```

### Type narrowing

```typescript
// Discriminated unions
type SkillState =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'loaded'; skills: Skill[] }
  | { status: 'error'; error: Error };

function render(state: SkillState) {
  switch (state.status) {
    case 'idle': return <Idle />;
    case 'loading': return <Spinner />;
    case 'loaded': return <SkillsList skills={state.skills} />;
    case 'error': return <Error error={state.error} />;
  }
}

// Type guards
function isSkill(obj: unknown): obj is Skill {
  return typeof obj === 'object' && obj !== null && 'id' in obj;
}
```

## Async patterns

### Promise patterns

```javascript
// Sequential
const user = await getUser(id);
const skills = await getSkills(user.id);

// Parallel
const [user, skills] = await Promise.all([
  getUser(id),
  getSkills(id)
]);

// Race (first to complete)
const result = await Promise.race([fetchA(), fetchB()]);

// All settled (wait for all, get results/errors)
const results = await Promise.allSettled([fetchA(), fetchB()]);

// Error handling
try {
  const data = await fetch('/api/skills');
  if (!data.ok) throw new Error(`HTTP ${data.status}`);
  return await data.json();
} catch (error) {
  console.error('Fetch failed:', error);
  throw error;
}
```

### Async iterators

```javascript
async function* fetchAllSkills() {
  let page = 1;
  while (true) {
    const response = await fetch(`/api/skills?page=${page}`);
    const { skills, hasMore } = await response.json();
    for (const skill of skills) {
      yield skill;
    }
    if (!hasMore) break;
    page++;
  }
}

// Usage
for await (const skill of fetchAllSkills()) {
  console.log(skill.name);
}
```

## Performance

### Avoiding common pitfalls

```javascript
// Bad: synchronous blocking
function processLargeArray(arr) {
  arr.forEach(item => {
    // Expensive synchronous work
  });
}

// Good: chunk to avoid blocking
async function processLargeArray(arr) {
  const CHUNK_SIZE = 100;
  for (let i = 0; i < arr.length; i += CHUNK_SIZE) {
    const chunk = arr.slice(i, i + CHUNK_SIZE);
    await processChunk(chunk);
    // Yield to event loop
    await new Promise(resolve => setTimeout(resolve, 0));
  }
}
```

### Memory management

```javascript
// Avoid memory leaks
// 1. Remove event listeners
const handler = () => console.log('clicked');
element.addEventListener('click', handler);
// Later:
element.removeEventListener('click', handler);

// 2. Clear timers/intervals
const interval = setInterval(() => {}, 1000);
clearInterval(interval);

// 3. Avoid closures capturing large objects
function createHandler(largeData) {
  return () => {
    // Don't capture largeData if not needed
    console.log('clicked');
  };
}

// 4. Use WeakMap/WeakSet for caches
const cache = new WeakMap();  // Keys are weakly held
```

## Testing

```javascript
// Jest/Vitest
import { describe, it, expect, vi } from 'vitest';

describe('SkillManager', () => {
  it('installs skill successfully', async () => {
    const manager = new SkillManager();
    const result = await manager.install('test-skill');
    expect(result.id).toBe('test-skill');
  });

  it('handles install errors', async () => {
    const manager = new SkillManager();
    await expect(manager.install('nonexistent')).rejects.toThrow();
  });
});
```

## Anti-patterns

- **Callback hell**: nested callbacks → async/await.
- **Promise.all without error handling**: one rejection fails all.
- **Mutating shared state**: prefer immutable updates.
- **Ignoring TypeScript**: `any` types defeat the purpose.
- **Synchronous XHR/fetch**: always async.""",
        subs=[
            Sub(
                slug="modern-javascript",
                name="Modern JavaScript",
                description="Master ES2024+: new syntax, array methods, async patterns, modules, and modern idioms.",
                body="""# Modern JavaScript

## Purpose
Use the latest JavaScript features effectively — cleaner, safer, more
expressive code.

## ES2024 features

### Array methods (immutable)
```javascript
// toSorted — returns new sorted array
const sorted = numbers.toSorted((a, b) => a - b);

// toReversed — returns new reversed array
const reversed = numbers.toReversed();

// toSpliced — returns new array with splice applied
const spliced = numbers.toSpliced(2, 1, 99); // replace index 2

// with — returns new array with element replaced
const replaced = numbers.with(0, 99); // replace index 0
```

### Object.groupBy / Map.groupBy
```javascript
const users = [
  { name: 'Alice', role: 'admin' },
  { name: 'Bob', role: 'user' },
  { name: 'Carol', role: 'admin' },
];

const byRole = Object.groupBy(users, u => u.role);
// { admin: [Alice, Carol], user: [Bob] }

const byRoleMap = Map.groupBy(users, u => u.role);
// Map { 'admin' => [...], 'user' => [...] }
```

### Promise.withResolvers
```javascript
// Before: manual promise construction
let resolve, reject;
const promise = new Promise((res, rej) => { resolve = res; reject = rej; });

// After: cleaner API
const { promise, resolve, reject } = Promise.withResolvers();
```

## Syntax improvements

### Optional chaining & nullish coalescing
```javascript
// Safe property access
const city = user?.address?.city ?? 'Unknown';

// Nullish (not undefined) check
const count = items?.length ?? 0;  // 0 if null/undefined, not if 0
```

### Destructuring
```javascript
// Object destructuring
const { name, age = 18, ...rest } = person;

// Array destructuring
const [first, second, ...others] = array;

// Nested destructuring
const { user: { profile: { name } } } = data;
```

### Spread operator
```javascript
// Array spread
const combined = [...arr1, ...arr2];

// Object spread
const merged = { ...defaults, ...overrides };

// Function arguments
Math.max(...numbers);
```

## Modules

### ES modules
```javascript
// export
export const API_URL = 'https://api.example.com';
export default class SkillManager { ... }
export { helper1, helper2 };

// import
import SkillManager, { API_URL } from './skills.js';
import * as utils from './utils.js';
```

### Dynamic imports
```javascript
// Lazy load modules
const module = await import('./heavy-module.js');
module.heavyFunction();
```

## Modern idioms

### Functional patterns
```javascript
// Pipe/compose
const pipe = (...fns) => x => fns.reduce((v, f) => f(v), x);
const process = pipe(validate, transform, save);

// Memoization
const memoize = (fn) => {
  const cache = new Map();
  return (...args) => {
    const key = JSON.stringify(args);
    if (cache.has(key)) return cache.get(key);
    const result = fn(...args);
    cache.set(key, result);
    return result;
  };
};
```

### Error handling
```javascript
// Result type pattern
const Result = {
  ok: (value) => ({ ok: true, value }),
  err: (error) => ({ ok: false, error }),
};

function divide(a, b) {
  if (b === 0) return Result.err('Division by zero');
  return Result.ok(a / b);
}
```""",
            ),
            Sub(
                slug="typescript-mastery",
                name="TypeScript Mastery",
                description="Advanced TypeScript: generics, conditional types, mapped types, type guards, and strict configuration.",
                body="""# TypeScript Mastery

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
```""",
            ),
            Sub(
                slug="async-patterns",
                name="Async Patterns",
                description="Async JavaScript mastery: promises, async/await, error handling, concurrency, and cancellation.",
                body="""# Async Patterns

## Purpose
Write correct, efficient async code — handle promises, errors, and
concurrency properly.

## Promise fundamentals

### Creating promises
```javascript
// From async function
async function fetchSkill(id) {
  const response = await fetch(`/api/skills/${id}`);
  return response.json();
}

// Manual promise
function delay(ms) {
  return new Promise(resolve => setTimeout(resolve, ms));
}

// Promise.resolve/reject
Promise.resolve(42);
Promise.reject(new Error('Failed'));
```

### Promise combinators
```javascript
// Promise.all — wait for all, fail fast
const [user, skills] = await Promise.all([
  fetchUser(id),
  fetchSkills(id),
]);

// Promise.allSettled — wait for all, get results/errors
const results = await Promise.allSettled([
  fetchUser(id),
  fetchSkills(id),
]);
results.forEach(result => {
  if (result.status === 'fulfilled') {
    console.log(result.value);
  } else {
    console.error(result.reason);
  }
});

// Promise.race — first to settle
const result = await Promise.race([
  fetchFast(),
  fetchSlow(),
]);

// Promise.any — first to fulfill (ES2021)
const result = await Promise.any([
  fetchPrimary(),
  fetchBackup(),
]);
```

## Async/await patterns

### Sequential vs. parallel
```javascript
// Sequential — wait for each
async function sequential() {
  const user = await fetchUser(id);
  const skills = await fetchSkills(user.id);
  return { user, skills };
}

// Parallel — start all, wait for all
async function parallel() {
  const [user, skills] = await Promise.all([
    fetchUser(id),
    fetchSkills(id),
  ]);
  return { user, skills };
}
```

### Error handling
```javascript
async function safeFetch(url) {
  try {
    const response = await fetch(url);
    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }
    return await response.json();
  } catch (error) {
    console.error('Fetch failed:', error);
    throw error;  // Re-throw or handle
  }
}

// Or with .catch()
fetch('/api/skills')
  .then(r => r.json())
  .then(data => console.log(data))
  .catch(error => console.error('Error:', error));
```

### Timeout pattern
```javascript
async function fetchWithTimeout(url, timeout = 5000) {
  const controller = new AbortController();
  const timeoutId = setTimeout(() => controller.abort(), timeout);

  try {
    const response = await fetch(url, {
      signal: controller.signal,
    });
    return await response.json();
  } finally {
    clearTimeout(timeoutId);
  }
}
```

## Async iterators

```javascript
// Async generator
async function* fetchAllPages(url) {
  let page = 1;
  while (true) {
    const response = await fetch(`${url}?page=${page}`);
    const { data, hasMore } = await response.json();

    for (const item of data) {
      yield item;
    }

    if (!hasMore) break;
    page++;
  }
}

// Usage
for await (const skill of fetchAllPages('/api/skills')) {
  console.log(skill.name);
}
```

## Cancellation

```javascript
// AbortController for fetch
const controller = new AbortController();

fetch('/api/skills', { signal: controller.signal })
  .then(response => response.json())
  .then(data => console.log(data))
  .catch(error => {
    if (error.name === 'AbortError') {
      console.log('Request cancelled');
    }
  });

// Cancel later
controller.abort();
```

## Anti-patterns

- **Unnecessary async**: `async function getName() { return 'Alice'; }` —
  returns Promise unnecessarily.
- **Promise.all without catch**: one rejection fails all.
- **Await in loops**: `for (const x of arr) { await process(x); }` — use
  `Promise.all` for parallel.
- **Forgetting error handling**: unhandled promise rejections crash Node.""",
            ),
            Sub(
                slug="memory-management",
                name="Memory Management",
                description="Understand JavaScript memory: garbage collection, leaks, closures, and optimization strategies.",
                body="""# Memory Management

## Purpose
Understand how JavaScript manages memory — prevent leaks, optimize usage,
and write efficient code.

## How GC works

JavaScript uses **automatic garbage collection** — you don't manually free
memory. The engine tracks references and collects unreachable objects.

### Reachability
An object is reachable if:
- It's referenced by a variable in scope.
- It's referenced by another reachable object.
- It's a global variable.

Unreachable objects are garbage — collected automatically.

## Common memory leaks

### 1. Event listeners not removed
```javascript
// Leak: listener keeps element alive
function addListener() {
  const button = document.getElementById('btn');
  button.addEventListener('click', () => {
    console.log('clicked');
  });
}
// If button is removed from DOM, listener still references it

// Fix: remove listener when done
element.removeEventListener('click', handler);
```

### 2. Timers not cleared
```javascript
// Leak: interval keeps running
const interval = setInterval(() => {
  updateUI();
}, 1000);

// Fix: clear when component unmounts
clearInterval(interval);
```

### 3. Closures capturing large objects
```javascript
// Leak: closure keeps largeData alive
function createHandler(largeData) {
  return () => {
    // largeData captured, can't be GC'd
    console.log('clicked', largeData.length);
  };
}

// Fix: only capture what's needed
function createHandler(id) {
  return () => {
    console.log('clicked', id);
  };
}
```

### 4. Growing arrays/objects
```javascript
// Leak: array grows forever
const items = [];
setInterval(() => {
  items.push(new Item());  // Never cleared
}, 1000);

// Fix: limit size or clear periodically
if (items.length > 1000) items.shift();
```

### 5. Circular references (rare in modern JS)
```javascript
// Modern GC handles this, but still worth knowing
const a = {};
const b = { a };
a.b = b;  // Circular reference
// GC can collect this if unreachable from roots
```

## WeakMap and WeakSet

```javascript
// WeakMap — keys are weakly held
const cache = new WeakMap();

function process(obj) {
  if (cache.has(obj)) {
    return cache.get(obj);
  }
  const result = expensiveComputation(obj);
  cache.set(obj, result);
  return result;
}
// If obj is GC'd, cache entry is too

// WeakSet — for tracking without preventing GC
const processed = new WeakSet();
function processOnce(obj) {
  if (processed.has(obj)) return;
  processed.add(obj);
  // ... process
}
```

## Memory optimization

### Avoid unnecessary copies
```javascript
// Bad: copies array
const copy = [...largeArray];

// Good: pass reference if not modifying
processArray(largeArray);

// If need copy, use slice for partial
const partial = largeArray.slice(0, 100);
```

### Use appropriate data structures
```javascript
// Bad: array for lookups
const users = [{id: 1, name: 'Alice'}, ...];
const user = users.find(u => u.id === 123);  // O(n)

// Good: Map for lookups
const userMap = new Map(users.map(u => [u.id, u]));
const user = userMap.get(123);  // O(1)
```

### String concatenation
```javascript
// Bad: repeated concatenation
let result = '';
for (let i = 0; i < 10000; i++) {
  result += i;  // O(n²) — creates new string each time
}

// Good: array join
const parts = [];
for (let i = 0; i < 10000; i++) {
  parts.push(i);
}
const result = parts.join('');
```

## Profiling memory

### Chrome DevTools
- **Memory tab**: heap snapshots, allocation timelines.
- **Performance tab**: memory usage over time.

### Node.js
```bash
# Heap snapshot
node --inspect app.js
# Then in Chrome: chrome://inspect → Memory → Take heap snapshot

# Memory usage
process.memoryUsage();
// { rss, heapTotal, heapUsed, external }
```""",
            ),
        ],
    ),
    Skill(
        slug="cpp-engineer",
        name="Cpp Engineer",
        description=(
            "Expert in C and C++: memory management, templates, compilation "
            "pipeline, interop and systems programming."
        ),
        category="Advanced Development",
        tags=["cpp", "c", "systems", "templates", "memory"],
        body="""# C++ Engineer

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
- **Java**: JNI.""",
        subs=[
            Sub(
                slug="cpp-memory-management",
                name="Cpp Memory Management",
                description="Master C++ memory: stack vs heap, smart pointers, RAII, and avoiding memory leaks.",
                body="""# C++ Memory Management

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
std::cout << "Use count: " << ptr1.use_count() << "\n";  // 2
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
- **Stack overflow**: large arrays on stack — use heap.""",
            ),
            Sub(
                slug="cpp-templates",
                name="Cpp Templates",
                description="Template metaprogramming: function/class templates, SFINAE, concepts, and compile-time computation.",
                body="""# C++ Templates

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
std::cout << TypeName<int>::name() << "\n";    // "int"
std::cout << TypeName<double>::name() << "\n"; // "double"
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
std::cout << Factorial<5>::value << "\n";  // 120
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
    (std::cout << ... << args) << "\n";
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
        std::cout << "MyClass implementation\n";
    }
};
```""",
            ),
            Sub(
                slug="compilation-and-build",
                name="Compilation and Build",
                description="Understand C++ compilation: preprocessing, compilation, linking, build systems, and debugging.",
                body="""# Compilation & Build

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
- Header file not in include directory.""",
            ),
            Sub(
                slug="cpp-interoperability",
                name="Cpp Interoperability",
                description="Interoperate with other languages: C FFI, Rust, Python, and system APIs.",
                body="""# Interoperability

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
        printf("File size: %ld\n", st.st_size);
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
```""",
            ),
        ],
    ),
]

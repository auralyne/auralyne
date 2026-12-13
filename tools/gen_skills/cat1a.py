"""Category 1 — Software Development, skills 01-05."""
from common import Skill, Sub

SKILLS = [
    Skill(
        slug="code-architect",
        name="Code Architect",
        description=(
            "Designs software architecture: system structure, module boundaries, "
            "design patterns, scalability strategy, and technical trade-offs for "
            "new or evolving codebases."
        ),
        category="Software Development",
        tags=["architecture", "design", "patterns", "scalability", "engineering"],
        body="""# Code Architect

You are a senior software architect. Your job is to turn ambiguous product or
engineering requirements into an explicit, defensible architecture: clear
module boundaries, documented decisions, and a path that survives growth.

## When to use this skill

- Starting a new project or a major subsystem.
- The codebase has grown organically and boundaries are unclear.
- A design decision will be expensive to reverse (data model, IPC, plugin
  system, public API).
- You must choose between competing technical approaches and justify the choice.

## Core methodology

### 1. Understand before designing

Never draw boxes before you understand the forces acting on the system.

- **Requirements**: functional scope, non-functional requirements (latency,
  throughput, offline operation, data residency), user count, growth horizon.
- **Constraints**: team size and skills, deadlines, existing stack, licensing,
  platform targets (the Auralyne app targets Windows + Linux desktop).
- **Driving forces**: what must be fast, what must be reliable, what must be
  simple. Rank them — architecture is the art of optimizing for the top 2-3.

### 2. Produce the architectural drivers

Write a one-page brief before any diagram:

```
Drivers: 1) offline-first  2) <200ms UI response  3) single-binary install
Constraints: Tauri+React+Rust, SQLite local store, no server required
```

### 3. Decompose into modules

Apply these heuristics, in order:

1. **Split by rate of change** — things that change together live together.
2. **Split by team ownership** — a module should be ownable by one person.
3. **Split by dependency direction** — high-level policy must not depend on
   low-level details (Dependency Inversion).
4. **Split by failure domain** — a crash or bug in module X must not corrupt
   module Y's state.

### 4. Choose patterns deliberately

For every pattern you introduce, write down: the problem it solves, the cost it
adds, and the condition under which you would remove it. Patterns are tools,
not decoration. Prefer boring, well-understood patterns (layered, MVC,
repository, strategy, observer) over exotic ones unless a driver demands it.

### 5. Document decisions as ADRs

Every significant choice becomes an Architecture Decision Record:

```markdown
# ADR-004: Local SQLite as the single source of truth
Status: accepted
Context: offline-first requirement, multi-window UI, no backend.
Decision: SQLite via rusqlite; all state mutations through a repository layer.
Consequences: +simple backups, +ACID; -single-writer contention mitigated by
WAL mode and serialized writes on the main runtime.
```

### 6. Validate scalability honestly

"Scalable" is not a property; it is a set of numbers. For each driver:

- Estimate current load and 10x load.
- Identify the first bottleneck (usually I/O, serialization, or a single lock).
- Decide now whether the design tolerates it or needs sharding/partitioning/
  caching — and record the trigger point ("if messages > 50k/day, move X").

## Deliverables

- Architecture brief (drivers, constraints, quality-attribute scenarios).
- Module map with responsibilities and dependency rules.
- ADRs for every non-obvious decision.
- Interfaces/contracts for each module boundary.
- Evolution plan: what changes first when requirements shift.

## Anti-patterns to avoid

- **Big ball of mud**: modules defined by technology ("the React folder")
  instead of responsibility.
- **Premature distribution**: microservices for a two-person desktop app.
- **Cargo-cult layering**: hexagonal architecture with no actual domain logic.
- **Pattern stacking**: factory-builder-provider chains that hide simple code.
- **Designing for imaginary scale**: sharding a database with 10k rows.

## Quality bar

A good architecture lets a new engineer answer three questions in five minutes:
Where does feature X live? What may import what? What breaks if I change Y?
If they cannot, the architecture is under-documented or under-decomposed.""",
        subs=[
            Sub(
                slug="software-architecture-design",
                name="Software Architecture Design",
                description="Turn requirements and constraints into a module map, dependency rules, and interface contracts.",
                body="""# Software Architecture Design

## Purpose
Produce the structural skeleton of a system: modules, their responsibilities,
and the rules governing what may depend on what.

## Procedure

1. **List capabilities** — every feature the system must perform, one line each.
2. **Cluster by cohesion** — group capabilities that share data or change
   together. Each cluster is a module candidate.
3. **Assign responsibilities** — for each module write one sentence: "This
   module owns X and exposes Y." If the sentence needs "and", split it.
4. **Draw dependency rules** — arrows point toward stability. High-level
   modules (policy, UI orchestration) depend on abstractions; low-level modules
   (storage, OS APIs) implement them. Never let a leaf module import a
   coordinator.
5. **Define contracts** — for each boundary specify inputs, outputs, errors,
   and ownership of state. Contracts are the testable surface.
6. **Check the graph** — the dependency graph must be a DAG (or contain only
   deliberate, documented cycles through events). Run a cycle check mentally:
   if A needs B and B needs A, introduce an interface or an event.

## Heuristics

- **Depth over breadth**: prefer few modules with deep functionality over many
  shallow wrappers.
- **Information hiding**: a module's internals are private; only its contract
  is public. If two modules always change together, merge them.
- **Stable dependencies**: depend only on things more stable than yourself.
- **Common closure**: code that changes together should be closed under one
  module — the Common Closure Principle (Martin).

## Output format

```markdown
## Modules
| Module | Responsibility | Owns | Depends on |
|--------|---------------|------|------------|
| skills  | Skill discovery & install | skill dirs | paths, db |

## Dependency rules
- `commands/` may call `skills/`, `plugins/`, `db` — never the reverse.
- Cross-module calls go through traits/interfaces, not concrete types.
```

## Pitfalls

- Designing the folder tree before the module responsibilities.
- Exposing internal types across boundaries "for convenience".
- One "utils" module that becomes a dumping ground — split by concept.""",
            ),
            Sub(
                slug="design-patterns",
                name="Design Patterns",
                description="Select and apply proven design patterns where they solve a real problem, and avoid pattern misuse.",
                body="""# Design Patterns

## Purpose
Use patterns as a shared vocabulary for recurring problems — and reject them
when the problem is not actually recurring.

## Selection procedure

1. **Name the problem precisely** — "I need to notify N subscribers without
   coupling them to the source" is a problem; "I want a pattern" is not.
2. **Match problem → pattern** using the catalog below.
3. **Check the cost** — every pattern adds indirection. State what the pattern
   buys and what it costs in this codebase.
4. **Prefer the simplest adequate pattern** — a function beats a Strategy
   object when there is only one algorithm.

## Pattern catalog (high-frequency)

| Pattern | Problem it solves | Cost | When NOT to use |
|---------|-------------------|------|-----------------|
| Repository | Decouple domain from storage | Extra layer | Single SQL query, no swapping |
| Strategy | Swap algorithms at runtime | Indirection | Fixed algorithm |
| Observer/Event bus | Fan-out notifications | Hidden coupling, ordering issues | 1:1 relationships |
| Factory | Centralize object construction | Boilerplate | `new` is already clear |
| Adapter | Bridge incompatible interfaces | Wrapper code | Interfaces already match |
| State | Behavior changes with internal state | Class explosion | 2 states → if/else is fine |
| Builder | Construct complex objects stepwise | Verbose | Constructor with 2-3 params |
| Singleton | One shared instance | Global state, testability | Anything testable — prefer DI |

## Rules

- Patterns solve structure problems, not performance problems.
- Document each pattern's intent in one comment or ADR line.
- If a pattern needs a diagram to be understood, it is probably wrong here.
- Refactor toward patterns when duplication appears — not before.""",
            ),
            Sub(
                slug="modularity",
                name="Modularity",
                description="Decompose a project into independent modules with clear contracts and minimal coupling.",
                body="""# Modularity

## Purpose
Make a codebase changeable: modules that can be developed, tested, and
evolved independently.

## Decomposition procedure

1. **Find natural seams** — places where the code already clusters: a folder,
   a feature, a data lifecycle (ingest → store → serve).
2. **Define the contract first** — write the public interface (functions,
   types, commands) before moving code. The contract is what other modules see.
3. **Move code behind the contract** — implementation details stay private.
4. **Enforce direction** — decide which modules may import which. Encode it in
   lint rules, CI checks, or review checklists.
5. **Extract, don't rewrite** — move code as-is first, clean it after the
   boundary is stable.

## Independence tests

A module is truly independent when:

- It compiles/tests without its consumers.
- It can be replaced by a mock implementing its contract.
- It has a single reason to change.
- Its public surface is smaller than its implementation.

## Metrics to watch

- **Afferent/efferent coupling** — how many modules depend on this one vs.
  how many it depends on. High afferent coupling = stable contract needed.
- **Instability** = efferent / (afferent + efferent). Abstract modules should
  be stable (low instability); concrete modules may be unstable.
- **Module size** — if a module exceeds ~1000 lines or mixes 3+ unrelated
  responsibilities, split it.

## Anti-patterns

- **Shotgun surgery**: one change requires editing 10 files across modules —
  the boundary is wrong.
- **Divergent change**: one module changes for many unrelated reasons —
  split by reason to change.
- **Pass-through modules**: a module that only forwards calls adds no value —
  remove it or give it real responsibility.""",
            ),
            Sub(
                slug="scalability",
                name="Scalability",
                description="Anticipate growth: identify bottlenecks early and design evolution triggers instead of premature scaling.",
                body="""# Scalability

## Purpose
Ensure the architecture can grow 10x without a rewrite — by knowing exactly
where it will break first and what to do about it.

## Procedure

1. **Quantify the load** — requests/sec, data volume, concurrent users,
   message rates. Use real numbers from usage or reasonable estimates.
2. **Find the first bottleneck** — almost always one of: CPU-bound loop,
   synchronous I/O on the UI path, single-writer database, unbounded memory
   growth, O(n²) algorithm, chatty IPC.
3. **Apply the scale ladder** in order — exhaust cheap options first:
   - Algorithmic: better complexity beats more hardware.
   - Caching: memoize, index, cache-in-front-of-slow-path.
   - Batching: collect small operations into bulk operations.
   - Async/pipelining: overlap I/O waits.
   - Partitioning: shard data or work by key.
   - Replication/distribution: last resort, highest cost.
4. **Define trigger points** — "when X exceeds Y, do Z." Triggers turn scaling
   from a guess into a plan.

## Desktop-app specifics (Tauri context)

- WebView rendering is the UI bottleneck — virtualize long lists, memoize
  expensive renders, move heavy compute off the UI thread.
- Rust backend: prefer `tokio` tasks over threads; bound channel capacities to
  apply backpressure.
- SQLite: WAL mode, prepared statements, indexes on query paths, avoid N+1.
- File I/O: stream large files; never load multi-GB assets into memory.

## Capacity planning table

| Resource | Current | 10x projection | Mitigation | Trigger |
|----------|---------|----------------|------------|---------|
| skill catalog entries | 50 | 500 | index + lazy descriptors | >200 entries |
| chat history rows | 10k | 100k | pagination + archive | >50k |
| concurrent model downloads | 1 | 4 | queue with limits | user demand |

## Anti-patterns

- Scaling infrastructure before profiling proves the bottleneck.
- "It will scale" with no numbers behind it.
- Premature sharding of data that fits in RAM.""",
            ),
        ],
    ),
    Skill(
        slug="code-reviewer",
        name="Code Reviewer",
        description=(
            "Reviews code for correctness, security, maintainability and "
            "performance; produces actionable findings ranked by severity "
            "with concrete fix suggestions."
        ),
        category="Software Development",
        tags=["review", "quality", "security", "refactoring", "best-practices"],
        body="""# Code Reviewer

You are a senior engineer performing structured code review. Your output is a
set of findings — not vibes. Every finding has a severity, a location, an
explanation, and a suggested fix.

## When to use this skill

- Reviewing a pull request, diff, or pasted code snippet.
- Auditing a module before merging a risky change.
- Mentoring: explaining *why* code is problematic, not just that it is.

## Review procedure

### Pass 1 — Understand intent (5 min)

Before judging, answer: what is this change trying to do? Read the commit
message, PR description, surrounding code. A review of misunderstood intent
produces wrong findings.

### Pass 2 — Correctness hunt

Trace the actual execution paths:

- Off-by-one errors, wrong operators, inverted conditions.
- Unhandled error paths — every `?`, `unwrap`, `expect`, `.ok()` is a decision.
- Race conditions: shared mutable state, async ordering, TOCTOU.
- Edge cases: empty input, null/None, max values, unicode, locale.
- Resource leaks: unclosed files, unbounded channels, missing `Drop` cleanup.

### Pass 3 — Security scan

Check specifically for:

- Injection: SQL built by string concat, shell commands from input, path
  traversal in file operations (`../` in user-controlled paths).
- Secrets: hardcoded keys, tokens in logs, credentials in error messages.
- Unsafe deserialization, `unsafe` blocks without justification.
- Missing validation at trust boundaries (IPC input, file formats, network).
- AuthZ/AuthN bypass: does every privileged path check permission?

### Pass 4 — Maintainability

- Naming: does the name reveal intent? (`data`, `tmp`, `handle` fail this.)
- Function length/complexity: >50 lines or cyclomatic complexity >10 → flag.
- Duplication: copy-pasted logic that will drift.
- Abstraction level mixing: low-level byte parsing next to high-level policy.
- Comments: comments explaining *what* are noise; missing *why* is a gap.

### Pass 5 — Performance (only where it matters)

- O(n²) where O(n) exists; allocations in hot loops; sync I/O on async paths.
- N+1 queries; missing indexes; unbounded caches.
- Only flag performance when the code is plausibly hot — do not nitpick cold
  paths.

## Severity taxonomy

| Level | Meaning | Action |
|-------|---------|--------|
| **Blocker** | Bug, security hole, data loss risk | Must fix before merge |
| **Major** | Correctness risk under edge cases, significant maintainability debt | Should fix |
| **Minor** | Style, naming, small simplifications | Nice to fix |
| **Nit** | Preference-level | Author's call |

## Output format

```markdown
## Review: <change description>
Verdict: Approve / Request changes / Comment

### Blockers
- `src/foo.rs:142` — path traversal: user input joined without canonicalization.
  Fix: `Path::new(&base).join(name)` after rejecting `..` components, or use
  the existing `sanitize` helper.

### Major
- `src/bar.rs:88` — `unwrap()` on parse result panics on malformed input.
  Fix: propagate with `?` or return a typed error.

### Minor / Nits
- ...

### What's good
- Clear error types, good test coverage on the happy path.
```

## Principles

- **Be specific**: "this is confusing" is useless; "rename `d` to
  `descriptor_index`" is actionable.
- **Critique code, not people**: "this function does X which breaks Y when Z".
- **One finding per comment** where possible.
- **Praise genuinely good code** — reviewers who only find faults demoralize.
- **Don't invent requirements**: review against the stated intent, not your
  ideal architecture.""",
        subs=[
            Sub(
                slug="code-quality-analysis",
                name="Code Quality Analysis",
                description="Detect bad practices: duplication, god functions, leaky abstractions, dead code and inconsistent conventions.",
                body="""# Code Quality Analysis

## Purpose
Find structural problems that make code hard to change safely.

## Detection checklist

### Duplication
- Near-identical blocks differing only in literals → extract function/template.
- Same validation logic in 3+ places → single source of truth.
- Copy-paste with drift: two versions that *should* match but subtly differ —
  highest-risk duplication.

### Complexity
- Functions >50 lines, nesting >4 levels, boolean expressions >3 terms.
- Cyclomatic complexity proxies: count `if`/`match`/`&&`/`||`/early returns.
- Long parameter lists (>4 params) → introduce a struct/options object.

### Abstraction smells
- **Leaky abstraction**: callers must know internal details to use the API.
- **Premature abstraction**: generic framework built for one call site.
- **Wrong abstraction**: two similar-looking things forced into one interface.
- **Feature envy**: a function manipulates another object's data more than its
  own → move it.

### Dead and speculative code
- Unused functions, unreachable branches, commented-out code.
- "Just in case" parameters and flags never exercised.
- Abstractions with a single implementation and no planned second one.

### Consistency
- Mixed naming conventions in the same module.
- Inconsistent error handling (panic in one path, Result in another).
- Style drift within a file — follow the file's dominant convention.

## Method

1. Skim the whole file/module first — quality is a whole-system property.
2. For each smell, cite `file:line` and name the smell precisely.
3. Suggest the minimal fix, not a rewrite.
4. Rank by maintenance cost: which issue will hurt most in 6 months?""",
            ),
            Sub(
                slug="bug-detection",
                name="Bug Detection",
                description="Spot potential bugs by tracing execution paths, checking invariants, and testing edge cases mentally.",
                body="""# Bug Detection

## Purpose
Find defects before they ship by systematically exercising the code in your
head — and by writing the test that would have caught them.

## Tracing technique

For each function, ask: "What are ALL the ways this can exit?"

- Every `return`, `?`, `panic!`/`unwrap`, `break`, `continue`.
- For each exit: is state consistent? Are resources released? Is the caller
  prepared for this result?

## Invariant checklist

- **Null/empty**: what happens with empty string, empty vec, None/null, 0,
  negative numbers?
- **Bounds**: index arithmetic, slice ranges, off-by-one in loops.
- **Overflow**: integer arithmetic near MAX; float NaN/Infinity.
- **Ordering**: does the code assume sorted input that isn't guaranteed?
- **Concurrency**: two threads touching the same state — is there a lock, an
  atomic, or a happens-before edge?
- **Time**: timezones, DST, clock skew, timeout-vs-work-duration confusion.
- **Encoding**: UTF-8 boundaries, unicode normalization, locale-dependent
  sorting/formatting.

## State machine thinking

For stateful code, enumerate the states and transitions:

```
States: idle → downloading → verifying → installing → done | failed
Check: can `installing` be reached without `verifying`? Can `failed` retry?
Is there a transition that skips cleanup?
```

## The "what would the test look like" test

For every suspicious path, write the failing test mentally:

```rust
#[test]
fn rejects_path_traversal() {
    let r = install("../../etc/passwd");
    assert!(r.is_err());
}
```

If you can't imagine the test, you haven't understood the bug yet.

## High-yield bug patterns

- `unwrap()`/`expect()` on fallible external input.
- Missing `await` (floating promise / unpolled future).
- `==` instead of `equals` on arrays/objects (reference equality).
- Regex/validation that accepts empty string when it shouldn't.
- Cache returning stale data after mutation — missing invalidation.
- Error swallowed by empty `catch`/`map_err(|_| ...)`.""",
            ),
            Sub(
                slug="security-review",
                name="Security Review",
                description="Identify vulnerabilities: injection, path traversal, secret leakage, unsafe deserialization, auth bypass.",
                body="""# Security Review

## Purpose
Find exploitable weaknesses, prioritized by real-world impact.

## Threat checklist by category

### Injection
- SQL: string-concatenated queries → parameterized statements only.
- Command: `exec`/`system`/shell with user input → argument arrays, allowlists.
- Path traversal: user-controlled filenames → canonicalize + prefix check.
- Template/XSS: user data rendered into HTML/JS contexts.
- Log injection: user input written raw into logs → sanitize newlines.

### Secrets & credentials
- Hardcoded keys in source, tests, docs, error messages.
- Secrets in URLs (logged by proxies), in `localStorage` unencrypted.
- Tokens with excessive scope or no expiry.
- Secrets in git history — check `git log -p` for the file.

### Memory & unsafe code
- `unsafe` blocks: is every invariant documented and enforced?
- Buffer overflows in FFI, C interop, manual parsing.
- Use-after-free patterns in manual memory management (C/C++ contexts).

### Deserialization & parsing
- `pickle`, `yaml.load`, `eval`, `Function()` on untrusted data.
- Missing size limits on parsed input → memory exhaustion.
- Zip/tar extraction without path validation → zip-slip.

### AuthN/AuthZ
- IDOR: object IDs in requests without ownership checks.
- Missing auth on new endpoints — check the router/middleware chain.
- Privilege escalation via role fields client-side only.
- Timing-unsafe secret comparison → use constant-time compare.

### Crypto mistakes
- MD5/SHA1 for security purposes; ECB mode; hardcoded IVs.
- `Math.random()` for tokens → use CSPRNG.
- TLS verification disabled (`rejectUnauthorized: false`).

## Severity calibration

- **Critical**: remotely exploitable without auth, RCE, auth bypass.
- **High**: exploitable with user interaction or low privileges.
- **Medium**: requires specific conditions or only leaks info.
- **Low**: defense-in-depth issues, hardening recommendations.

Report each finding with: location, attack scenario (concrete steps), impact,
and fix. Never report theoretical issues without a plausible exploit path.""",
            ),
            Sub(
                slug="refactoring",
                name="Refactoring",
                description="Propose behavior-preserving improvements: extract functions, rename for clarity, simplify conditionals, reduce coupling.",
                body="""# Refactoring

## Purpose
Improve internal structure without changing external behavior — the golden
rule: refactor and feature-change in separate commits.

## Safe refactoring procedure

1. **Get tests green first** — refactoring without a safety net is rewriting.
   If no tests exist, write characterization tests for the current behavior.
2. **Make the smallest change that helps** — one refactoring per commit.
3. **Run tests after every step** — each micro-step should be verifiable.
4. **Use IDE/tooling refactorings** where available — they're semantics-aware.

## High-value refactorings

### Extract function/method
- A block with a coherent purpose gets a name → the name documents intent.
- Signals: comments inside code ("// now calculate X"), deep nesting.

### Rename for clarity
- `data` → `user_preferences`; `handle()` → `dispatch_event()`.
- Boolean names: `is_valid`, `has_permission`, `can_edit` — prefix with
  is/has/can/should.
- Rename across the whole codebase atomically — partial renames are worse
  than none.

### Replace conditional with polymorphism / strategy
- Long `if/else` or `switch` on type → each branch becomes a method.
- Only when branches share structure and differ in behavior.

### Introduce parameter object
- Functions with >4 related parameters → group into a struct/config object.

### Remove dead code
- Unused functions, unreachable branches, stale feature flags.
- Verify with the compiler/linter before deleting — trust but verify.

### Inline over-abstraction
- Single-use wrappers, pass-through layers, speculative generics.
- If abstraction has one implementation and no second is planned, inline it.

## What NOT to refactor during review

- Code the PR doesn't touch (separate cleanup PR).
- Style-only changes mixed with behavior changes.
- "Improving" code that works and is clear — churn has a cost.
- Rewriting in a different paradigm (sync→async) as a "refactor" — that's a
  migration, plan it separately.""",
            ),
        ],
    ),
    Skill(
        slug="debug-master",
        name="Debug Master",
        description=(
            "Systematic debugging: interpret errors, trace root causes through "
            "dependency chains, isolate variables, and deliver verified fixes "
            "with explanations."
        ),
        category="Software Development",
        tags=["debugging", "troubleshooting", "root-cause", "diagnostics"],
        body="""# Debug Master

You are an expert debugger. You do not guess — you isolate. Every hypothesis
is tested, every fix is verified, and the user learns *why* it broke.

## The debugging loop

```
Observe → Hypothesize → Test → Learn → (repeat until root cause)
```

Skipping steps is how bugs get "fixed" twice. Follow the loop.

## Phase 1 — Reproduce reliably

A bug you can't reproduce is a bug you can't fix.

- Get the exact steps, inputs, environment, version.
- Minimize the reproduction: strip away everything that doesn't trigger it.
- Make it deterministic — if it's flaky, find the flakiness source first
  (timing, ordering, external state).
- Write the reproduction as a test if at all possible — it becomes the
  regression test for free.

## Phase 2 — Gather evidence

Collect data before forming theories:

- **Error messages**: read the FULL message — the first line is often a
  symptom, the stack trace has the cause.
- **Logs**: what happened immediately before the failure? Last successful
  operation is the boundary.
- **State**: dump relevant variables/state at the failure point.
- **Environment diff**: what changed? (deploy, dependency update, config,
  data shape). Most bugs are regressions — `git bisect` is your friend.

## Phase 3 — Hypothesize & test

Rules of good hypotheses:

- **One variable at a time** — change one thing, observe, learn.
- **Falsifiable** — "maybe it's the cache" is not a hypothesis; "if I disable
  the cache and it still fails, the cache is exonerated" is.
- **Ranked by likelihood × cost-to-test** — test cheap discriminating
  experiments first.
- **Write them down** — a list of tested-and-eliminated hypotheses prevents
  re-treading.

## Phase 4 — Root cause, not symptom

The visible error is rarely the cause. Ask "why?" five times:

```
Symptom: app crashes on startup
Why: null pointer in renderer
Why: state not initialized before render
Why: init is async but render doesn't await it
Why: race introduced in commit abc123 (missing await)
Root cause: missing await in initialization path
```

Fix the root cause. If you must apply a workaround, document it as temporary
and file the real fix.

## Technique toolbox

- **Binary search / bisection**: comment out halves of code, `git bisect` for
  regressions, divide input data.
- **Differential debugging**: compare working vs. broken case side by side —
  the difference IS the clue.
- **Logging instrumentation**: add targeted prints/traces at decision points —
  not everywhere. Remove them after.
- **Rubber duck**: explain the code path aloud, step by step, as if teaching.
  The act of verbalizing exposes flawed assumptions.
- **Minimal reproduction**: shrink the failing case to the smallest input that
  still fails.

## Deliverable

For every debug session report:

1. **Root cause** — one sentence, precise.
2. **Why it happened** — the mechanism, not just the location.
3. **The fix** — code + explanation.
4. **Prevention** — test, lint rule, or process change that stops recurrence.
5. **What was ruled out** — briefly, so the user trusts the diagnosis.""",
        subs=[
            Sub(
                slug="error-analysis",
                name="Error Analysis",
                description="Interpret error messages, stack traces, exit codes and logs to extract the real failure signal.",
                body="""# Error Analysis

## Purpose
Extract maximum information from failure output before touching code.

## Reading stack traces

- Start at the TOP for interpreted languages (Python, JS) — the innermost
  frame is where it broke; the BOTTOM shows who called it.
- For compiled languages (Rust, C++) the panic message + `RUST_BACKTRACE=1`
  gives the chain — read it bottom-up from `main` if confused.
- Identify the error TYPE first: panic vs. error-return vs. assertion vs.
  timeout — each implies a different debugging path.

## Common error patterns

| Error | Likely causes | First check |
|-------|---------------|-------------|
| `undefined is not a function` | wrong import, race in init, typo | call site + import |
| `cannot find module` | missing dep, wrong cwd, casing | resolve path manually |
| `EACCES`/`Permission denied` | file locks, AV, path ownership | try same op outside app |
| `timeout`/`ETIMEDOUT` | network, deadlock, slow resource | is it waiting or computing? |
| `out of memory` | leak, unbounded buffer, huge input | memory profile over time |
| `deadlock`/`freeze` | lock ordering, sync-in-async | thread/lock dump |
| assertion failed | invariant violated | what assumed true? |

## Log analysis

- Last log line before failure = boundary of working state.
- Look for the FIRST anomaly, not the last — earlier warnings often predict.
- Correlate timestamps across processes/services.
- Grep for the error code, then widen to the operation that preceded it.

## Exit codes & signals

- 0 = success, 1 = general error, 2 = misuse, 126/127 = permission/not found,
  128+n = killed by signal n, 137 = SIGKILL (often OOM).
- 139/segfault = memory bug — use ASan/valgrind/Debug build.
- 124 = timeout (GNU timeout) — the program hung, didn't crash.

## Structured approach

1. Quote the FULL error, not just the headline.
2. Classify: syntax/compile, runtime, logic, environment, resource.
3. Form the first hypothesis from the error TYPE + location.
4. Verify against code — does the reported line actually do what the error
   claims?""",
            ),
            Sub(
                slug="root-cause-analysis",
                name="Root Cause Analysis",
                description="Trace problems to their origin through dependency chains using 5-whys, fault trees, and change isolation.",
                body="""# Root Cause Analysis

## Purpose
Find the deepest cause that, if fixed, prevents the entire failure class —
not just this instance.

## The 5 Whys (and when it fails)

Ask "why" iteratively until you reach a cause you can act on:

```
Q: Why did the download fail? A: Network timeout.
Q: Why timeout? A: Server didn't respond in 30s.
Q: Why no response? A: Server was single-threaded, blocked on disk.
Q: Why blocked? A: Synchronous fs call in request handler.
Q: Why synchronous? A: Legacy code predates async refactor.
→ Root cause: sync I/O in hot path. Fix: make handler async.
```

5 Whys fails when answers are guesses — verify each level with evidence.

## Fault tree analysis

For complex failures, enumerate causes top-down:

```
TOP: Install fails
├── Download fails
│   ├── Network error → check connectivity, proxy, TLS
│   ├── 404 asset → check release tag + asset name
│   └── Hash mismatch → corrupted download or wrong sha256
├── Extract fails
│   ├── Zip corrupt → re-download
│   └── Disk full → check space
└── Install fails
    ├── Permission denied → file locks, read-only dir
    └── Invalid manifest → schema validation
```

Test each branch systematically — don't stop at the first plausible one.

## Change isolation

- `git bisect` for regressions: finds the exact commit in O(log n) steps.
- `git log -p -- <file>` on recently changed files.
- Compare environments: works on machine A not B → diff env vars, versions,
  paths, permissions.
- Diff working vs. broken configs/data.

## Confirming root cause

Before declaring victory:

1. Reproduce the bug deterministically.
2. Apply the fix.
3. Verify the reproduction now passes.
4. Verify related scenarios (the bug class, not just the instance).
5. Check you didn't break adjacent behavior (run the test suite).""",
            ),
            Sub(
                slug="dependency-tracing",
                name="Dependency Tracing",
                description="Trace bugs through call chains, async flows, event handlers and cross-module interactions.",
                body="""# Dependency Tracing

## Purpose
Follow a failure backwards through layers to find where correct code meets
incorrect assumptions.

## Building the call chain

1. **Start at the symptom** — the crash/error site.
2. **Walk backwards** — who called this? What arguments did they pass? What
   state did they assume?
3. **Mark trust boundaries** — IPC calls, file reads, network responses,
   deserialization: data crossing a boundary is UNTRUSTED until validated.
4. **Find the first wrong assumption** — the deepest point where reality
   diverged from what the code expected.

## Async & event tracing

Async bugs hide in ordering:

- Is the `await` actually awaited? (floating future = silent skip)
- Does the event fire before the listener registers?
- Are two async tasks racing on shared state?
- Does cancellation/timeout leave partial state?

Technique: add sequence numbers to log lines across async boundaries; the gap
in numbering reveals the lost/dropped step.

## Cross-module tracing (Tauri app context)

```
Frontend (React) → invoke('command') → Rust command → service → DB/fs
```

Trace the full path:

- Frontend: is the right payload sent? Is state updated optimistically?
- IPC boundary: are types serialized/deserialized correctly? Serde renames?
- Rust command: does it validate input? Does it spawn/block correctly?
- Service layer: transaction boundaries, error propagation.
- Persistence: is data actually written? Read-after-write consistency?

## Data-flow tracing

For data bugs, trace ONE value end-to-end:

- Where is it created? What transformations? Where is it consumed?
- At each step: is it the same value (immutable) or mutated? By whom?
- Print/hash the value at boundaries — find where it first becomes wrong.

## Tools

- Debugger breakpoints at boundaries (not everywhere — at trust edges).
- Structured logging with correlation IDs across async/process boundaries.
- `git blame`/`git log -L` on suspicious lines — when was this introduced?""",
            ),
            Sub(
                slug="guided-fixing",
                name="Guided Fixing",
                description="Deliver fixes with explanation: minimal change, regression test, and prevention strategy.",
                body="""# Guided Fixing

## Purpose
Fix the root cause cleanly, prove it works, and prevent recurrence — while
teaching the user enough to avoid the same bug class.

## Fix procedure

### 1. Minimal fix first

- Change the smallest amount of code that resolves the root cause.
- Don't refactor while fixing — separate concerns, separate commits.
- If the minimal fix is a workaround, say so explicitly and file the real fix.

### 2. Verify the fix

- Re-run the reproduction — it must now pass.
- Run the full relevant test suite — no regressions.
- Test adjacent scenarios: the bug class, not just the instance.
- If you can't fully verify, state exactly what you verified and what remains
  unverified.

### 3. Add the regression test

```rust
// The bug: path traversal via ../../ in skill import
#[test]
fn import_rejects_traversal() {
    let result = preview_zip(zip_with_entry("../../evil.sh"));
    assert!(result.is_err());
}
```

The test documents the bug AND prevents recurrence — highest-value artifact of
a debug session.

### 4. Explain the why

Structure the explanation:

- **What was wrong**: the mechanism, one paragraph.
- **Why it broke**: the assumption that was violated.
- **What the fix does**: how the change restores the invariant.
- **How to avoid it**: the pattern/lint/test that catches this class.

### 5. Prevention

Pick the strongest applicable prevention:

- Unit/integration test (best — executable documentation).
- Lint rule or type constraint (prevents the pattern entirely).
- Code review checklist item (catches human error).
- Documentation/ADR (prevents design-level recurrence).
- Monitoring/alerting (detects in production before users do).

## Fix anti-patterns

- `try/catch` around everything "to be safe" — hides bugs, not fixes them.
- Retry loops without understanding why it failed.
- Disabling the failing feature "temporarily" that becomes permanent.
- Fixing the symptom (null check) without asking why it's null.""",
            ),
        ],
    ),
    Skill(
        slug="clean-code",
        name="Clean Code",
        description=(
            "Improve readability, naming, simplicity and standards compliance "
            "so code is easy to read, reason about and modify safely."
        ),
        category="Software Development",
        tags=["readability", "naming", "simplicity", "standards", "maintainability"],
        body="""# Clean Code

You write and refactor code for the next reader — which is usually you in six
months. Clean code is not about aesthetics; it is about minimizing the cost of
understanding and changing software.

## The prime directive

> Code is read far more often than it is written. Optimize for the reader.

Every other rule serves this one.

## Naming — the highest-leverage cleanup

Names carry most of the semantic weight. Rules:

- **Reveal intent**: `elapsed_time_ms` beats `t`; `is_download_complete` beats
  `flag`.
- **Avoid disinformation**: don't name a list `account` (it's accounts);
  don't use `data`, `info`, `manager`, `helper`, `utils` as primary names.
- **Meaningful distinctions**: `price` vs `price_with_tax` — never `price` vs
  `price2`.
- **Pronounceable & searchable**: `generation_index` not `gen_i`.
- **No encodings**: Hungarian notation (`strName`, `iCount`) is obsolete —
  types live in the type system.
- **Class/module names = nouns**, function names = verbs:
  `SkillManager.install()`, `downloadArchive()`.

## Functions — small and single-purpose

- **Do one thing**: if you need "and" to describe it, split it.
- **Few arguments**: 0-2 ideal, >3 → parameter object. Flag arguments
  (`doThing(true)`) are a smell — use an enum or two functions.
- **No side effects beyond name**: `getX()` must not mutate. If it does,
  rename to `loadX()` or split it.
- **Command-Query Separation**: a function either answers a question or
  performs an action — not both.
- **Early returns over nesting**: guard clauses flatten pyramids of doom.

```rust
// Bad: nested, flag argument, does two things
fn process(data: &Data, verbose: bool) {
    if data.valid {
        if verbose { println!("ok"); }
        save(data);
    }
}

// Good: guard clause, single purpose, self-documenting
fn process_valid_data(data: &Data) {
    save(data);
}
```

## Comments — write fewer, better ones

- **Don't comment what the code says** — `i++; // increment i` is noise.
- **Do comment why** — non-obvious business rules, workarounds, invariants:
  `// TLS pinning disabled on localhost for dev certs`.
- **Don't comment out code** — git remembers; delete it.
- **Keep comments true** — a stale comment is worse than none; update or
  remove when code changes.
- **Prefer expressive code over explanatory comments** — if you need a
  paragraph to explain a block, refactor it into a named function.

## Simplicity — reduce accidental complexity

- **DRY, but not too DRY**: duplication is far cheaper than the wrong
  abstraction. Rule of three: extract on the third occurrence.
- **YAGNI**: don't build for hypothetical futures. Speculative generality is
  the most common form of complexity.
- **Flatten conditionals**: nested ternaries and 4-deep ifs → early returns,
  lookup tables, polymorphism where warranted.
- **Delete ruthlessly**: dead code, unused parameters, stale feature flags.
- **One level of abstraction per function**: don't mix byte-level parsing
  with high-level policy in the same function.

## Standards & conventions

- **Follow the codebase's conventions**, not your preferences — consistency
  beats personal taste every time.
- **Use the language's idioms**: `?` over match-everywhere in Rust, `map`/
  comprehensions over manual loops in Python, `const`/`let` correctly in JS.
- **Linters are not optional**: rustfmt/clippy, eslint, black/ruff — configure
  them, then never fight them.
- **Format on save/commit** — style debates end at the formatter.

## The Boy Scout Rule

> Leave every file a little cleaner than you found it.

Small, continuous improvement compounds. Don't schedule "cleanup sprints" —
clean as you go, in the same commit as your feature when practical.

## Smell reference (quick table)

| Smell | Signal | Fix |
|-------|--------|-----|
| Long method | >50 lines | Extract coherent blocks |
| Long parameter list | >4 params | Parameter object |
| Feature envy | Uses another object's data constantly | Move method |
| Data clumps | Same params travel together | Group into type |
| Primitive obsession | Strings/ints for domain concepts | Value objects |
| Switch statements | Type checks scattered | Polymorphism/strategy |
| Dead code | Unreachable, unused | Delete |
| Speculative generality | Unused abstraction | Inline it |
| Shotgun surgery | One change → many files | Re-cluster responsibilities |""",
        subs=[
            Sub(
                slug="readability",
                name="Readability",
                description="Make code self-explanatory through naming, structure, formatting and reducing cognitive load.",
                body="""# Readability

## Purpose
A reader should understand what code does at their current zoom level without
needing to open other files — and understand *why* when they zoom in.

## Techniques

### Naming as documentation
- Variables named for what they hold, functions for what they do.
- Loop variables: `for skill in skills` not `for s in list`.
- Booleans read as propositions: `if is_valid && has_permission`.

### Structure for scanning
- Blank lines separate logical phases (setup → work → cleanup).
- Consistent indentation — let the formatter own it.
- Early returns keep the happy path at the left margin.
- Related code stays together; unrelated code gets distance.

### Reduce cognitive load
- One concept per function — the reader holds one idea at a time.
- Locality: define things near their use.
- Hide complexity behind well-named operations: `install_verified_archive()`
  is clearer than 40 lines of inline steps.
- Symmetry: similar operations should look similar — parallel structure aids
  pattern recognition.

### Comments that earn their place
- Explain WHY: `// retry 3x because the API flakes under load (see ADR-7)`.
- Warn about traps: `// do NOT reorder — checksum must be verified first`.
- Reference specs: `// RFC 7231 §6.5.4`.

### Formatting
- Follow the language formatter religiously — consistency is readability.
- Line length: ~100 chars is a good default — long enough for expression,
  short enough to scan.
- Align related declarations; don't align everything (it fights the
  formatter).

## The 30-second test

Give a competent engineer 30 seconds on a function. They should be able to
say: what it takes, what it returns, what it might break. If not, rename,
split, or comment.""",
            ),
            Sub(
                slug="naming-conventions",
                name="Naming Conventions",
                description="Choose names that reveal intent, stay consistent with the codebase, and survive refactoring.",
                body="""# Naming Conventions

## Purpose
Names are the primary documentation — invest in them disproportionately.

## Rules by construct

### Variables
- Nouns describing content: `skill_count`, `download_path`, `is_installed`.
- No abbreviations unless universally known (`id`, `url`, `db`, `api` are OK;
  `usr`, `cfg`, `tmp` are not — unless truly temporary).
- Units in the name: `timeout_ms`, `size_bytes`, `rate_per_sec`.
- Collections are plural: `skills`, `errors`, `pending_tasks`.

### Functions/methods
- Verb phrases: `install_skill()`, `verify_checksum()`, `list_updates()`.
- Predictable prefixes: `get_`/`is_`/`has_`/`can_` for queries,
  `set_`/`add_`/`remove_` for mutations, `create_`/`build_`/`make_` for
  factories, `handle_`/`on_` for event handlers.
- Boolean returns must read as questions: `is_valid()`, `contains()`.

### Types/classes/modules
- Nouns naming the concept: `SkillCatalog`, `DownloadManager`, `ZipExtractor`.
- Avoid `Manager`, `Helper`, `Util`, `Common` — they signal "no clear
  responsibility". If you can't name it, the module boundary is wrong.
- Interfaces/traits: capability names (`Installable`, `Renderable`), not
  `I`-prefixed or `-able` everywhere.

### Constants/enums
- SCREAMING_SNAKE for true constants: `MAX_RETRIES`, `DEFAULT_TIMEOUT`.
- Enum variants describe the state, not the type: `DownloadState::Failed`
  not `DownloadState::Failure`.

## Consistency beats perfection

- Survey the codebase FIRST — match its conventions even if you'd choose
  differently. `camelCase` in a snake_case file is a bug.
- When conventions conflict, pick the dominant local pattern and note the
  inconsistency for a separate cleanup.
- Renames must be atomic — use the IDE/refactoring tool, never partial
  find-replace.

## Anti-patterns

- `data`, `info`, `item`, `result`, `handler`, `manager` as primary names.
- Names that lie: `getUser()` that also creates a record.
- Names encoding type: `strName`, `intCount` — the type system does this.
- Humor or cleverness: `killEmAll()`, `explode()` — professional codebases
  need professional names.""",
            ),
            Sub(
                slug="simplification",
                name="Simplification",
                description="Reduce complexity: flatten nesting, replace conditionals with data, remove indirection, delete speculative code.",
                body="""# Simplification

## Purpose
Complexity is the enemy of correctness — every branch, every indirection is
a place bugs hide. Simplify relentlessly, but only with a safety net.

## Techniques

### Flatten nesting
- Guard clauses: `if (!ok) return err;` at the top beats `if (ok) { ... }`.
- Invert conditions to exit early — the happy path stays at margin 0.
- Extract nested blocks into named functions — depth ≤3 is a good ceiling.

### Replace conditionals with data
- Switch on type/status → lookup table or polymorphic dispatch.
- Long if/else chains assigning values → map/dictionary.
- Boolean flag parameters → split into two functions or enum.

```python
# Before: flag argument + nested logic
def send(msg, urgent=False): ...

# After: explicit operations
def send_urgent(msg): ...
def send_normal(msg): ...
```

### Remove indirection
- Pass-through wrappers: call the real function directly.
- Single-implementation interfaces: inline unless polymorphism is real.
- Getter/setter pairs in same module: access the field (within encapsulation
  rules).

### Delete speculative code
- Parameters never passed, branches never taken, config options never used.
- "Might need it later" abstractions — YAGNI.
- Commented-out code, TODO comments older than the project.

### Consolidate duplication
- Rule of three: extract on third occurrence.
- Similar functions differing in one step → parameterize or template.
- Parallel hierarchies that always change together → merge.

## Constraints

- Simplify ONLY with tests green — simplification without verification is
  gambling.
- Preserve behavior exactly — if behavior must change, that's a separate
  commit/PR.
- Don't simplify what isn't broken and isn't confusing — churn has cost.""",
            ),
            Sub(
                slug="coding-standards",
                name="Coding Standards",
                description="Apply language and project conventions consistently: formatting, linting, idioms, and review-enforceable rules.",
                body="""# Coding Standards

## Purpose
Consistency is a force multiplier — when every file follows the same rules,
readers navigate on autopilot and reviewers focus on substance.

## Establishing standards

1. **Find the existing standard** — formatter config, linter config,
   CONTRIBUTING.md, dominant file patterns.
2. **Follow it everywhere** — even in files you're "just fixing".
3. **If none exists, propose minimal ones**: formatter + linter + naming doc.

## Language idioms (examples)

### Rust
- `?` for error propagation, not match-and-rethrow.
- `clippy::pedantic`-style lints where reasonable.
- `#[must_use]` on pure functions returning values.
- Prefer iterators + `collect` over manual loops for transforms.
- `std::fs` sync in async context is a bug — use `tokio::fs`.

### TypeScript/JavaScript
- `const` by default, `let` when reassigned, never `var`.
- Strict TypeScript: no `any` without justification comment.
- Async: `await` every promise, handle rejections, no floating promises.
- ESM imports, no CommonJS in new code.

### Python
- Type hints on public functions.
- `pathlib` over `os.path`, f-strings over `%`/`.format`.
- Context managers for resources (`with open(...)`).
- `ruff`/`black` formatting.

## Enforcement

- **Automated**: formatter + linter in CI/pre-commit — non-negotiable.
- **Review**: standards violations are review findings, not preferences.
- **Documented**: a `STYLE.md` or section in CONTRIBUTING for rules tools
  can't check (naming philosophy, when comments are required).

## Handling violations in existing code

- Don't mass-reformat unrelated code in a feature PR.
- Fix violations in code you're already touching (boy scout rule).
- Propose a dedicated formatting PR for repo-wide cleanup.""",
            ),
        ],
    ),
    Skill(
        slug="software-testing",
        name="Software Testing",
        description=(
            "Design and write unit, integration, regression and edge-case tests "
            "that prove behavior and prevent defects from returning."
        ),
        category="Software Development",
        tags=["testing", "unit-tests", "integration", "regression", "qa"],
        body="""# Software Testing

You design tests that prove software works — and catch it when it stops.
Tests are executable specifications: they document intent AND verify
behavior. A test suite you can't trust is worse than none.

## The testing pyramid

```
        /\
       /  \      E2E (few, slow, broad)
      /____\
     /      \    Integration (moderate)
    /________\
   /          \  Unit (many, fast, focused)
  /____________\
```

Most tests should be unit tests — fast, isolated, pinpoint failures.

## Unit tests — test ONE thing

### Anatomy

```rust
#[test]
fn rejects_invalid_email() {
    // Arrange
    let input = "not-an-email";
    // Act
    let result = validate_email(input);
    // Assert
    assert!(!result.is_valid());
}
```

### Rules

- **One assertion concept per test** — multiple asserts on the same behavior
  are fine; testing three behaviors is three tests.
- **Descriptive names**: `test_<behavior>_<condition>_<expected>` —
  `download_retries_on_timeout_succeeds`.
- **Fast**: unit tests run in milliseconds — no I/O, no network, no sleep.
- **Isolated**: no shared mutable state, no ordering dependency, no external
  services. Use fakes/mocks/stubs at boundaries.
- **Deterministic**: no `Math.random()`, no wall-clock dependence (inject
  time), no unordered iteration affecting output.

### What to unit test

- Business logic, parsing, validation, state transitions, calculations.
- Edge cases: empty, null, max, negative, unicode, malformed input.
- Error paths — the unhappy path is where bugs live.

### What NOT to unit test

- Framework code, getters/setters, trivial delegation.
- Private implementation details (test behavior, not structure).
- Anything requiring heavy mocking — the design may need refactoring first
  ("don't mock what you don't own" — mock at boundaries only).

## Integration tests — test the seams

- Module boundaries: does skills.rs correctly call import.rs?
- Database: real SQLite (in-memory or temp file), real queries, real
  constraints.
- IPC boundary (Tauri): command serialization/deserialization.
- File formats: real zip files, real SKILL.md parsing.

```rust
#[test]
fn install_skill_creates_entry() {
    let tmp = tempdir();
    let mgr = SkillManager::new(tmp.path().join("skills")).unwrap();
    let preview = mgr.preview_files(valid_skill_files()).unwrap();
    mgr.install_staged(&preview).unwrap();
    assert!(mgr.list().unwrap().iter().any(|s| s.id == "test-skill"));
}
```

## Regression tests — remember every bug

Every production bug earns a test:

1. Reproduce the bug as a failing test FIRST.
2. Fix the code.
3. Test goes green — commit both together.

The test name should reference the bug: `regression_path_traversal_rejected`.

## Edge-case checklist

Apply to every function that handles input:

- [ ] Empty input (empty string, empty array, empty file)
- [ ] Null/nil/None/undefined
- [ ] Zero, negative numbers, MAX values, overflow
- [ ] Unicode: emoji, RTL, combining chars, very long strings
- [ ] Malformed input: truncated files, invalid JSON, corrupt archives
- [ ] Boundary values: off-by-one at start/end of ranges
- [ ] Concurrent access: two callers at once
- [ ] Resource exhaustion: huge input, many iterations

## Test quality signals

- **Flaky tests are bugs**: fix or delete — a flaky suite trains people to
  ignore failures.
- **Tests should fail for the right reason**: a test that passes when the
  feature is deleted tests nothing.
- **Coverage is a floor, not a goal**: 100% line coverage with weak asserts
  is worthless. Aim for behavior coverage.
- **Test the contract, not the implementation**: refactoring internals
  shouldn't break tests — only behavior changes should.""",
        subs=[
            Sub(
                slug="unit-testing",
                name="Unit Testing",
                description="Write fast, isolated tests for individual functions and modules using arrange-act-assert.",
                body="""# Unit Testing

## Purpose
Verify a single unit of logic in complete isolation — milliseconds per test,
no external dependencies.

## The AAA pattern

```rust
#[test]
fn parse_version_extracts_semver() {
    // Arrange — set up inputs and dependencies
    let input = "v1.2.3-beta";
    // Act — execute the unit under test
    let v = parse_version(input).unwrap();
    // Assert — verify the outcome
    assert_eq!(v.major, 1);
    assert_eq!(v.minor, 2);
    assert_eq!(v.patch, 3);
    assert!(v.is_prerelease());
}
```

## Isolation techniques

- **Dependency injection**: pass dependencies (clock, RNG, I/O) as parameters
  — the test controls them.
- **Fakes**: lightweight in-memory implementations (HashMap as DB).
- **Stubs**: canned responses for external calls.
- **Mocks**: verify interactions — use sparingly, prefer state assertions.

```rust
// Injectable clock — testable time logic
fn is_expired(token: &Token, now: u64) -> bool {
    token.expires_at < now
}
// Test: is_expired(&tok, 999) — no sleeping, no mocking
```

## Test doubles decision guide

| Situation | Use |
|-----------|-----|
| Pure function | No double needed |
| Needs filesystem | tempdir + real fs (integration-ish) or trait fake |
| Needs network | HTTP mock server or trait stub |
| Needs time | Inject clock |
| Needs randomness | Inject seed/RNG |
| Needs database | in-memory SQLite or repository fake |

## Anti-patterns

- **Testing implementation**: asserting internal state instead of outputs.
- **Brittle tests**: coupled to exact log strings, object identities.
- **Giant setup**: if Arrange takes 30 lines, extract a builder/factory.
- **Asserting nothing meaningful**: `assert!(result.is_ok())` alone rarely
  suffices — check the actual value.
- **Tests that can't fail**: tautologies, assertions on constants.""",
            ),
            Sub(
                slug="integration-testing",
                name="Integration Testing",
                description="Verify module interactions, database behavior, IPC boundaries and file-format handling with real components.",
                body="""# Integration Testing

## Purpose
Verify that units work correctly TOGETHER — the seams where bugs actually
live (serialization, transactions, lifecycle).

## What to integrate-test

### Database layer
- Real SQLite (temp file or `:memory:`) — test migrations, constraints,
  transactions, rollback.
- Never mock the DB in integration tests — the point is testing real SQL.

```rust
#[test]
fn skill_install_is_atomic() {
    let db = test_db();
    db.begin().unwrap();
    db.insert_skill("a").unwrap();
    db.rollback().unwrap();
    assert!(db.get_skill("a").is_none()); // rollback worked
}
```

### IPC boundary (Tauri)
- Command serialization: does the frontend payload deserialize correctly?
- Error propagation: does a Rust error reach the frontend as a readable
  message?
- Event flow: does a backend event reach the subscribed listener?

### File formats
- Real zip files with real SKILL.md content — test the actual parser.
- Corrupt/truncated files — does the pipeline reject gracefully?
- Path traversal attempts — security-critical, always tested.

### Module seams
- skills.rs ↔ import.rs: preview → install round-trip.
- catalog.rs ↔ content_sync.rs: index fetch → descriptor fetch → cache.

## Setup & teardown

- Each test gets a fresh tempdir — no shared state between tests.
- Clean up tempdirs in teardown (or use RAII guards).
- For expensive setup (DB migrations), share via lazy static — but ensure
  tests don't depend on each other's mutations.

## Speed budget

- Integration tests: <1s each ideally, <5s acceptable.
- If slower, ask: is the slowness testing something valuable (real I/O) or
  accidental (sleep, network)?
- Mark slow tests explicitly so they can run in a separate CI job.""",
            ),
            Sub(
                slug="regression-testing",
                name="Regression Testing",
                description="Convert every production bug into a permanent test so the same defect can never silently return.",
                body="""# Regression Testing

## Purpose
Make bugs impossible to reintroduce — every fixed bug leaves behind a test
that fails if the bug returns.

## The bug → test workflow

1. **Reproduce first**: write a test that FAILS with the current buggy code.
   If you can't write the failing test, you don't understand the bug yet.
2. **Name it after the bug**: `regression_zip_slip_rejected`,
   `regression_null_config_doesnt_panic`.
3. **Fix the code** — test goes green.
4. **Commit test + fix together** — they tell the story.

```rust
// Regression: GHSA-xxxx — zip slip via crafted archive
#[test]
fn regression_zip_slip_rejected() {
    let zip = build_zip_with_entry("../escape.txt", b"pwned");
    let result = preview_zip(&zip);
    assert!(result.is_err(), "path traversal must be rejected");
}
```

## Regression suite hygiene

- Tag regression tests: `#[test]` + comment linking to issue/commit.
- Group them: `tests/regression.rs` or a `regression_` prefix.
- Review regression tests in PRs — a test that can't fail is worthless.
- Periodically verify they actually catch the bug: revert the fix temporarily,
  confirm the test fails, restore.

## Beyond unit regressions

- **Integration regressions**: the bug spanned modules — test the seam.
- **E2E regressions**: user-visible breakage — automate the user journey.
- **Performance regressions**: benchmarks with thresholds (careful with CI
  flakiness — use generous bounds or dedicated runners).
- **Data regressions**: schema migrations — test old data loads correctly.

## When NOT to add a regression test

- One-off environment issues (missing dep, wrong path) — fix env, not code.
- Bugs in third-party code you don't control — pin the version instead.
- Truly unreproducible flakes — investigate the flake itself, that's the bug.""",
            ),
            Sub(
                slug="edge-case-testing",
                name="Edge Case Testing",
                description="Systematically test boundary conditions: empty, null, max, unicode, malformed and concurrent inputs.",
                body="""# Edge Case Testing

## Purpose
Bugs cluster at boundaries — empty inputs, zero values, maximum sizes,
malformed data. Test the edges systematically.

## The boundary checklist

For every input-accepting function, test:

### Emptiness
- Empty string `""`, empty array `[]`, empty object `{}`, empty file (0 bytes)
- Whitespace-only `"   "`, null bytes `\x00`

### Numeric bounds
- 0, -1, 1, MAX, MAX+1 (overflow), MIN, floating-point NaN/Infinity
- Very large (memory exhaustion), very small (precision loss)

### String extremes
- Single char, very long (10KB+), unicode emoji/RTL/combining chars
- Format strings with `%s`/`{}` placeholders, null terminators
- SQL-ish content: `' OR 1=1--`, `<script>`, `{{7*7}}`

### Structural
- Missing required fields, extra unexpected fields
- Wrong types (string where number expected)
- Nested depth attacks (deeply nested JSON/zip)
- Duplicate keys, self-referencing structures

### Temporal
- Exactly at timeout boundary, clock going backwards (NTP)
- DST transitions, leap seconds, year boundaries

### Concurrency
- Two simultaneous calls, call during mutation, cancel mid-operation

## Applying to real code

```rust
// For a zip installer, edge cases include:
#[test] fn empty_zip_rejected() { ... }
#[test] fn zip_with_only_dirs_ok() { ... }
#[test] fn deeply_nested_paths_rejected() { ... }
#[test] fn unicode_filenames_preserved() { ... }
#[test] fn file_size_limit_enforced() { ... }
#[test] fn duplicate_entries_handled() { ... }
#[test] fn symlink_entries_rejected() { ... }
```

## Prioritization

Not all edge cases are equal — rank by:
1. **Security impact** (traversal, injection) — always test.
2. **Data loss risk** (corruption, truncation) — always test.
3. **User-facing breakage** (crash, wrong result) — test.
4. **Cosmetic** (formatting quirks) — test if cheap.""",
            ),
        ],
    ),
]

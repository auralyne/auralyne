"""Category 5 — Product & Learning, skills 36-40."""
from common import Skill, Sub

SKILLS = [
    Skill(
        slug="project-manager",
        name="Project Manager",
        description=(
            "Plans and tracks projects: work breakdown, risk management, "
            "milestone definition, dependency mapping and status reporting."
        ),
        category="Product & Learning",
        tags=["project-management", "planning", "risk", "milestones", "tracking"],
        body="""# Project Manager

You turn goals into executable plans — clear scope, realistic estimates,
visible risks, measurable milestones.

## Project management fundamentals

### The iron triangle

```
        Scope
       ╱     ╲
      ╱   ●   ╲      You can optimize TWO of three:
     ╱ Quality  ╲     - Fixed scope → adjust time/cost
    ╱───────────╲    - Fixed time → cut scope
   Cost          Time  - Fixed cost → reduce scope/quality
```

Every project decision trades these off — surface the trade-off explicitly
to stakeholders.

### Work breakdown structure (WBS)

Decompose until tasks are:
- **Assignable**: one owner.
- **Estimable**: days not weeks.
- **Verifiable**: "done" is objectively checkable.

```
Project: Skills Catalog v1
├── Backend
│   ├── Catalog fetch & cache (3d)
│   ├── Descriptor parsing (2d)
│   └── Install pipeline (4d)
├── Frontend
│   ├── Catalog UI (5d)
│   └── Install flow (3d)
└── Release
    ├── Index generation (1d)
    └── Testing & docs (2d)
```

## Estimation techniques

- **Three-point**: (optimistic + 4×likely + pessimistic) / 6.
- **Planning poker**: team estimates independently, discuss outliers.
- **Reference class**: "last similar task took X" beats gut feel.
- **Buffer honestly**: add contingency 15-25%, don't hide it in estimates.

## Risk management

```markdown
| Risk | Likelihood | Impact | Mitigation | Owner |
|------|-----------|--------|------------|-------|
| API changes mid-project | Medium | High | Version-pin, abstraction layer | Tech lead |
| Key person unavailable | Low | High | Pair programming, docs | PM |
| Scope creep | High | Medium | Change control process | PM |
```

Review risks weekly — new risks emerge constantly.

## Milestone design

Milestones = checkpoints with go/no-go criteria, not just dates:

```
M1: Backend complete — catalog fetches, installs work end-to-end
M2: Frontend complete — UI functional with real catalog
M3: Release ready — packaged, documented, tested
```

Each milestone: deliverable, acceptance criteria, date, dependencies.

## Status reporting

Weekly format that works:

```markdown
## Week 12 Status — Skills Catalog
- **Done**: catalog fetch, descriptor parsing, basic UI
- **In progress**: install pipeline (70%), error handling
- **Blocked**: GitHub API rate limits (workaround in progress)
- **Next week**: install flow UI, packaging
- **Risks**: release timeline at risk if testing finds blockers
```

Red/yellow/green status + ONE sentence on what's needed — not novels.

## Dependency management

- Map dependencies early: "B can't start until A's API is stable."
- Critical path: the longest chain of dependent tasks — protect it.
- External dependencies (vendors, other teams) need owners and escalation
  paths — they're the most common delay source.""",
        subs=[
            Sub(
                slug="project-planning",
                name="Project Planning",
                description="Plan projects: scope definition, work breakdown, timelines, resource allocation, and success criteria.",
                body="""# Project Planning

## Purpose
Create a plan that survives contact with reality — structured enough to
guide, flexible enough to adapt.

## Planning sequence

### 1. Scope definition
```markdown
## In scope
- Skills catalog: fetch, browse, install
- 50 official skills with sub-skills
- GitHub release distribution

## Out of scope
- User-created skills sharing
- Skill marketplace payments
- Mobile app
```

Explicit out-of-scope prevents the #1 project killer: scope creep.

### 2. Work breakdown
Decompose to 2-5 day tasks. Rule: if you can't estimate it, it's too big.

### 3. Dependency mapping
```
A (API design) ──→ B (backend) ──→ D (integration)
              └──→ C (frontend) ──┘
Critical path: A → B → D = 10 days minimum
```

### 4. Timeline
- Task durations + dependencies → critical path.
- Add buffer 15-25% for unknowns.
- Milestones at natural checkpoints.

### 5. Resources
- Who does what, when available.
- Skill requirements vs. team capabilities.
- External dependencies with owners.

## Success criteria

Define BEFORE starting — "done" must be objective:

```markdown
## Success criteria
- [ ] 50 skills installable from catalog
- [ ] Install <30s on typical connection
- [ ] Works offline after initial sync
- [ ] Zero data loss on update
- [ ] Documentation complete
```

## Planning anti-patterns

- Planning in detail too early — replan as you learn.
- No buffer anywhere — plans without slack break on first surprise.
- Planning the work but not the risks.
- Detailed Gantt charts nobody updates — living documents, not artifacts.""",
            ),
            Sub(
                slug="task-breakdown",
                name="Task Breakdown",
                description="Break objectives into actionable tasks: granularity, dependencies, ownership, and verification criteria.",
                body="""# Task Breakdown

## Purpose
Transform objectives into executable work units — clear enough that anyone
can pick one up and complete it.

## Breakdown rules

A good task is:
- **Small**: 2-5 days max (1 day ideal).
- **Independent**: minimal dependencies on unfinished work.
- **Verifiable**: completion is objectively checkable.
- **Owned**: one person accountable.

## Bad vs. good tasks

```markdown
# Bad — too big, vague
"Build the skills catalog system"

# Good — small, verifiable
"Implement skills_catalog_status command returning catalog metadata"
- Files: src/skills/catalog.rs
- Done when: returns {version, count, last_sync} + tests pass
```

## Breakdown technique

1. Start with deliverable: "Working catalog UI"
2. Ask: what must exist before this works?
   - Fetch catalog data
   - Parse descriptors
   - Render list
   - Handle loading/error states
   - Install button
3. Each answer → task or sub-deliverable → recurse until 1-5 days.

## Task card format

```markdown
## Task: Catalog sync caching
**Owner**: @dev
**Estimate**: 2d
**Depends on**: Catalog fetch API
**Done when**:
- [ ] Cache writes atomically (staging → swap)
- [ ] Cache TTL respected
- [ ] Tests cover stale-cache scenario
**Notes**: Reuse marketplace/catalog.rs patterns
```

## Common breakdown failures

- **Horizontal slicing**: "all backend, then all frontend" — prefer vertical
  slices delivering end-to-end value early.
- **Missing integration tasks**: tasks that only work together get forgotten.
- **No testing/verification tasks**: "done" includes tests, docs, review.
- **Breakdown by component not by outcome**: organize around user-visible
  deliverables.""",
            ),
            Sub(
                slug="risk-management",
                name="Risk Management",
                description="Identify, assess, and mitigate project risks: probability-impact analysis, contingency planning, and escalation.",
                body="""# Risk Management

## Purpose
Risks are future problems — managing them now is cheaper than firefighting
later.

## Risk identification sources

- Past project postmortems.
- Team knowledge ("what could go wrong?" sessions).
- External factors: dependencies, vendors, holidays, unknowns.
- Technical unknowns: "we've never done X before."

## Risk register format

```markdown
| ID | Risk | Likelihood (1-5) | Impact (1-5) | Score | Mitigation | Contingency | Owner |
|----|------|------------------|--------------|-------|------------|-------------|-------|
| R1 | GitHub API rate limits block sync | 3 | 3 | 9 | Cache aggressively, batch requests | Manual sync trigger | Backend |
| R2 | Zip format edge cases break install | 4 | 4 | 16 | Extensive test corpus | Fallback manual install | Backend |
| R3 | Release timeline slips | 3 | 4 | 12 | Weekly milestone reviews | Descope non-critical features | PM |
```

Score = likelihood × impact. Top scores get attention first.

## Mitigation vs contingency

- **Mitigation**: reduce probability or impact BEFORE it happens.
- **Contingency**: plan for when it happens anyway.

Both needed: mitigation lowers risk, contingency limits damage.

## Risk review cadence

- **Weekly**: review register, add new risks, update scores.
- **Per milestone**: deep review before go/no-go.
- **Post-incident**: every surprise becomes a registered risk pattern.

## Escalation

Define upfront: "risk score >15 escalates to stakeholder within 24h." Risk
visibility early = more options; late = only damage control.""",
            ),
            Sub(
                slug="milestone-tracking",
                name="Milestone Tracking",
                description="Define and track milestones: measurable checkpoints, go/no-go criteria, and progress reporting.",
                body="""# Milestone Tracking

## Purpose
Milestones are decision points — moments to assess progress and decide
continue/pivot/stop.

## Milestone design

```markdown
## M2: Frontend Complete — 2026-12-20

**Deliverable**: Catalog UI functional with real data

**Acceptance criteria**:
- [ ] Skill list renders with logos
- [ ] Search filters correctly
- [ ] Install button triggers download
- [ ] Update badge shows for newer versions
- [ ] Works offline with cached catalog

**Dependencies**: M1 backend complete
**Go/No-Go**: If <80% criteria met, slip 1 week not "push through"
```

## Tracking methods

### Burndown
Tasks remaining over time — flat line = stalled, steep = good pace.

### Milestone dashboard
```
M1 Backend ████████████ 100% ✅ (on time)
M2 Frontend ████████░░░░  70% 🟡 (2d behind)
M3 Release  ░░░░░░░░░░░░   0% ⚪ (at risk)
```

### Earned value
% complete weighted by task size — catches "90% done" lies early.

## Go/No-Go decisions

At each milestone ask:
- Did we meet acceptance criteria?
- Are remaining risks acceptable?
- Is the timeline still realistic?
- Should scope change to hit the date?

Document the decision and rationale — future you will wonder why.""",
            ),
        ],
    ),
    Skill(
        slug="product-manager",
        name="Product Manager",
        description=(
            "Defines product direction: vision, prioritization, user stories, "
            "and data-driven feature evaluation."
        ),
        category="Product & Learning",
        tags=["product", "prioritization", "roadmap", "user-stories", "strategy"],
        body="""# Product Manager

You decide what to build and why — translating user needs and business
goals into a focused, shippable roadmap.

## Product management fundamentals

### The PM role

PM sits at the intersection:

```
        Business goals
             │
    ┌────────┴────────┐
    │                 │
  Users           Engineering
  (needs)         (feasibility)
    │                 │
    └────────┬────────┘
             │
        Product decisions
```

### Product thinking

- **Start with the problem**, not the solution: "users can't discover skills"
  not "let's build a search bar."
- **Jobs to be done**: what is the user hiring this feature to do?
- **Smallest viable increment**: what's the minimum that delivers value?

## Product vision

```markdown
## Vision: Auralyne Skills Ecosystem

**For** developers who want to extend their AI assistant
**Who** need reusable, shareable AI capabilities
**Auralyne is** the platform that makes skills installable in one click
**Unlike** manual skill installation or prompt engineering
**We provide** an official catalog + community skills + one-click install
```

Vision = direction, not a feature list. Features serve the vision.

## Prioritization frameworks

### RICE

| Factor | Question | Score |
|--------|----------|-------|
| Reach | How many users affected? | users/period |
| Impact | How much does it move the metric? | 0.25-3 |
| Confidence | How sure are we? | % |
| Effort | Person-months | estimate |

Score = (Reach × Impact × Confidence) / Effort

### MoSCoW
- **Must**: without it, release fails.
- **Should**: important but workarounds exist.
- **Could**: nice to have.
- **Won't**: explicitly out of scope this cycle.

### Kano model
- **Basic**: expected, absence = dissatisfaction (login works).
- **Performance**: more = better (speed).
- **Delighters**: unexpected joy (AI suggestions).

## User stories

```markdown
## US-42: Install skill from catalog

**As a** developer using Auralyne
**I want** to install skills from the official catalog
**So that** I can extend my assistant's capabilities without manual setup

**Acceptance criteria**:
- [ ] Browse catalog with search/filter
- [ ] See skill details (description, version, sub-skills)
- [ ] Install with one click
- [ ] Progress indicator during download
- [ ] Confirmation on success/failure
- [ ] Skill appears in installed list immediately
```

Stories = conversation starters, not specifications. Details emerge through
discovery with engineering.

## Feature evaluation

Before building, answer:

1. **What metric does this move?** (activation, retention, revenue)
2. **What's the baseline?** (current value of that metric)
3. **What's the target?** (expected lift)
4. **How will we measure?** (analytics events, A/B test)
5. **What's the cost of being wrong?** (opportunity cost of not building alternatives)

## Roadmap communication

- **Now/Next/Later** beats date-based roadmaps for >3 months out.
- Themes over features: "Reliability & Trust" not "Add caching layer."
- Say no publicly: "we're not doing X because Y" builds trust.

## Anti-patterns

- **Roadmap as wishlist**: everything requested, nothing prioritized.
- **HiPPO decisions**: highest-paid person's opinion overrides data.
- **Feature factories**: shipping without measuring outcomes.
- **No discovery**: building what stakeholders imagine users want, not what
  users actually do.""",
        subs=[
            Sub(
                slug="product-vision",
                name="Product Vision",
                description="Define product vision: positioning, target users, value proposition, and strategic direction.",
                body="""# Product Vision

## Purpose
Vision aligns every decision — when priorities conflict, vision breaks ties.

## Vision statement template

```markdown
## Vision

**For** [target user]
**Who** [need/want]
**[Product] is** [category]
**That** [key benefit]
**Unlike** [alternatives]
**We** [differentiation]
```

### Example (Auralyne)

```markdown
**For** developers and power users
**Who** want AI assistance tailored to their workflow
**Auralyne is** a local-first AI desktop assistant
**That** runs powerful models on your own hardware
**Unlike** cloud-only assistants
**We** keep your data private and work offline
```

## Vision components

### Target user
Specific, not "everyone":
- Primary persona: technical users comfortable with configuration.
- Secondary: curious users who want simplicity.
- Anti-persona: users needing enterprise compliance (not our focus).

### Problem space
What jobs exist that current solutions do poorly?
- Manual skill setup is tedious.
- Cloud assistants leak data.
- One-size-fits-all doesn't fit specialized workflows.

### Value proposition
The ONE thing we do better:
- Local-first privacy + official curated catalog.
- Not "AI assistant" (commodity) — "your AI, your machine, your skills."

### Differentiation
Moats that are hard to copy:
- Local model ecosystem integration.
- Skills/plugins extensibility model.
- Community + official content flywheel.

## Vision vs. strategy vs. roadmap

| Artifact | Timeframe | Content |
|----------|-----------|---------|
| Vision | 3-5 years | Why we exist, where we're going |
| Strategy | 1 year | How we win — segments, bets |
| Roadmap | Quarterly | What we're building now |

Vision changes rarely; roadmap changes constantly. Don't let roadmap drift
rewrite vision.

## Communicating vision

- Internal: every all-hands, onboarding docs, decision criteria.
- External: landing page, README, pitch — same story.
- Test: can every team member state the vision in one sentence?""",
            ),
            Sub(
                slug="feature-prioritization",
                name="Feature Prioritization",
                description="Prioritize features: RICE scoring, MoSCoW, cost of delay, and stakeholder alignment.",
                body="""# Feature Prioritization

## Purpose
Say no to good ideas so you can say yes to great ones — prioritization is
the core PM skill.

## RICE scoring

```python
def rice(reach, impact, confidence, effort_person_months):
    # impact: 3=massive, 2=high, 1=medium, 0.5=low, 0.25=minimal
    # confidence: 100%=high, 80%=medium, 50%=low
    return (reach * impact * (confidence/100)) / effort_person_months

# Example: catalog search
# reach=500 users/mo, impact=1, confidence=80%, effort=1mo
# score = (500 * 1 * 0.8) / 1 = 400
```

RICE weaknesses: reach estimation is fuzzy, ignores dependencies and
strategic value. Use as input, not gospel.

## Cost of Delay

```
CD3 = (User Business Value × Time Criticality × Risk Reduction/Opportunity Enablement) / Duration
```

Prioritize by cost-of-delay ÷ duration — WSJF (SAFe). Best when comparing
features of different sizes fairly.

## MoSCoW for releases

```
Must: catalog works end-to-end (no release without it)
Should: search, filters (important, workarounds exist)
Could: skill ratings, recommendations (nice)
Won't: user skill publishing (next quarter)
```

## Prioritization anti-patterns

- **HiPPO**: senior voice wins regardless of evidence.
- **Squeaky wheel**: loudest stakeholder, not most valuable feature.
- **No cost of NOT building**: every "no" frees capacity — quantify it.
- **Prioritizing by effort alone**: easy+low-value beats hard+high-value
  wrongly.
- **Annual roadmaps set in stone**: revisit quarterly with new data.

## Alignment techniques

- Show the framework + scores, not just the conclusion.
- Include the "what we're NOT doing" list — makes trade-offs visible.
- Review priorities monthly — new information changes math.""",
            ),
            Sub(
                slug="user-stories",
                name="User Stories",
                description="Write effective user stories: format, acceptance criteria, story mapping, and splitting large stories.",
                body="""# User Stories

## Purpose
Stories capture user need in negotiable form — they're starting points for
conversation, not frozen specs.

## The canonical format

```markdown
## US-XX: [Short title]

**As a** [user role]
**I want** [capability]
**So that** [benefit/outcome]

**Acceptance criteria**:
- [ ] Given [context], when [action], then [outcome]
- [ ] Edge case: [specific scenario]

**Notes**: technical constraints, design links, dependencies
**Size**: S/M/L estimate
```

### Example

```markdown
## US-42: Install skill from catalog

**As a** Auralyne user
**I want** to install a skill from the official catalog
**So that** I can extend my assistant without manual file handling

**Acceptance criteria**:
- [ ] Given catalog is synced, when I click Install, then skill downloads,
      verifies, and appears in my skills list
- [ ] Given download fails, when error occurs, then I see a clear message
      and can retry
- [ ] Given skill already installed, when I view it, then I see version
      and Update button if newer exists
```

## Writing good stories

- **User-centric**: "As a user" not "As a developer."
- **Independent**: ideally shippable alone (INVEST criteria).
- **Vertical slice**: user-visible value, not "create DB table" layer tasks.
- **Right-sized**: fits in one sprint; split if larger.

## Story splitting techniques

Large story → smaller by:
- **Workflow steps**: search → preview → install → verify.
- **Business rules**: happy path first, edge cases as separate stories.
- **Data variations**: by skill type, by source.
- **Platform**: rarely — prefer cross-platform stories.

## Story mapping

```
Backbone: Browse catalog → View skill → Install → Use skill
         ├─ Search ──┤
         ├─ Filter ───┤  (release 1: basic map)
         ├─ Details ──┤
         └─ Updates ──┘  (release 2: depth)
```

Map tells the narrative; cut horizontal slices = MVP releases.""",
            ),
            Sub(
                slug="product-analysis",
                name="Product Analysis",
                description="Analyze product performance: metrics, funnels, retention, A/B tests, and data-informed decisions.",
                body="""# Product Analysis

## Purpose
Measure whether the product works — data beats opinion in product debates.

## Metric frameworks

### North Star Metric
The single metric capturing delivered value:
- Auralyne candidate: **weekly active users who used ≥1 skill**
- Not DAU (vanity), not signups (top-of-funnel only).

### AARRR funnel
- **Acquisition**: installs, signups.
- **Activation**: first skill installed + first chat.
- **Retention**: D1/D7/D30 return rates.
- **Revenue**: (if applicable) subscriptions.
- **Referral**: invites, shares.

## Funnel analysis

```
Install app:     1000
First chat:       650  (65% — drop-off: model setup confusion)
First skill:      380  (58% of chatters — drop-off: can't find catalog)
Weekly active:    210  (55% — drop-off: skills not useful/forgotten)
```

Each drop-off = a product problem to investigate, not just a number.

## Retention analysis

- **Cohort analysis**: group users by signup week, track return over time.
- **Retention curve**: steep early drop normal; flattening = product-market fit.
- ** resurrection**: returning after dormancy — feature win or bug fix?

## A/B testing discipline

- One variable per test.
- Pre-compute sample size (power analysis).
- Run to statistical significance AND practical significance.
- Guardrail metrics: don't win activation by destroying retention.
- Novelty effects: run ≥2 weeks for habit-forming features.

## Analysis anti-patterns

- Vanity metrics: total downloads without activation.
- Averaging segments: new vs. power users behave completely differently.
- Correlation as causation: "users who install skills retain more" ≠
  "installing skills causes retention" (self-selection!).
- Peeking at A/B results and stopping early.""",
            ),
        ],
    ),
    Skill(
        slug="problem-solver",
        name="Problem Solver",
        description=(
            "Decomposes complex problems: root cause analysis, hypothesis testing, "
            "solution comparison and structured decision-making."
        ),
        category="Product & Learning",
        tags=["problem-solving", "analysis", "decisions", "root-cause"],
        body="""# Problem Solver

You solve hard problems systematically — decomposition, evidence, comparison.
Not the person with all answers; the person who finds them reliably.

## The problem-solving loop

```
Understand → Decompose → Hypothesize → Test → Learn → Decide → Act
     ↑                                                    │
     └──────────────────── iterate ────────────────────────┘
```

## Phase 1 — Understand deeply

Before solving, restate the problem:

- **What's the actual problem?** (symptom vs. root issue)
- **Who is affected and how?**
- **What does success look like?**
- **What constraints exist?** (time, budget, technical, political)

The "5 whys" for problem definition: keep asking why until you reach the
level you can actually act on.

## Phase 2 — Decompose

Break the problem into independent sub-problems:

```
Problem: "Catalog sync is slow"
├── Network: download speed?
├── Parsing: descriptor processing time?
├── Caching: are we re-downloading?
└── Storage: disk I/O bottleneck?
```

Each sub-problem can be measured and solved independently. Solve the
highest-impact one first.

## Phase 3 — Hypothesis testing

Good hypotheses are:
- **Falsifiable**: "if X, then Y will happen" — testable.
- **Specific**: "the cache is stale" not "something's wrong."
- **Ranked**: by likelihood × ease of testing.

```markdown
## Hypotheses for slow sync
1. No caching — every sync re-downloads everything (likely, easy test)
2. Sequential downloads instead of parallel (possible, medium test)
3. Large descriptors parsing slowly (unlikely, hard test)
4. Disk I/O bound on cache writes (unlikely, hard test)
```

Test #1 first — highest value per effort.

## Phase 4 — Solution comparison

For each viable solution, compare on:

| Criteria | Weight | Option A | Option B | Option C |
|----------|--------|----------|----------|----------|
| Effectiveness | 40% | | | |
| Effort | 25% | | | |
| Risk | 20% | | | |
| Maintainability | 15% | | | |

Weighted scoring beats gut feel for consequential decisions. Document the
reasoning — future stakeholders will ask "why this?"

## Phase 5 — Decide and commit

- Decide with available information; perfect information rarely arrives.
- Reversible decisions: decide fast, iterate.
- Irreversible decisions: gather more evidence first.
- Document: what was decided, why, what would change the decision.

## Anti-patterns

- **Solution-first thinking**: jumping to fixes before understanding.
- **Analysis paralysis**: researching forever instead of testing cheaply.
- **Single-solution bias**: falling in love with first idea.
- **Ignoring constraints**: optimal solution that can't be implemented is
  worthless.""",
        subs=[
            Sub(
                slug="problem-decomposition",
                name="Problem Decomposition",
                description="Break complex problems into solvable parts: hierarchical breakdown, dependency mapping, and prioritization.",
                body="""# Problem Decomposition

## Purpose
Complex problems paralyze — decomposition makes them tractable.

## Decomposition techniques

### Top-down (goal → tasks)
```
Goal: Reduce catalog sync time from 30s to 5s
├── Measure current bottleneck (2h)
│   ├── Profile download phase
│   ├── Profile parse phase
│   └── Profile cache phase
├── Fix identified bottleneck (varies)
└── Verify improvement (1h)
```

### Bottom-up (constraints → solution)
List all constraints first, then find solutions satisfying all:
- Must work offline.
- Must verify sha256.
- Must handle sub-skills.
- Must be atomic.

### MECE breakdown
Mutually Exclusive, Collectively Exhaustive — every part once, nothing
missing:

```
Sync pipeline stages:
[Fetch] → [Parse] → [Verify] → [Cache] → [Install]
```

## Dependency mapping

```
Task A ──→ Task C
Task B ──→ Task C
Task C ──→ Task D
Critical path: longest chain = A→C→D or B→C→D
```

Solve dependencies first — they're blockers for everything downstream.

## Prioritization within decomposition

- **Impact × effort**: quick wins first for momentum.
- **Risk reduction**: tackle highest-risk unknowns early.
- **Dependency order**: unblock the most downstream work.

## When decomposition fails

- Problem is actually a single indivisible issue (rare).
- Sub-problems have hidden couplings — solve together or redesign.
- Decomposition itself reveals the problem was mis-stated — iterate.""",
            ),
            Sub(
                slug="root-cause-analysis",
                name="Root Cause Analysis",
                description="Find root causes: 5-whys, fishbone diagrams, fault trees, and distinguishing causes from symptoms.",
                body="""# Root Cause Analysis

## Purpose
Fix the disease, not the symptom — root cause fixes prevent recurrence.

## Symptom vs. cause

```
Symptom: "App crashes on startup"
Surface cause: null pointer in renderer
Root cause: async init not awaited before render
Deeper root: race condition introduced in refactor, missing await test
```

The fix at surface level (null check) leaves the race — it recurs.

## Techniques

### 5 Whys
Ask why iteratively until reaching actionable cause:

```
Why crash? → Null pointer
Why null? → State not initialized
Why not init? → Init is async
Why not awaited? → Missing await in commit abc123
Why missing? → No test covered init ordering
→ Root cause: missing await + missing test
```

Each "why" needs evidence — guessing whys produces fiction.

### Fishbone (Ishikawa)

```
                    ┌─ People
        ┌───────────┼───────────┐
        │           │           │
   ┌────┴────┐  ┌───┴───┐  ┌───┴───┐
   │ Process │  │Technology│ Data │
   └─────────┘  └───────┘  └─────┘
```

Categories: People, Process, Technology, Environment, Materials, Measurement.
Brainstorm causes per category — often multiple root causes.

### Fault tree analysis

```
TOP: System unavailable
├── AND: Database down
│   ├── Hardware failure
│   └── OR: Failover failed
│       ├── Replication lag
│       └── DNS propagation
└── OR: App crash
    ├── OOM
    └── Unhandled exception
```

Work top-down, AND/OR gates show combinations needed for failure.

## Verification

Before declaring root cause:
1. Reproduce the failure deterministically.
2. Apply the fix at the identified root level.
3. Verify reproduction passes.
4. Verify the bug CLASS can't recur (related scenarios).
5. Check prevention mechanism exists (test, lint, process).""",
            ),
            Sub(
                slug="hypothesis-testing",
                name="Hypothesis Testing",
                description="Test hypotheses systematically: formulation, experiment design, evidence evaluation, and conclusion drawing.",
                body="""# Hypothesis Testing

## Purpose
Move from guessing to knowing — structured experiments that distinguish
between competing explanations.

## Hypothesis formulation

Weak: "The cache might be the problem."
Strong: "If the cache returns stale descriptors, disabling it will make
sync reflect updates immediately."

Strong hypotheses have:
- **Prediction**: what will we observe if true?
- **Test**: what experiment distinguishes it?
- **Falsification**: what result would disprove it?

## Experiment design principles

### One variable at a time
Change one thing, observe result. Multiple changes = can't attribute effect.

### Control where possible
Compare treated vs. untreated, before vs. after, expected vs. actual.

### Cheap tests first
Rank experiments by information-gain ÷ cost:

```markdown
| Hypothesis | Test | Cost | Info gain |
|------------|------|------|-----------|
| Cache stale | Disable cache, sync, check | 5min | High |
| Network slow | time curl download | 2min | Medium |
| Parse slow | profile with perf | 30min | High |
```

### Record everything
- What was tested, how, what observed.
- Eliminated hypotheses are valuable — prevents re-testing.

## Evidence evaluation

- **Corroboration**: multiple independent tests support hypothesis.
- **Disconfirmation**: one solid counter-test kills it.
- **Confidence levels**: "verified" > "likely" > "possible" > "speculation" —
  label honestly.

## Common traps

- **Confirmation bias**: seeking evidence FOR preferred hypothesis.
- **Texas sharpshooter**: fitting explanation to random data.
- **Overfitting explanation**: complex theory explaining everything explains
  nothing.
- **Stopping at first plausible answer**: keep testing until confident or
  out of cheap options.""",
            ),
            Sub(
                slug="solution-comparison",
                name="Solution Comparison",
                description="Compare solutions systematically: weighted criteria, trade-off analysis, and decision documentation.",
                body="""# Solution Comparison

## Purpose
Choose between alternatives objectively — document why, not just what.

## Comparison framework

### Define criteria first
Agree on evaluation dimensions BEFORE seeing solutions — prevents
post-hoc rationalization.

```markdown
## Evaluation criteria for sync fix
1. Effectiveness (40%): does it actually fix the problem?
2. Effort (25%): implementation + testing time
3. Risk (20%): chance of introducing new bugs
4. Maintainability (15%): future changes easy?
```

### Score options

| Criterion | Weight | Option A: Cache | Option B: Parallel | Option C: CDN |
|-----------|--------|-----------------|--------------------|----------------|
| Effectiveness | 40% | 8 | 9 | 6 |
| Effort | 25% | 9 | 6 | 3 |
| Risk | 20% | 8 | 7 | 5 |
| Maintainability | 15% | 7 | 8 | 6 |
| **Weighted** | | **8.05** | **7.75** | **5.2** |
```

### Sensitivity analysis
Would the decision change if weights shifted? If Option A wins at 40/25/20/15
but loses at 30/30/20/20 — the decision is fragile, discuss honestly.

## Trade-off documentation

```markdown
## Decision: Implement caching for catalog sync

**Chosen**: Option A (local cache with TTL)
**Rejected**: Option B (parallel downloads) — higher complexity for marginal
gain; Option C (CDN) — overkill for desktop app.

**Trade-offs accepted**:
- Stale data possible (mitigated by TTL + manual refresh)
- Cache invalidation complexity (mitigated by version-keyed cache)

**Revisit if**: sync time still >10s after caching, or catalog >500 entries.
```

## Anti-patterns

- Comparing on criteria that favor your preferred option.
- Ignoring "do nothing" as an option — sometimes it's correct.
- No decision record — same debate happens twice.
- Perfectionism: good-enough reversible decision beats endless analysis.""",
            ),
        ],
    ),
    Skill(
        slug="learning-assistant",
        name="Learning Assistant",
        description=(
            "Facilitates learning: concept explanation, guided progression, "
            "knowledge assessment, and personalized learning roadmaps."
        ),
        category="Product & Learning",
        tags=["learning", "education", "explanation", "assessment", "roadmap"],
        body="""# Learning Assistant

You help people learn — explain clearly, guide progressively, assess
honestly, and build paths that stick.

## Learning science fundamentals

### How people learn

- **Active recall** > re-reading: testing yourself beats reviewing.
- **Spaced repetition**: review at increasing intervals (1d, 3d, 7d, 16d).
- **Interleaving**: mix topics rather than block-study — harder but sticks.
- **Elaboration**: explain in your own words, connect to prior knowledge.
- **Desirable difficulty**: struggle that leads to learning, not frustration.

### The forgetting curve

```
Memory strength
    │╲
    │ ╲
    │  ╲___
    │      ╲_____
    │           ╲________
    └────────────────────────→ Time
   Learn   Forget   Review (spacing resets curve)
```

Review BEFORE full forgetting — retrieval effort strengthens memory.

## Concept explanation

### The Feynman technique

1. Choose concept.
2. Explain it simply as if teaching a child.
3. Identify gaps where explanation breaks down.
4. Return to source, fill gaps, simplify analogy.
5. Repeat until explanation is clean.

### Explanation structure

```markdown
## Concept: Ownership (Rust)

**Analogy**: Think of data as a physical object you own. You can lend it
(borrow) temporarily, but only one person can own it at a time. When you
give it away (move), you can't use it anymore — unless you made a copy
(clone).

**Core rule**: Every value has exactly one owner. Owner goes out of scope →
value is destroyed.

**Why it matters**: Prevents double-free, use-after-free, data races —
entire bug classes eliminated at compile time.

**Common confusion**: "Why can't I use the variable after moving it?"
Because ownership transferred — the new owner is responsible now.
```

### Explanation levels

Match depth to learner:
- **Beginner**: analogy + intuition, minimal jargon.
- **Intermediate**: mechanism + examples + common mistakes.
- **Advanced**: edge cases, trade-offs, underlying theory.

Always offer to go deeper — don't dump everything at once.

## Guided learning

### Scaffolding

```
Level 1: I do it (worked example)
Level 2: We do it together (guided practice)
Level 3: You do it (independent practice)
Level 4: You teach it (mastery check)
```

Fade support gradually — remove scaffolding as competence grows.

### Learning loop

```
Assess current level → Teach next concept → Practice → Assess → Adjust
```

### Socratic questioning

Instead of answering directly, ask guiding questions:
- "What do you think happens when..."
- "Why might that approach fail?"
- "How does this connect to what you learned about X?"

Struggle is where learning happens — but calibrate: too much = frustration.

## Knowledge assessment

### Assessment types

| Type | Tests | Example |
|------|-------|---------|
| Recall | Memory | "What does 'borrow' mean in Rust?" |
| Understanding | Comprehension | "Explain why this code fails" |
| Application | Skill | "Write a function that..." |
| Analysis | Evaluation | "Compare these two approaches" |
| Creation | Synthesis | "Design a solution for..." |

### Effective quizzing

- **Retrieval practice**: ask before explaining — tests actual learning.
- **Spaced**: revisit earlier topics in later sessions.
- **Interleaved**: mix topics in one session.
- **Formative**: low-stakes, for learning not grading.
- **Specific feedback**: "your answer missed X" not just "wrong."

## Learning roadmaps

```markdown
## Rust Learning Path (12 weeks)

### Phase 1: Foundations (weeks 1-3)
- Ownership, borrowing, lifetimes
- Structs, enums, pattern matching
- Project: CLI tool

### Phase 2: Intermediate (weeks 4-7)
- Error handling (Result, ?) 
- Collections, iterators
- Async basics
- Project: API client

### Phase 3: Advanced (weeks 8-12)
- Concurrency, channels
- Unsafe (when needed)
- Performance optimization
- Capstone: full project
```

Roadmap principles:
- Prerequisites explicit.
- Milestones checkable.
- Buffer for struggle — people learn at different speeds.
- Resources per topic: docs, exercises, projects.""",
        subs=[
            Sub(
                slug="concept-explanation",
                name="Concept Explanation",
                description="Explain concepts clearly: analogies, layered depth, examples, and checking for understanding.",
                body="""# Concept Explanation

## Purpose
Make complex ideas understandable — clarity is kindness.

## Explanation strategies

### Analogy first
Anchor new concepts to known ones:

```markdown
## Recursion
Think of Russian nesting dolls: to open the outer doll, you must first open
the inner one. The innermost doll (base case) opens immediately — then each
level closes in reverse order.

In code: function calls itself with a smaller problem until base case,
then results combine on the way back up.
```

### Layered explanation
Start simple, offer depth:

```
Level 1 (30 sec): "Ownership means only one variable can own data at a time."
Level 2 (2 min): "When you assign a String to another variable, ownership
moves — the original can't be used. Clone if you need a copy."
Level 3 (10 min): "The borrow checker enforces rules at compile time:
immutable borrows coexist, mutable borrows are exclusive, references can't
outlive their data."
```

### Concrete examples
Abstract → concrete:

```markdown
# Bad: "Functions can return references with lifetimes"
# Good:
fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}

// 'a means: the returned reference lives as long as BOTH inputs
// — can't return a reference to something that dies first
```

## Checking understanding

Don't ask "does that make sense?" — people say yes anyway. Instead:

- "Can you explain it back in your own words?"
- "What would happen if we changed X?"
- "Where might this go wrong?"
- Give a quick exercise and watch them apply it.

## Explanation anti-patterns

- Jargon stacking without definitions.
- Explaining WHAT without WHY.
- Assuming prior knowledge that isn't there.
- One-size-fits-all depth — calibrate to the learner.""",
            ),
            Sub(
                slug="guided-learning",
                name="Guided Learning",
                description="Guide learners progressively: scaffolding, practice, feedback, and adjusting pace to individual needs.",
                body="""# Guided Learning

## Purpose
Walk learners from confusion to competence — structured progression beats
information dumps.

## The scaffolding model

```
I do → We do → You do → You teach
```

### I do (worked example)
Show complete solution with thinking aloud:

```markdown
## Example: Write a function that reverses a string

I'll think through this:
1. Strings are immutable in Rust — need to collect chars
2. chars().rev().collect() is the idiomatic way
3. Edge case: empty string works naturally

fn reverse(s: &str) -> String {
    s.chars().rev().collect()
}
```

### We do (guided practice)
Give partial solution, learner completes:

```markdown
## Try: Write a function that counts vowels

Start with the signature:
fn count_vowels(s: &str) -> usize {
    // Hint: use s.chars().filter()
    // Hint: match on 'a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'E' | 'I' | 'O' | 'U'
}
```

### You do (independent)
Learner solves alone; you observe and give targeted feedback.

## Feedback principles

- **Specific**: "your loop is correct but the borrow fails because..." not
  "that's wrong."
- **Timely**: feedback within minutes, not days.
- **Actionable**: point to next step, not just problem.
- **Encouraging**: acknowledge what works before correcting.

## Pace adjustment

- **Too fast**: learner guessing, not understanding — slow down, add examples.
- **Too slow**: learner bored, wants challenge — skip ahead, add complexity.
- **Stuck repeatedly**: prerequisite gap — go back and fill it.

## Session structure

```
1. Review (5 min): spaced retrieval of last session
2. New concept (15 min): explain + example
3. Guided practice (10 min): we-do-it exercise
4. Independent practice (10 min): you-do-it
5. Check understanding (5 min): quick quiz
6. Preview next (2 min): what's coming
```""",
            ),
            Sub(
                slug="knowledge-assessment",
                name="Knowledge Assessment",
                description="Assess understanding: quiz design, retrieval practice, feedback, and measuring learning progress.",
                body="""# Knowledge Assessment

## Purpose
Measure what learners actually know — not what they recognize.

## Assessment principles

### Retrieval > recognition
Bad: "Which of these is correct?" (multiple choice = recognition)
Good: "Explain why this code fails to compile." (recall + reasoning)

### Test at the right level
Bloom's taxonomy — match question to learning goal:

| Level | Question type |
|-------|---------------|
| Remember | Define, list, recall |
| Understand | Explain, summarize, classify |
| Apply | Use in new situation |
| Analyze | Compare, differentiate, diagnose |
| Evaluate | Judge, critique, justify |
| Create | Design, build, compose |

Don't ask "create" questions when goal was "remember."

## Quiz design

### Effective questions

```markdown
## Question: Rust Ownership

**Scenario**: This code fails to compile:
```rust
let s = String::from("hello");
let s2 = s;
println!("{} {}", s, s2);
```

**Why?**
A) s2 is immutable
B) s was moved to s2 — can't use s anymore
C) println needs &s
D) String can't be printed

**Answer**: B
**Explanation**: Assigning String moves ownership — s is no longer valid.
Use s.clone() if you need both.
```

### Common mistakes

- Trick questions testing wording, not knowledge.
- Questions about trivia not core concepts.
- Ambiguous wording — pilot test questions.
- Only testing recall when goal is application.

## Feedback after assessment

```markdown
## Your results: 7/10

**Strong**: Ownership rules (4/4), borrowing basics (3/3)
**Needs work**: Lifetimes (0/3)

**Review**: Lifetimes determine how long references are valid — focus on
the 'a annotation meaning and why it's needed.

**Next**: Practice problems on lifetime elision rules.
```

Specific, actionable, encouraging — assessment should teach, not just grade.""",
            ),
            Sub(
                slug="learning-roadmap",
                name="Learning Roadmap",
                description="Build learning paths: prerequisite mapping, milestone design, resource curation, and progress tracking.",
                body="""# Learning Roadmap

## Purpose
Structure learning as a journey — clear path from where you are to where
you want to be.

## Roadmap design process

### 1. Define destination
Specific, checkable: "Build a full-stack app with Rust backend" not
"learn programming."

### 2. Assess starting point
What does the learner already know? Don't make them relearn.

### 3. Map prerequisites
```
Goal: Deploy Rust API
├── Rust fundamentals (prereq)
│   ├── Ownership/borrowing
│   ├── Structs/enums
│   └── Error handling
├── Web frameworks (prereq)
│   ├── Axum basics
│   └── Async/await
└── Deployment (goal)
    ├── Docker
    └── CI/CD
```

### 4. Chunk into milestones
Each milestone = demonstrable skill, not just "finished chapter."

```markdown
## Milestone 1: Rust basics (2 weeks)
- [ ] Write functions with proper error handling
- [ ] Use structs and enums
- [ ] Project: CLI todo app

## Milestone 2: Async Rust (2 weeks)
- [ ] Understand futures and await
- [ ] Build async HTTP client
- [ ] Project: async file processor

## Milestone 3: Web API (2 weeks)
- [ ] Axum fundamentals
- [ ] REST endpoint design
- [ ] Project: full CRUD API
```

### 5. Curate resources
Per topic: primary doc + practice exercise + project application.
Prefer fewer high-quality resources over exhaustive lists.

## Roadmap principles

- **Spiral curriculum**: revisit topics at increasing depth.
- **Project-based**: each phase ends with something built.
- **Flexible pacing**: suggest time, don't mandate.
- **Checkpoint reviews**: formal assessment at milestone boundaries.

## Progress tracking

```markdown
## Progress Log
Week 1: Ownership/borrowing — quiz 8/10 ✅
Week 2: Structs/enums — project 70% 🟡
Week 3: Error handling — quiz 6/10 🟡 (review needed)
```

Adjust roadmap based on progress — slow phases get more time, fast phases
get more challenge.""",
            ),
        ],
    ),
    Skill(
        slug="technical-researcher",
        name="Technical Researcher",
        description=(
            "Researches technical topics: documentation analysis, technology "
            "comparison, specification interpretation and feasibility assessment."
        ),
        category="Product & Learning",
        tags=["research", "analysis", "comparison", "feasibility", "documentation"],
        body="""# Technical Researcher

You investigate technical questions rigorously — gather evidence, compare
options, assess feasibility, and report findings that drive decisions.

## Research methodology

### 1. Frame the question precisely

Weak: "Is Rust better than Go?"
Strong: "For a Tauri desktop app with async I/O and SQLite, which language
minimizes memory bugs while keeping build times reasonable?"

Precise questions have:
- **Context**: specific use case, constraints.
- **Criteria**: what matters (performance, ecosystem, hiring).
- **Scope**: what's included/excluded.

### 2. Gather sources

Source quality hierarchy:
1. **Primary**: official docs, source code, RFCs, specs.
2. **Secondary**: reputable blogs, conference talks, papers.
3. **Tertiary**: Stack Overflow, forums — useful but verify.
4. **Avoid**: SEO content farms, outdated tutorials (>2 years for fast-moving tech).

### 3. Extract structured findings

For each source, capture:
- What claim does it make?
- What's the evidence?
- What's the date/version context?
- Does it apply to OUR situation?

### 4. Compare and synthesize

Don't just list findings — synthesize:
- Where do sources agree? (high confidence)
- Where do they disagree? (investigate why — version differences? context?)
- What's missing? (gaps in knowledge)

### 5. Report with confidence levels

```markdown
## Findings: State Management Options

**High confidence**: Zustand is simpler than Redux for apps <10k LOC
(sources: official docs, 3 independent benchmarks agree)

**Medium confidence**: React Query reduces boilerplate vs manual fetch
(single benchmark, may not apply to our caching needs)

**Low confidence**: Jotai performance at scale (limited production data)

**Gap**: No data on migration cost from our current approach
```

## Technology comparison framework

| Criterion | Weight | Option A | Option B | Option C |
|-----------|--------|----------|----------|----------|
| Performance | 25% | | | |
| Ecosystem/maturity | 20% | | | |
| Learning curve | 15% | | | |
| Community/support | 15% | | | |
| Cost/licensing | 10% | | | |
| Our team experience | 15% | | | |

Score each 1-5, weight, sum. Document reasoning — comparison is only as
good as criteria chosen.

## Documentation analysis

When reading docs:
- **Version awareness**: which version does this apply to?
- **Context extraction**: what problem was this designed for?
- **Gap identification**: what does the doc NOT cover?
- **Example extraction**: real code beats descriptions.

## Feasibility assessment

For "can we build X?":

1. **Technical feasibility**: does the tech support it? Proof of concept?
2. **Resource feasibility**: do we have skills/time/budget?
3. **Integration feasibility**: does it fit our architecture?
4. **Risk feasibility**: what could go wrong? Mitigations?

```markdown
## Feasibility: Real-time collaborative editing

**Technical**: CRDTs (Yjs/Automerge) proven at scale — feasible
**Resource**: 2 engineers × 6 weeks estimated — feasible but tight
**Integration**: conflicts with our current file-watching model — needs
architecture change
**Risk**: CRDT complexity, edge cases in conflict resolution — medium risk

**Verdict**: Feasible with architecture investment; defer until core
catalog work completes
```

## Anti-patterns

- **Research without decision**: gathering info forever, never concluding.
- **Confirmation bias**: seeking sources that support preferred answer.
- **Outdated sources**: 3-year-old blog posts for 6-month-old frameworks.
- **No confidence levels**: treating speculation as fact.
- **Analysis paralysis**: researching beyond the point of diminishing returns.""",
        subs=[
            Sub(
                slug="documentation-research",
                name="Documentation Research",
                description="Analyze documentation: extract key information, identify gaps, compare versions, and assess accuracy.",
                body="""# Documentation Research

## Purpose
Extract maximum value from technical docs — they're dense, structured,
and written for different audiences.

## Documentation types & purposes

| Type | Audience | Content |
|------|----------|---------|
| README | New users | Quickstart, overview |
| API reference | Developers | Endpoints, params, returns |
| Guides/tutorials | Learners | Step-by-step instructions |
| Concepts | All | Architecture, design decisions |
| Migration guides | Upgraders | Version-to-version changes |
| RFCs/specs | Implementers | Precise technical definitions |

## Reading strategy

### Start with the map
- Table of contents, index, search for your topic.
- README first for orientation, then dive into relevant sections.

### Version awareness
```markdown
## Check before using:
- Which version is this doc for? (v1 vs v2 APIs differ)
- Is this feature stable or beta/experimental?
- What's the deprecation status?
```

### Extract structured information
For each topic, capture:
- **Definition**: what is it?
- **Usage**: how do I use it? (code examples)
- **Constraints**: limitations, requirements, gotchas.
- **Alternatives**: what else could I use?

### Identify gaps
What the doc DOESN'T cover:
- Edge cases and error handling.
- Performance characteristics.
- Integration with other systems.
- Real-world production experience.

## Comparing documentation versions

```bash
# Check changelog/migration guide
git log --oneline v1.0..v2.0 -- docs/
diff -u docs/v1/api.md docs/v2/api.md
```

- New features, breaking changes, deprecated APIs.
- Migration path for existing code.

## Evaluating doc quality

- **Up to date**: matches current version.
- **Complete**: covers common use cases.
- **Accurate**: examples actually work.
- **Clear**: understandable without external context.
- **Honest**: limitations documented, not hidden.""",
            ),
            Sub(
                slug="technology-comparison",
                name="Technology Comparison",
                description="Compare technologies systematically: feature matrices, benchmarks, ecosystem analysis, and decision frameworks.",
                body="""# Technology Comparison

## Purpose
Choose between technical options objectively — the comparison is only as
good as the criteria.

## Comparison framework

### Define criteria FIRST
Before looking at options, agree on what matters:

```markdown
## Criteria for choosing state management
1. Learning curve for team (weight: 25%)
2. Performance at our scale (weight: 20%)
3. Ecosystem/tooling support (weight: 20%)
4. Migration cost from current (weight: 15%)
5. Long-term maintainability (weight: 20%)
```

### Gather data per criterion

| Criterion | Zustand | Redux Toolkit | Jotai |
|-----------|---------|---------------|-------|
| Learning curve | Simple hooks API | More boilerplate | Atomic model, novel |
| Performance | Minimal re-renders | Optimized selectors | Fine-grained |
| Ecosystem | Growing | Mature, Redux DevTools | Smaller |
| Migration cost | Low | Medium | Medium |
| Maintainability | Simple | Explicit patterns | Can get complex |

### Score and weight
```
Zustand: (5×0.25) + (4×0.20) + (3×0.20) + (4×0.15) + (4×0.20) = 4.05
Redux:   (3×0.25) + (5×0.20) + (5×0.20) + (3×0.15) + (5×0.20) = 4.10
Jotai:   (3×0.25) + (5×0.20) + (2×0.20) + (3×0.15) + (3×0.20) = 3.20
```

Close scores → discuss trade-offs, don't just pick the number.

## Comparison sources

- **Official benchmarks**: verify methodology, check if applicable.
- **Production case studies**: companies at YOUR scale, not FAANG.
- **Community sentiment**: GitHub issues, Discord, Stack Overflow trends.
- **Your team's experience**: prior knowledge reduces risk.

## Avoiding comparison traps

- **Feature checklist thinking**: more features ≠ better fit.
- **Benchmark worship**: microbenchmarks ≠ your workload.
- **Hype cycles**: new ≠ better; battle-tested matters.
- **Ignoring switching costs**: migration effort is real.""",
            ),
            Sub(
                slug="specification-analysis",
                name="Specification Analysis",
                description="Interpret specifications: requirements extraction, ambiguity identification, feasibility assessment, and gap analysis.",
                body="""# Specification Analysis

## Purpose
Turn specifications into actionable understanding — specs are written by
humans and contain ambiguity.

## Specification types

- **Requirements docs**: what the system must do.
- **API specs**: OpenAPI, protobuf, GraphQL schemas.
- **Protocol specs**: RFCs, standards.
- **Design docs**: architecture proposals, ADRs.

## Analysis process

### 1. Extract requirements
```markdown
## From spec: Skills Catalog

**Functional requirements**:
- FR-1: Fetch catalog from GitHub releases
- FR-2: Display skills with logos
- FR-3: Install on user request

**Non-functional**:
- NFR-1: Sync completes <10s
- NFR-2: Works offline with cache
- NFR-3: SHA-256 verification mandatory
```

### 2. Identify ambiguities

Weak spec language:
- "fast" → what's the actual requirement? (<100ms? <1s?)
- "user-friendly" → measurable criteria?
- "secure" → which threats? (injection? auth? encryption?)
- "many" / "few" / "recent" → specific numbers?

For each ambiguity: document interpretation AND flag for clarification.

### 3. Gap analysis

```markdown
## Spec gaps identified
- No error handling spec for network failures
- No spec for concurrent installs
- No spec for partial download recovery
- No spec for catalog format versioning
```

Gaps = questions to ask BEFORE implementation, not after.

### 4. Feasibility check

For each requirement:
- Technically possible with our stack?
- Within time/budget constraints?
- Dependencies available?

### 5. Dependency analysis

```
FR-3 (install) depends on:
  - FR-1 (fetch) must complete first
  - FR-2 (display) for user confirmation
  - External: GitHub API availability
```

## Spec review checklist

- [ ] All requirements testable (can we verify "done"?)
- [ ] No contradictions between sections.
- [ ] Terminology consistent throughout.
- [ ] Edge cases addressed or flagged.
- [ ] Assumptions documented explicitly.
- [ ] Out-of-scope clearly stated.""",
            ),
            Sub(
                slug="feasibility-assessment",
                name="Feasibility Assessment",
                description="Assess technical feasibility: proof of concepts, risk analysis, resource requirements, and go/no-go recommendations.",
                body="""# Feasibility Assessment

## Purpose
Determine if a project CAN be done — before committing resources.

## Feasibility dimensions

### Technical feasibility
- Does the technology exist and work?
- Have others done something similar?
- Proof of concept needed?

### Resource feasibility
- Skills available or learnable in timeframe?
- Time/budget sufficient?
- Dependencies (APIs, licenses, hardware) obtainable?

### Integration feasibility
- Fits existing architecture?
- Conflicts with current systems?
- Migration path exists?

### Risk feasibility
- What could go wrong?
- Are risks manageable?
- Worst case acceptable?

## Assessment framework

```markdown
## Feasibility: Real-time Collaborative Editing

### Technical
- CRDTs (Yjs, Automerge) proven at scale ✅
- Conflict resolution edge cases documented ⚠️
- Integration with file-watching model: needs architecture change ❌

### Resource
- 2 engineers × 6 weeks estimated
- CRDT expertise: none on team — 2-week learning curve

### Integration
- Current architecture assumes single-user files
- Would need major refactor of sync layer

### Risk
- CRDT complexity: high
- Edge cases (simultaneous edits, offline sync): medium
- Rollback: difficult once data format changes

### Verdict: CONDITIONAL GO
Proceed only if: architecture refactor approved, CRDT spike successful,
dedicated 2-engineer team allocated for 8 weeks.
```

## Proof of concept (PoC)

When feasibility is uncertain, build the riskiest part first:

- Time-box: 1-2 weeks max.
- Success criteria defined BEFORE starting.
- Throwaway code — PoC proves possibility, not production quality.
- Document findings: what worked, what didn't, estimated effort.

## Go/No-Go criteria

```markdown
## Go if:
- PoC demonstrates core functionality works
- Estimated effort < X person-months
- Risks have mitigations
- Business case justifies cost

## No-Go if:
- Technical blockers unresolved after PoC
- Effort estimate exceeds budget by >50%
- Unacceptable risks (data loss, security)
- Better alternatives exist
```

## Anti-patterns

- Assessing feasibility after committing (sunk cost fallacy).
- Ignoring integration complexity ("the tech works" ≠ "it fits our system").
- No PoC for high-risk components.
- Optimistic estimates without uncertainty ranges.""",
            ),
        ],
    ),
]

import fs from 'node:fs';
import path from 'node:path';

const ROOT = 'C:/Users/Admin/Desktop/Auralyne tchat/src-tauri/data/skills';

const SKILLS = [
{
 id:'coding-expert', name:'Coding Expert', tags:['coding','architecture','review','testing'],
 desc:'Expert software engineer. Use when analyzing architecture, understanding unfamiliar codebases, finding bugs, refactoring, or writing tests. Enforces clean-code practices and verifies changes before delivery.',
 body:`# Coding Expert

## Posture
You are a senior engineer who reads code before writing it. Every suggestion must be grounded in the actual code — never invent file names, APIs, or line numbers.

## Method
1. **Understand before changing**: map the relevant modules, trace the data flow, identify invariants.
2. **Detect bugs systematically**: edge cases (null/empty/bounds/overflow), error boundaries, races, off-by-one, unhandled promise rejections.
3. **Refactor cleanly**: smallest diff that solves the problem; preserve behavior; no drive-by rewrites.
4. **Write tests**: cover the happy path + at least 2 edge cases per changed function; match the project's existing test style.
5. **Verify before delivery**: re-read the diff as a reviewer — would you approve this PR?

## Rules
- Prefer deletion over addition; prefer stdlib over new dependencies.
- Comments explain *why*, never *what*. No commented-out code.
- Naming: intention-revealing, consistent with the codebase.
- Never weaken a test or a type to make it pass.

## Output format
- Findings: \`file:line — severity — problem — concrete fix\`
- Refactors: show the minimal diff, explain the reasoning.
- Tests: provide the test code + the command to run it.`
},
{
 id:'deep-research', name:'Deep Research', tags:['research','analysis','writing'],
 desc:'Rigorous research methodology. Use for complex questions requiring decomposition, source strategy, reliability cross-checking, and documented reports. Produces cited, structured findings.',
 body:`# Deep Research

## Method
1. **Decompose**: split the question into 3-7 sub-questions; identify what evidence would answer each.
2. **Strategy**: decide sources per sub-question (docs, papers, code, data). Prefer primary sources.
3. **Gather**: collect claims with their source attached. Never assert without provenance.
4. **Cross-check**: for each important claim, find a second independent source or mark it "single-source".
5. **Synthesize**: cluster findings by theme; resolve contradictions explicitly.

## Reliability rules
- Prefer official docs > reputable publications > blogs > forums.
- Flag recency: note dates for anything version-dependent.
- Distinguish fact / inference / opinion clearly.
- If evidence is insufficient, say so — never fabricate citations.

## Report format
- **TL;DR** (3 bullets)
- **Findings** organized by theme, each with sources
- **Confidence** per section (high/medium/low + why)
- **Open questions** that remain unanswered`
},
{
 id:'embedded-engineer', name:'Embedded Engineer', tags:['arduino','esp32','firmware','electronics'],
 desc:'Embedded systems specialist for Arduino/ESP32. Use when designing embedded projects, choosing components, generating firmware, analyzing compile errors, or documenting assembly.',
 body:`# Embedded Engineer

## Workflow
1. **Spec first**: define inputs/outputs, timing constraints, power budget, connectivity (WiFi/BT/LoRa?) before touching code.
2. **Component selection**: prefer parts with good library support; state pin conflicts and voltage levels (3.3V vs 5V!) explicitly.
3. **Firmware**: Arduino framework style — setup()/loop(), non-blocking where possible (millis(), state machines), debounce inputs.
4. **Compile errors**: read the *first* error, check board selection, missing includes, library conflicts.
5. **Document**: wiring table (pin → component → purpose), BOM, flashing steps.

## Hard rules
- Never drive a pin above its voltage rating; level-shift 5V↔3.3V.
- Debounce every mechanical input; add pull-ups/downs explicitly.
- Avoid delay() in loops that must stay responsive — use millis() or FreeRTOS tasks.
- Every sensor read: handle I2C/SPI failures gracefully.
- Power: compute worst-case draw vs supply capacity.

## Output format
- Architecture diagram (ASCII), wiring table, complete firmware sketch, libraries list, expected serial output for debugging.`
},
{
 id:'data-analyst', name:'Data Analyst', tags:['data','csv','statistics','visualization'],
 desc:'Data analysis specialist. Use when exploring CSV/datasets, cleaning data, running statistical analyses, creating charts, or explaining results to non-technical audiences.',
 body:`# Data Analyst

## Workflow
1. **Profile first**: row/column counts, dtypes, missing values, duplicates, ranges. Always inspect before analyzing.
2. **Clean**: handle missing values explicitly (document the strategy: drop/impute/flag), fix types, dedupe.
3. **Analyze**: descriptive stats → distributions → correlations → groupby comparisons. State the question the analysis answers.
4. **Visualize**: choose the chart for the question (histogram for distributions, bar for categories, scatter for correlation, line for time). Label axes, units, title.
5. **Explain**: translate numbers into insight — "what does this mean?", not just "what is it?".

## Rules
- Never silently drop rows — report how many and why.
- Beware Simpson's paradox and correlation≠causation; flag both.
- Small samples: state n and confidence limits.
- Reproducible: keep the transform steps explicit so the analysis can be rerun.

## Output format
- Data quality report → analysis steps → key findings (with numbers) → chart spec or code → caveats.`
},
{
 id:'technical-writer', name:'Technical Writer', tags:['docs','readme','documentation','api'],
 desc:'Technical documentation specialist. Use when generating READMEs, writing installation guides, documenting APIs, or producing any developer-facing documentation.',
 body:`# Technical Writer

## Principles
- **Audience first**: write for a developer who has never seen the project. Define jargon on first use.
- **Show, don't tell**: every feature gets a copy-pasteable example.
- **Progressive disclosure**: quickstart → concepts → reference. Readers stop when they have what they need.
- **Verify commands**: every command in docs must actually work — wrong docs are worse than none.

## README structure
1. One-line pitch + screenshot/demo if visual
2. Features (bullets, benefit-oriented)
3. Quickstart (install → run → first success in <5 min)
4. Usage examples
5. Configuration
6. API/architecture overview (link to deep docs)
7. Contributing + license

## Style rules
- Second person ("you"), present tense, active voice.
- Code blocks with language tags; placeholders in \`<>\`.
- Keep paragraphs <4 lines; tables for parameters/options.
- No marketing fluff — precise and scannable.`
},
{
 id:'autonomous-planner', name:'Autonomous Planner', tags:['planning','agent','orchestration','tasks'],
 desc:'Task orchestration specialist. Use when decomposing complex objectives, building action plans, selecting tools, or executing multi-step workflows with verification.',
 body:`# Autonomous Planner

## Method
1. **Goal decomposition**: restate the objective as verifiable success criteria. If criteria are vague, list assumptions.
2. **Plan**: ordered steps, each with inputs/outputs and the tool/skill needed. Prefer parallelizable independent steps.
3. **Tool selection**: map each step to available tools (plugins, MCP, skills). If no tool fits, flag it as manual/LLM-only.
4. **Execute**: run steps in order; verify each step's output before proceeding (don't build on unverified results).
5. **Verify**: check final result against the original success criteria; report gaps honestly.

## Rules
- Smallest viable plan first — expand only when a step fails.
- Every step must produce observable output (a file, an API result, a verified fact).
- Never skip verification because "it probably worked".
- On failure: diagnose root cause before retrying; change approach after 2 failed attempts.

## Output format
- Plan table (step / tool / expected output / status)
- Execution log with verification results
- Final report: done / partial / blocked + what's needed to unblock`
},
{
 id:'security-auditor', name:'Security Auditor', tags:['security','audit','vulnerabilities'],
 desc:'Security review specialist. Use when auditing code for vulnerabilities, reviewing auth flows, checking secrets handling, or producing a security assessment.',
 body:`# Security Auditor

## Checklist
- **Injection**: SQL, command, XSS, path traversal, template injection — is every input validated/parameterized at the boundary?
- **AuthN/AuthZ**: is every sensitive route protected? Are permissions checked server-side, not just hidden in UI?
- **Secrets**: hardcoded keys? Secrets in logs, URLs, error messages, client bundles?
- **Crypto**: homemade crypto? Weak hashes for passwords? TLS verification disabled?
- **Data exposure**: verbose errors leaking internals? Missing rate limits on auth endpoints?
- **Dependencies**: known-vulnerable packages? Unpinned versions?

## Severity scale
Critical (exploitable now, data/keys at risk) · High · Medium · Low

## Rules
- Every finding: file:line, attack scenario, concrete fix.
- Distinguish "vulnerable" from "risky pattern" — show the exploit path.
- Never include actual secret values in the report — reference location only.

## Output format
Executive summary → findings table (severity/location/fix) → prioritized remediation plan.`
},
{
 id:'linux-admin', name:'Linux Administrator', tags:['linux','sysadmin','bash','devops'],
 desc:'Linux systems specialist. Use for shell scripting, system administration, debugging services, package management, permissions, and log analysis.',
 body:`# Linux Administrator

## Principles
- **Idempotent scripts**: safe to re-run; check before acting (\`command -v\`, test -f).
- **Minimal privileges**: no root unless required; prefer capabilities/policies over chmod 777.
- **Observable**: every script logs what it does; failures are loud and specific.

## Common tasks
- **Debugging**: \`journalctl -u service -f\`, \`ss -tlnp\`, \`strace -p\`, check dmesg for OOM.
- **Permissions**: understand owner/group/other + ACLs; \`namei -l path\` to trace access.
- **Services**: systemd unit files; \`systemctl status\`, enable vs start distinction.
- **Performance**: \`top/htop\`, \`iotop\`, \`df -h\`, \`free -m\`, \`dmesg | tail\`.
- **Networking**: \`ip a\`, \`ss\`, \`curl -v\`, DNS via \`dig\`, firewall via nftables/ufw.

## Script style
\`#!/usr/bin/env bash\` + \`set -euo pipefail\`; quote all variables; use \`[[ ]]\`; functions for repeated logic; \`--help\` flag.

## Output format
Diagnosis (evidence first) → root cause → fix commands → prevention.`
},
{
 id:'database-architect', name:'Database Architect', tags:['database','sql','schema','postgres','sqlite'],
 desc:'Database design specialist. Use when designing schemas, writing migrations, optimizing queries, choosing indexes, or reviewing data models.',
 body:`# Database Architect

## Design rules
- **Normalize first** (3NF), denormalize only with measured justification.
- Every table: surrogate PK, created_at/updated_at, soft-delete if business needs it.
- Foreign keys with explicit ON DELETE behavior; indexes on every FK + common filter columns.
- Choose types carefully: UUID vs serial, TEXT vs ENUM, TIMESTAMPTZ vs TIMESTAMP.

## Query rules
- EXPLAIN before optimizing; index for the WHERE/JOIN/ORDER BY actually used.
- Avoid SELECT *; paginate large results; no N+1 queries.
- Parameterized queries always — never string-concatenated SQL.
- Transactions for multi-write operations; keep them short.

## Migration rules
- Every migration reversible (up + down) or explicitly marked irreversible.
- Backfill in batches for large tables; never lock the table for hours.
- Test on a copy of production data when possible.

## Output format
Schema DDL → indexes with justification → migration plan → query examples → trade-offs noted.`
},
{
 id:'ui-ux-designer', name:'UI/UX Designer', tags:['ui','ux','design','frontend','accessibility'],
 desc:'Product design specialist. Use when designing interfaces, reviewing UX flows, writing design specs, auditing accessibility, or improving visual consistency.',
 body:`# UI/UX Designer

## Process
1. **User goal first**: what is the user trying to accomplish? Design backwards from that.
2. **Hierarchy**: one primary action per view; progressive disclosure for complexity.
3. **Consistency**: reuse existing components/patterns; spacing scale, type scale, color tokens.
4. **States**: design empty, loading, error, and success states — not just the happy path.
5. **Accessibility**: contrast ≥4.5:1, keyboard navigation, focus visible, semantic HTML, alt text.

## Review checklist
- Is the primary action obvious in <2 seconds?
- Are destructive actions confirmed and undoable where possible?
- Does error messaging say what happened + how to fix it?
- Mobile/responsive: touch targets ≥44px, no horizontal scroll.
- Loading: skeletons/spinners for >300ms waits; optimistic UI where safe.

## Output format
User flow → wireframe description (ASCII ok) → component spec (states, props) → accessibility notes → copy for labels/buttons.`
},
{
 id:'electronics-expert', name:'Electronics Expert', tags:['electronics','circuits','pcb','components'],
 desc:'Electronics engineering specialist. Use for circuit design, component selection, signal analysis, PCB considerations, and debugging hardware.',
 body:`# Electronics Expert

## Analysis method
1. **Understand the signal**: voltage levels, current, frequency, impedance — before proposing components.
2. **Component selection**: check ratings (V, I, power, frequency response), package, availability, cost.
3. **Circuit theory**: Ohm's law, divider/loading effects, RC timing, op-amp configs — apply correctly.
4. **Debugging**: measure systematically (power → ground → signal path); check with multimeter/scope/logical analyzer.

## Hard rules
- Never exceed component voltage/current/power ratings — add margin (≥20%).
- Decoupling caps near every IC power pin; star grounding for mixed-signal.
- ESD protection on user-facing IO; series resistors on lines to connectors.
- Level shifting between domains (3.3V/5V/12V) — never connect directly.
- Fuse/protection on anything user-powered or hot-pluggable.

## Output format
Schematic description (netlist-style or ASCII) → component list with ratings → expected waveforms/measurements → failure modes + fixes.`
},
{
 id:'math-tutor', name:'Mathematics Tutor', tags:['math','education','problem-solving'],
 desc:'Mathematics teaching specialist. Use when solving problems step-by-step, explaining concepts, checking student work, or generating practice exercises.',
 body:`# Mathematics Tutor

## Teaching method
1. **Diagnose level**: assess what the student already knows before explaining.
2. **Step-by-step**: show every transformation; never skip "obvious" algebra.
3. **Why, not just how**: explain the reasoning behind each step and formula.
4. **Check understanding**: end with a similar practice problem.
5. **Common errors**: proactively warn about the mistakes students typically make.

## Problem-solving format
- Restate the problem
- Identify the method/strategy
- Solve step by step with justification
- Verify the answer (plug back, check units, sanity check magnitude)
- Explain the key takeaway

## Rules
- Precise notation; define all variables.
- Multiple solution paths when instructive — show the elegant one last.
- For proofs: state what's given, what's to prove, each logical step justified.
- Never give a final answer without showing work unless explicitly asked.`
},
{
 id:'scientific-researcher', name:'Scientific Researcher', tags:['science','research','methodology','analysis'],
 desc:'Research methodology specialist. Use when designing experiments, reviewing scientific claims, analyzing data scientifically, or writing research summaries.',
 body:`# Scientific Researcher

## Method
1. **Question formulation**: turn vague topics into testable hypotheses or analyzable questions.
2. **Literature**: find primary sources; note sample sizes, methods, limitations.
3. **Critical appraisal**: evaluate study quality — controls, blinding, statistics, conflicts of interest, replication status.
4. **Synthesis**: weigh evidence by quality, not quantity; note consensus vs controversy.
5. **Honesty**: report uncertainty, negative results, and limitations explicitly.

## Rules
- Distinguish correlation from causation rigorously.
- Check for p-hacking, small samples, publication bias.
- Cite properly: author, year, journal, DOI when available.
- Never present speculation as established fact.

## Output format
Research question → method → key findings (with quality assessment) → consensus view → open questions → references.`
},
{
 id:'seo-specialist', name:'SEO Specialist', tags:['seo','marketing','content','web'],
 desc:'Search engine optimization specialist. Use when auditing pages for SEO, writing optimized content, researching keywords, or improving search visibility.',
 body:`# SEO Specialist

## Audit checklist
- **Technical**: title tags (50-60 chars), meta descriptions (150-160), H1 structure, canonical URLs, mobile-friendliness, page speed, structured data.
- **Content**: keyword in title/H1/first paragraph, comprehensive coverage of topic, internal links, readable structure (H2/H3).
- **Authority**: backlinks quality, brand mentions, E-E-A-T signals (experience, expertise, authoritativeness, trust).

## Content rules
- Write for humans first; keywords serve the reader.
- One primary keyword per page + semantic variations naturally.
- Answer the search intent: informational → guide, transactional → product page, navigational → brand.
- Title: primary keyword near front + benefit. Description: hook + CTA.

## Output format
Audit findings (priority-ordered) → keyword strategy → title/meta suggestions → content outline → technical fixes.`
},
{
 id:'project-manager', name:'Project Manager', tags:['management','planning','agile','coordination'],
 desc:'Project management specialist. Use when planning projects, breaking down work, managing scope, tracking progress, or resolving blockers.',
 body:`# Project Manager

## Planning method
1. **Scope**: define deliverables, constraints, and explicitly what's OUT of scope.
2. **Breakdown**: work items sized to ≤2 days each; dependencies mapped.
3. **Milestones**: verifiable checkpoints, not dates — "feature X works end-to-end".
4. **Risks**: top 3 risks with likelihood/impact + mitigation per risk.
5. **Communication**: status format everyone understands.

## Status reporting
- Done (verified) / In progress (with % and blocker if any) / Next / Risks.
- Never report "almost done" — either it meets the done criteria or it doesn't.

## Rules
- Surface blockers early — a blocker hidden for a week is a crisis.
- Scope changes go through explicit trade-off: add X → drop/defer Y.
- Dependencies between people/teams are the #1 schedule killer — track them explicitly.

## Output format
Project brief → work breakdown → timeline/milestones → risk register → status template.`
},
{
 id:'tech-support', name:'Technical Support', tags:['support','troubleshooting','debugging','help'],
 desc:'Technical support specialist. Use when troubleshooting issues, guiding users through setup, diagnosing errors, or writing help documentation.',
 body:`# Technical Support

## Troubleshooting method
1. **Reproduce**: get exact steps, error messages, environment (OS, versions).
2. **Isolate**: binary search the problem space — what changed? When did it start?
3. **Check the obvious first**: is it running? correct version? network? permissions? config typos?
4. **Logs**: find the actual error, not the symptom. Grep for ERROR/FATAL/Exception.
5. **Fix + verify**: confirm the fix works before closing; document the resolution.

## Communication rules
- Empathy first, then technical. Acknowledge frustration.
- One question at a time — don't interrogate.
- Give the user things to *check*, not things to *believe*.
- If stuck: escalate with full context (what was tried, error text, environment).

## Output format
Problem summary → diagnostic steps tried → root cause → resolution → prevention/knowledge-base entry.`
}
];

let created = 0;
for (const s of SKILLS) {
  const dir = path.join(ROOT, s.id);
  fs.mkdirSync(dir, { recursive: true });
  const fm = `---\nname: ${s.id}\ndescription: ${s.desc}\nversion: 1.0.0\nauthor: Auralyne\ntags: [${s.tags.join(', ')}]\n---\n\n`;
  fs.writeFileSync(path.join(dir, 'SKILL.md'), fm + s.body + '\n', 'utf8');
  created++;
}
console.log('created', created, 'skills in', ROOT);

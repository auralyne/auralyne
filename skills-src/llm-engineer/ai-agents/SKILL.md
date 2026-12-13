---
name: AI Agents
description: Build LLM agents: tool use, planning loops, memory, multi-agent patterns and reliability engineering.
version: 1.0.0
author: Auralyne
tags: []
---

# AI Agents

## Purpose
LLMs that act — plan, call tools, observe, iterate. Agents fail differently
than chatbots; engineer for reliability, not demos.

## Agent anatomy

```
Goal → Planner (LLM) → Tool calls → Observation → Re-plan → ... → Answer
         ↓                                    ↑
      Memory (short-term context + long-term store)
```

## Tool design — the highest-leverage work

Tool descriptions ARE prompts. Write them like API docs:

```python
{
  "name": "search_skills",
  "description": "Search the skill catalog by keyword. Returns skill IDs, "
                 "names, and descriptions. Use BEFORE recommending skills.",
  "parameters": {
    "query": {"type": "string", "description": "Keywords to search"},
    "limit": {"type": "integer", "description": "Max results (default 5)"}
  }
}
```

Rules:
- Narrow tools > swiss-army tools (one job per tool).
- Return structured, minimal data — don't dump whole documents.
- Tool errors return actionable messages the LLM can recover from.
- Deterministic tools for anything that must be exact (calculations, DB).

## Planning & control

- **Max step limit**: agents loop forever without one (5-15 typical).
- **Budget limits**: token/cost/time caps per task.
- **Escalation**: agent says "I can't do this reliably" → human takeover.
- **Idempotent tools**: retries must not duplicate side effects.

## Memory patterns

- **Short-term**: conversation context (summarize/compact when long).
- **Long-term**: vector store of past interactions, user prefs, learned facts.
- **Episodic**: store task outcomes for future reference.

## Multi-agent patterns (use sparingly)

- **Supervisor**: orchestrator delegates to specialists — good for complex tasks.
- **Pipeline**: sequential stages (researcher → writer → editor).
- **Debate/ensemble**: multiple agents answer, judge picks — costly, for
  high-stakes only.

Caution: multi-agent systems multiply failure modes and cost. A well-prompted
single agent with good tools beats a fragile agent society most of the time.

## Reliability engineering

- Every tool call logged: args, result, latency, errors.
- Replay capability: re-run agent on same input for debugging.
- Trajectory evaluation: was the PATH to the answer reasonable, not just
  the final answer?
- Chaos testing: tools that fail/hang/return garbage — agent must cope.

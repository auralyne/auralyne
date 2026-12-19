---
name: REA — Reverse Engineer Anything
description: Operate the `rea` MCP connector correctly — prerequisites (Node.js version, optional Hopper/Ghidra/IDA), tool discovery flow, vision-model requirements for screenshot/UI tools, local vs cloud engines, and failure recovery.
version: 1.0.0
author: Auralyne
tags: [rea, reverse-engineering, mcp, security, binary-analysis]
---

# REA — Reverse Engineer Anything

The `rea` MCP connector runs the REA toolkit (`rea-agents` npm package,
stdio server spawned via `npx`). It lets you inspect apps, games, native
binaries, .NET assemblies, Electron/JS bundles, packet captures and
websites **without their source code**, and report findings with the
evidence behind each conclusion.

Only analyze software the user owns or is authorized to inspect.

## Golden rules

1. **Discover before you call.** REA exposes hundreds of tools — never
   guess a tool name. Use `search_mcp` (connector `rea`) to find the
   right tool, `describe_mcp` to get its exact schema, then `call_mcp_tool`.
2. **Evidence over claims.** REA returns evidence ids/locations. Quote
   them; say "I could not determine X" when the evidence is missing.
3. **Vision gate.** Screenshot and UI-analysis tools
   (`capture_web_screenshot`, `compare_web_screenshots`, app/screen
   captures, scenario captures) return **images the model must see**.
   They only work with a **vision-capable model** — a local GGUF with
   mmproj, or a cloud/API model whose `vision` capability is supported.
   On a text-only model those tools fail or return unusable output:
   tell the user to switch to a vision model instead of retrying.
   All non-image tools (binary, strings, imports, decompile, pcap,
   javascript bundle analysis…) work on **any** model, local or cloud.
4. **Local vs cloud.** The connector is engine-agnostic: it works the
   same on llama.cpp (local) and API providers (cloud BYOK). The only
   difference is capabilities — vision tools need a vision model on
   whichever engine is active.

## Prerequisites & errors

- **Node.js is required** (the server runs through `npx`). Supported:
  Node `22.x >=22.23.4`, `24.x >=24.22.1`, `26.12.1+`. An older Node makes
  the connector fail at startup with a message like
  `REA requires Node.js 22.x … this process runs Node.js …`.
  **Tell the user to install/upgrade Node.js** — do not retry blindly.
- **Optional native backends** for deep binary work: Hopper, Ghidra,
  IDA or Kuna. Without one, REA still covers strings, headers, imports,
  resources, JS bundles, web captures and many formats — it reports
  reduced coverage instead of failing.
- **Connector won't start at all**: run diagnostics —
  `npx rea-agents@latest doctor` in a terminal (or `mcp-doctor`), and
  check that `node --version` is supported. First `npx` run downloads
  the package, so the first tool call can take 30–60 s.
- **Tool call fails**: read the error — REA errors name the missing
  prerequisite (Node, backend, file format). Relay the actionable part
  to the user; do not loop on the same failing call.

## Workflow

1. `search_mcp` connector `rea` for the target kind (e.g. "inspect pe
   imports", "analyze javascript bundle", "packet capture").
2. `describe_mcp` the chosen tool — respect required args and size
   limits (large artifacts: ask for regions/formats, not full dumps).
3. `call_mcp_tool` with connector `rea`. Keep evidence ids for the
   final answer.
4. For multi-step investigations prefer REA's session/compare tools
   (`sessionToolBindings` family) over repeating one-shot calls.

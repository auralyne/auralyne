---
name: REA — Reverse Engineer Anything
description: Operate the `rea` MCP connector correctly — auto-provisioned runtime, optional Hopper/Ghidra/IDA backends, tool discovery flow, vision-model requirements for screenshot/UI tools, local vs cloud engines, and failure recovery.
version: 1.1.0
author: Auralyne
tags: [rea, reverse-engineering, mcp, security, binary-analysis]
---

# REA — Reverse Engineer Anything

The `rea` MCP connector runs the REA toolkit (`rea-agents` npm package,
stdio server). It lets you inspect and **recreate any app** — native
binaries, games, JS/Electron apps, .NET assemblies, Android apps,
websites, packet captures and recorded scenarios **without their source
code** — including screenshots and UI captures, and report findings
with the evidence behind each conclusion. Typical goal: understand how
an app works, then rebuild its behavior (a feature, a protocol, a whole
screen) in code the user owns.

Only analyze software the user owns or is authorized to inspect.

## Runtime — nothing to install

Auralyne provisions the runtime itself on first use: a standalone
Node.js and the `rea-agents` package are downloaded once into the app's
tools directory (~400 MB, one-time, automatic). **The user does NOT need
Node.js, npm, Python or any runtime installed.**

- First connector start right after installing the pack reports that
  provisioning is running in the background — this is normal. REA tools
  appear in `search_mcp` once it completes (usually a few minutes).
- If `search_mcp` finds no `rea` tools yet, tell the user the runtime is
  still downloading and to retry in a few minutes — do not retry in a
  tight loop.
- A compatible user-installed Node.js is reused when present; an
  incompatible one is ignored in favor of the bundled runtime.

## Golden rules

1. **Discover before you call.** REA exposes hundreds of tools — never
   guess a tool name. Use `search_mcp` (connector `rea`) to find the
   right tool, `describe_mcp` to get its exact schema, then `call_mcp_tool`.
2. **Evidence over claims.** REA returns evidence ids/locations. Quote
   them; say "I could not determine X" when the evidence is missing.
3. **Vision gate.** Screenshot and UI-analysis tools
   (`capture_web_screenshot`, `capture_adb_screen`,
   `capture_browser_scenario`, `capture_electron_scenario`,
   `capture_native_ui_scenario`, `compare_web_screenshots`, app/screen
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

- **Optional native backends** for deep binary work: Hopper, Ghidra,
  IDA or Kuna. Without one, REA still covers strings, headers, imports,
  resources, JS bundles, web captures and many formats — it reports
  reduced coverage instead of failing.
- **Connector won't start / no tools listed**: provisioning may have
  failed (network, disk space) or is still running. Check the app logs
  for `[MCP/REA]` lines — they name the failing step (Node download,
  package download, npm install). Ask the user to check their connection
  and free disk space, then toggle the connector off/on in Settings →
  MCP connectors to retry.
- **Tool call fails**: read the error — REA errors name the missing
  prerequisite (backend, file format, artifact size). Relay the
  actionable part to the user; do not loop on the same failing call.

## Workflow

1. `search_mcp` connector `rea` for the target kind (e.g. "inspect pe
   imports", "analyze javascript bundle", "packet capture").
2. `describe_mcp` the chosen tool — respect required args and size
   limits (large artifacts: ask for regions/formats, not full dumps).
3. `call_mcp_tool` with connector `rea`. Keep evidence ids for the
   final answer.
4. For multi-step investigations prefer REA's session/compare tools
   (`sessionToolBindings` family) over repeating one-shot calls.

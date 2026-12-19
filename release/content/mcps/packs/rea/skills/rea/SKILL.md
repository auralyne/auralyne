---
name: REA — Reverse Engineer Anything
description: Operate the `rea` MCP connector correctly — auto-provisioned runtime, optional Hopper/Ghidra/IDA backends, tool discovery flow, vision-model requirements for screenshot/UI tools, local vs cloud engines, and failure recovery.
version: 1.3.0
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
Node.js, the `rea-agents` package, a 64-bit JDK 25+ and Ghidra 12.x
are downloaded once into the app's tools directory (**~1.1 GB total,
one-time, automatic**). **The user does NOT need Node.js, Java, Python
or any runtime installed.**

- First connector start right after installing the pack reports that
  provisioning is running in the background — this is normal. REA tools
  appear in `search_mcp` once it completes (the JDK+Ghidra step adds a
  few more minutes — deep binary tools stay unavailable until then).
- If `search_mcp` finds no `rea` tools yet, tell the user the runtime is
  still downloading and to retry in a few minutes — do not retry in a
  tight loop.
- A compatible user-installed Node.js or JDK is reused when present;
  incompatible ones are ignored in favor of the bundled runtimes.

## Tool discovery — hot/cold catalog (IMPORTANT)

The REA server advertises only **5 meta-tools**, not the ~285 real
ones — this is intentional (hot/cold catalog profile):

- `open_binary` — open a binary/artifact for session analysis
- `binary_session` — session status/control
- `close_binary` — close the session
- `get_evidence_bundle` — export collected evidence
- `discover_tools` — **the entry point to everything else**

Workflow:

1. `call_mcp_tool` connector `rea`, tool `discover_tools`, arguments
   `{"query": "<what you need>"}` (e.g. `"pe imports"`, `"javascript
   bundle"`, `"screenshot"`) or `{"names": ["inspect_pe_imports"]}`
   when you already know the tool name (max 20 per call).
2. `discover_tools` returns matching tools **with their input schemas**
   — read the schema there, no separate describe needed.
3. `call_mcp_tool` the loaded tool by name — Auralyne refreshes the
   session tool list automatically when needed.
4. If a call reports the tool "not found", call `discover_tools` with
   its exact name first, then retry.

## Golden rules

1. **Discover before you call.** The server advertises only 5
   meta-tools — `discover_tools` is how you reach the ~285 real ones.
   Query it (`{"query": "..."}` or `{"names": [...]}`), read the
   returned schemas, then `call_mcp_tool`. Never guess a tool name or
   its arguments — wrong args waste calls and can fill the context.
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

## Capability matrix — Windows, no native backend

Verified against rea-agents 7.1.0 on win32/x64. Use this to pick tools
that actually run on this host instead of guessing:

- **Works without any backend** (direct `path` argument):
  `open_binary`/`identify_file` (sha256, format, arch),
  `inspect_binary_hardening`, `inspect_pe_imports`, other `inspect_pe_*`,
  `analyze_javascript_application` (directory or `.asar` — NOT a single
  `.js` file), `inspect_desktop_application`, .NET assembly tools,
  web/bundle analysis, pcap tools, `capture_adb_screen` (needs a device).
- **Needs Ghidra / IDA / Hopper / Kuna** (`provider_unavailable` error):
  `list_strings`, `search_strings`, `list_procedures`, `decompile_*`,
  `xrefs` and other session tools that operate on an opened document.
  Workflow is `open_binary` first, then session tools with `document`
  args — but they still need a backend to actually analyze.
- **Linux-only provider**: `inspect_binary_layout` uses the pwntools
  ELF profile — it errors on Windows. Use the `inspect_pe_*` family for
  PE files instead.
- **Screenshots are not plain URL captures**: `capture_web_screenshot`
  requires `cdp_endpoint` + `target_id` (attach to a running browser
  via Chrome DevTools Protocol, loopback only). `capture_native_ui_
  scenario` requires `pid` + `window_id` + `steps`. `capture_browser_
  scenario` takes `browser` + `start_url` + `actions`.

## Prerequisites & errors

- **Native backends** for deep binary work: Ghidra (auto-provisioned),
  or Hopper/IDA/Kuna (manual). Without one, REA still covers the tools
  listed above — it reports reduced coverage instead of failing.
- **Ghidra is auto-provisioned** (JDK + Ghidra 12.x, ~640 MB) — strings,
  decompile, procedures and xrefs work once backend provisioning
  finishes. While it runs, those tools still report
  `provider_unavailable`: tell the user backends are still downloading
  and retry later, or proceed with the backend-free tools below.
- **IDA is NOT auto-installed** (commercial license). If the user has
  IDA + its MCP server, they can set `REA_IDA_MCP_CONFIG` themselves —
  the variable passes through to the REA process. Hopper/Kuna likewise
  stay manual.
- **`provider_unavailable` persists after backends are ready**: check
  whether JDK/Ghidra provisioning failed in the app logs (`[MCP/REA]`
  lines name the failing download). Ask the user to check their
  connection and disk space, then toggle the connector off/on to retry.
- **You cannot download or install backends yourself** (shell downloads
  are typically blocked by the app's security policy) — rely on the
  auto-provisioned Ghidra or ask the user to install IDA/Hopper manually.
- **Goal is "recreate this app" but deep analysis is unavailable**:
  gather everything the backend-free tools return (format, imports,
  hardening, resources, JS/.NET structure when applicable), then
  rebuild the behavior from that evidence plus the user's description.
  Say clearly which parts are evidence-backed vs inferred.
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

1. `call_mcp_tool` connector `rea`, tool `discover_tools`, with
   `{"query": "<target kind>"}` — e.g. `"pe imports"`, `"javascript
   bundle"`, `"screenshot"`, `"native ui"`. Paginate with `offset`/
   `limit` (max 20) or load exact names via `{"names": [...]}`.
2. Read the returned `input_schema` — respect required args and size
   limits (large artifacts: ask for regions/formats, not full dumps).
3. `call_mcp_tool` the loaded tool. Keep evidence ids for the final
   answer.
4. For multi-step investigations prefer REA's session tools
   (`open_binary` → session tools → `close_binary`) over repeating
   one-shot calls.
5. **Session tools: omit `document`.** After `open_binary`, call
   `list_strings`, `list_procedures`, `search_strings`, `decompile_*`
   etc. WITHOUT a `document` argument — the open program is implied.
   Passing `document: "calc.exe"` fails ("Unknown Ghidra Program
   identity"); the accepted identity is the internal
   `target-<sha>.exe` name — get it from `list_documents` only if you
   truly need to address a specific open document.

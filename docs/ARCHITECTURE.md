# Auralyne Architecture

This document describes the architecture as it exists in the current codebase. It is the source of truth for contributors — when code and docs disagree, the code wins and this file should be updated.

## Overview

Auralyne is a local-first desktop AI environment built with:

- **Frontend**: Vanilla JavaScript + Vite, talking to the backend exclusively through Tauri IPC commands (`src/backend/TauriClient.js`, `src/ui/`, `src/app/`, `src/services/`). There is no React layer.
- **Backend**: Rust + Tauri 1.x (`src-tauri/`), SQLite for persistence, managed subprocesses for inference.
- **Inference**: llama.cpp `llama-server` spawned as a child process, driven over its HTTP API on localhost.
- **Extensions**: MCP connectors, skills, plugins, and the Auralyne Flow desktop agent (Windows-only today).

```
┌────────────────────────────────────────────────────────────┐
│ Frontend (Vanilla JS / Vite)                                │
│   src/app · src/ui · src/services · src/backend/TauriClient│
└──────────────────────────┬─────────────────────────────────┘
                           │ Tauri commands (src-tauri/src/commands/*)
┌──────────────────────────▼─────────────────────────────────┐
│ Rust backend                                                │
│   core/        conversation engine, executor, database,     │
│                capabilities/discovery, tool filtering       │
│   gpu/         hardware detection, fit engine, allocation   │
│   runtime/     managed llama.cpp runtime (download/         │
│                activate/smoke-test), hardware probes        │
│   models/      GGUF metadata, draft models, verifier        │
│   providers/   BYOK remote providers (OpenAI/Anthropic/     │
│                Gemini), catalog                              │
│   marketplace/ model catalog, downloads, quantization utils │
│   mcp/ skills/ permissions/ file_safety/ edit_engine/       │
│   taskflow/ context_budget/ conversation_cycles/ vision/    │
│   freefall/    Auralyne Flow desktop agent (Windows)        │
│   telemetry/   strictly opt-in anonymous usage stats        │
└───────┬──────────────────────────────┬─────────────────────┘
        │ spawn + HTTP                 │ HTTP (BYOK providers)
┌───────▼────────┐            ┌────────▼─────────┐
│ llama-server   │            │ Remote APIs      │
│ (llama.cpp)    │            │ (user-provided)  │
└────────────────┘            └──────────────────┘
```

## Local inference path

### Runtime management (`src-tauri/src/runtime/`)

Auralyne does not ship llama.cpp binaries. Instead it manages "runtimes":

- `runtime/assets.rs` classifies downloadable assets (`llama-b*-bin-win-rocm-X.Y-x64.zip` style names) into backend + platform + version.
- `runtime/hardware.rs` probes real hardware and produces `backend_preferences()` — e.g. `[rocm, vulkan, cpu]` only when a host ROCm install is actually present (`has_rocm_runtime()`).
- `runtime/download.rs` / `install.rs` fetch and unpack runtime zips into `data/runtime/`.
- `runtime/activate.rs` keeps a single `active/` slot: pending activation → smoke test per backend → health gate (`ensure_active_healthy`). A runtime that fails its smoke test is not activated.
- `runtime/mod.rs` runs startup checks: pending activation, health gate, `check_for_update`.
- Custom runtimes: `AURALYNE_LLAMA_PATH` env var or `<data>/runtime/custom-path.txt` point at a user-supplied llama.cpp build.

### Model fit engine (`src-tauri/src/gpu/fit.rs`)

Before spawning, `FitComputation` decides how the model fits the machine:

- Inputs: model weights (incl. multi-shard GGUF), mmproj projector, draft/speculative model, KV cache, compute buffers, free VRAM, free RAM, backend capabilities.
- It evaluates GPU offload (`--n-gpu-layers`), context size, KV cache type (including a q4_0 downshift evaluated against *effective* KV size in all phases), MoE host-expert offload (`--n-cpu-moe`, LRU GPU expert cache, RAM host tier clamped to 1–4 GiB and gated on ≥6 GiB free RAM), and per-context overhead.
- Output: spawn args + warnings consumed by `core/client/monitored.rs`.

### Spawn path (`src-tauri/src/core/client/monitored.rs`)

`monitored.rs` is the single place local inference is launched:

1. Selects runtime per the fit plan's backend preferences.
2. Adopts an in-flight spawn for the same model instead of restarting (`loading_target`).
3. Computes the managed fit plan and derives llama-server args: `--ctx-size` (Auto = 0 explores 12k–128k; pinned `default_context_size` acts as ceiling), `--device`, KV cache types, flash attention, threads, batch sizes, speculative decoding (`--spec-type draft-mtp` when the GGUF has `nextn_predict_layers`, or an external draft model).
4. Readiness deadline scales with model bytes (~80 MiB/s, 2–15 min). On KV-cache OOM it retries once at half context.
5. Diagnostics go to `data/logs/llama-server.log` (spawn args + stderr, 4 MiB rotation) and `data/logs/app.log`.

### Model metadata (`src-tauri/src/models/gguf_meta.rs`)

Parses GGUF headers for architecture, tensor dims (incl. hybrid SSM fields like `ssm_*` / `full_attention_interval`), `nextn_predict_layers` (embedded MTP head), quantization, and whether the arch is supported by llama.cpp (`llama_cpp_supported` whitelist — includes `qwen35`/`qwen35moe` for vision-capable hybrid models). `vision/detector.rs` uses arch prefixes to detect vision capability.

## Data and state

- **SQLite** (`auralyne.db` in the app data dir): conversations, messages, settings, consent records, file-safety history.
- **Models**: `models/<slug>/` — flat GGUF shards plus `licenses/`; draft and mmproj files are recognized via `marketplace/quantization` helpers and hidden from the model picker.
- **Runtime**: `data/runtime/` — `active/` symlink/dir, downloaded zips, `custom-path.txt`.
- **Logs**: `data/logs/llama-server.log`, `data/logs/app.log` (rotated at 4 MiB).

## Providers

Two engines stay strictly separate:

- **Local**: llama.cpp subprocess (above).
- **Remote (BYOK)**: `providers/` implements OpenAI-compatible, Anthropic and Gemini protocols with capability metadata (vision, tools, thinking, context length). API keys are stored via the OS credential store (`credentials.rs`/`secrets.rs`: Windows Credential Manager, macOS Keychain, Secret Service on Linux, encrypted-file fallback) and never exposed to the frontend.

## Agent, tools and safety

- `core/executor*` + `core/toolkit` + `builtin_tools` drive tool calls; `tool_filter`/`tool_prefs` control which tools the model sees.
- `mcp/` connects external MCP servers; `skills/` (incl. `skills/builtin/*`) provide packaged capabilities; `plugins/` extend the app.
- `permissions/` implements ask / standard / bypass modes with per-conversation, per-workspace and global grants.
- `file_safety/` + `edit_engine/` centralize file modification: path validation, workspace confinement, atomic writes, backups, recoverable trash, undo/compare, external-modification detection.
- `taskflow/`, `context_budget/`, `conversation_cycles/`, `conversation_summary.rs` manage multi-step plans, context compaction and long-running loops.
- `vision/` handles image inputs and mmproj lifecycle.

## Auralyne Flow (`freefall/`)

Desktop automation agent (screen observation + mouse/keyboard actions). The agent core and Python "brain" are vendored under `src-tauri/vendor/freefall/` (MIT, derived from the Free Fall project). Currently **Windows-only** (`cfg(windows)`); other platforms get stub commands. Provisioning prefers the bundled wheel (`brain/dist/*.whl`) over a source build.

## Telemetry (`telemetry.rs`)

Strictly opt-in, per-category consent stored in `telemetry_state`. Sends at most one whitelisted-metric payload per 24h to a Cloudflare Worker; no identifiers, paths, model names or content. Categories and consent schema versioning are documented in the module header and on the public policy page.

## Platform notes

- **Windows**: primary target; Free Fall, credential manager, hidden-console spawning (`core/shell.rs`) are Windows-specific.
- **Linux**: AppImage/deb/rpm builds; Secret Service for keys.
- **macOS**: unsigned `.app` self-update flow, Keychain, Metal runtime path.
- **ARM64**: Windows ARM64 portable zip (no NSIS), Linux/macOS ARM64 CI builds; runtime classifier already handles `macos`/`arm64`/`metal` asset names.

## Key files for contributors

| Concern | Location |
|---|---|
| Tauri command surface | `src-tauri/src/commands/` |
| Generation/send pipeline | `src-tauri/src/commands/message/` |
| llama-server lifecycle | `src-tauri/src/core/client/monitored.rs` |
| Fit/VRAM planning | `src-tauri/src/gpu/fit.rs` |
| Runtime download/activation | `src-tauri/src/runtime/` |
| GGUF arch detection | `src-tauri/src/models/gguf_meta.rs` |
| BYOK providers | `src-tauri/src/providers/` |
| Permissions | `src-tauri/src/permissions/` |
| File edit safety | `src-tauri/src/file_safety/`, `edit_engine/` |
| Frontend↔backend bridge | `src/backend/TauriClient.js` |

## Testing

`cargo test` covers fit planning, GGUF parsing, providers, permissions and more (currently 447 tests). MSVC env is required on Windows — see `AGENTS.md` for the working `env_msvc.bat` setup.

# Auralyne — agent notes

## Release checklist (Windows + Linux + macOS + ARM64)

1. Bump version in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` (+ `Cargo.lock` via `cargo check`).
2. Commit, push `main`, tag `auralyne-release-X.Y.Z`, push tag.
3. Trigger ALL of these workflows (`workflow_dispatch`) — installers are built by GitHub Actions, NOT locally:
   - `.github/workflows/release-windows.yml` → `windows-latest` (x64)
   - `.github/workflows/release-windows-arm.yml` → `windows-11-arm` (ARM64)
   - `.github/workflows/release-linux.yml` → `ubuntu-22.04` (x86_64; must stay on 22.04 for webkit2gtk)
   - `.github/workflows/release-linux-arm.yml` → `ubuntu-22.04-arm` (ARM64)
   - `.github/workflows/release-macos.yml` → `macos-26` (Apple Silicon only; produces `.app`+`.dmg` and the `*.app.zip` self-update payload)
4. Download the `auralyne-windows`, `auralyne-windows-arm64`, `auralyne-linux`, `auralyne-linux-arm64` and `auralyne-macos` artifacts, unzip, create GitHub release for the tag, then upload assets. **The site "Download" buttons and the in-app updater use fixed/predictable asset names — every release MUST include these alias assets:**
   - `Auralyne-Setup.exe` (alias of `Auralyne_X.Y.Z_x64-setup.exe`, from the NSIS bundle)
   - `Auralyne_X.Y.Z_x64_en-US.msi` (MSI bundle, versioned name only)
   - `Auralyne.AppImage`, `auralyne.deb`, `auralyne.rpm` (aliases of the versioned Linux bundles)
   - `auralyne-linux.zip` (the workflow artifact zip)
   - `Auralyne-arm64-portable.zip` (Windows ARM64 portable build — the bundler cannot fetch NSIS/WiX on aarch64, so it ships `Auralyne.exe` zipped; no self-update on ARM64 Windows)
   - `Auralyne-arm64.AppImage`, `auralyne-arm64.deb`, `auralyne-arm64.rpm` (Linux ARM64 aliases)
   - `Auralyne-macOS-arm64.dmg` (alias of the macOS .dmg — this is what the site links)
   - `Auralyne_X.Y.Z_aarch64.app.zip` (macOS self-update payload; MUST contain `Auralyne.app` at zip root — produced by the workflow, upload as-is)
   Versioned names are uploaded alongside for archival.

## Platform notes

- **macOS**: `updater.rs` self-updates by swapping `Auralyne.app` from the `.app.zip` (detached `ditto`/`mv`/`open` script, old bundle kept as `.bak`). Unsigned build → first launch needs right-click → Open. `main.rs` restores native decorations on macOS (config is frameless for Windows). ffmpeg is NOT bundled on macOS — PATH fallback only.
- **ARM64**: `updater.rs` filters release assets by `cfg!(target_arch)` — x64 machines never get arm64 installers and vice versa. The llama.cpp runtime classifier (`runtime/assets.rs`) already handles `macos`/`arm64`/`metal` asset names.
- Cross-checking macOS/ARM code locally is not possible (no SDK) — rely on the CI workflows; `cargo check` on Windows only covers Windows cfg paths.

## Build/test commands

- `cargo check` / `cargo test` need MSVC env. The old BuildTools path is DEAD (2022 BuildTools vcvars is a 39-byte stub). Working setup: `call "C:\Users\Admin\AppData\Local\Temp\env_msvc.bat"` — it points PATH/INCLUDE/LIB at `C:\Program Files\Microsoft Visual Studio\18\Community\VC\Tools\MSVC\14.51.36231` + `Windows Kits\10` (SDK 10.0.26100.0) because `vsdevcmd.bat` itself errors on this machine. See `%TEMP%\cargo_check_ff2.bat` for the pattern.
- Frontend dev server: `npm run dev` (vite :1420); Tauri dev via `dev-tauri.local.bat`.

## Architecture pointers

- Telemetry: `src-tauri/src/telemetry.rs` (consent record `telemetry_state` table, 9 whitelisted categories / schema v3, 24h send gate, `net::is_online` check, ≤8 metrics/request) + `commands/telemetry.rs` (`get/set_telemetry_consent`). Snapshot categories: gpu_vendor, operating_system, backend, model_family, gpu_vram_bucket, system_ram_bucket, app_version (major.minor only), usage_time_bucket (daily focused-window seconds → coarse bucket, accumulated by `spawn_usage_tracker`, reset after each send); `error_category` is event-driven via `logging::log_error_backend` → `telemetry::on_error_logged` (24h dedup/code, 30s spacing, classified buckets only — raw error text never leaves). Consent category `usage_time` maps to Worker metric `usage_time_bucket`. Public policy page: `D:\site auralyne\telemetry.html` (en+fr prerendered via build-i18n.mjs PAGES list); in-app links use `tauriClient.openExternalUrl('https://auralyne.github.io/telemetry.html')`. Frontend: `src/ui/components/TelemetryConsent.js` (first-launch/upgrade dialog, z-index above onboarding) + Privacy section in settings. Consent JSON `cats` map: missing key = OFF, so future schema categories never auto-enable. Frontend is EMBEDDED in the exe at cargo build time — always `npm run build` BEFORE `cargo build` when testing UI changes.
- MCP connectors: meta-tools `search_mcp`/`describe_mcp`/`call_mcp_tool` in `src/mcp/meta.rs`; runtime in `src/mcp/runtime.rs`; connector→skill hints + auto-install in `src/core/executor/actions.rs`.
- Skills: `src/skills.rs` (scan/materialize), `src/skills/tools.rs` (model-facing), `src/skills/catalog.rs` (remote catalog), `src/skills/builtin/*.md` (bundled, incl. `blender-mcp` + sub-skills).
- Chat scroll/spacer logic: `src/app/AuralyneApp.js` (`updateStreamSpacer`, `_smoothWheelScroll`) — spacer is capped at 3 viewports, wheel target is clamped.
- Generation cancellation is PER-CONVERSATION: `AppState.cancel_tokens` maps conv_id → `Arc<TokioMutex<bool>>`, registered by `send_message` (RAII unregister) and flipped by `cancel_generation(conversation_id)`. Never reintroduce a single global flag — a new send used to reset it and revive zombie generations in other chats. Stream events (`message_chunk`, `thinking_chunk`, `tool_call_*`, `taskflow_plan`, `generation_stats`) all carry `conversation_id`; the frontend drops events whose id ≠ `generationConversationId` (`_eventForCurrentGeneration` in `streaming.js`) so a still-unwinding generation can never paint into another chat.
- Free Fall extension: `src-tauri/src/freefall/` (provision/agent/state/commands/overlay/history), vendored MIT crates in `src-tauri/vendor/freefall/`, payload zip on release `ff-ext-0.1.0` (`freefall-extension-X.Y.Z.zip`, catalog entry kind `"extension"`, platform-gated `platforms:["windows"]`). Payload source = `release/content/extensions/freefall/` (extension.json + brain/); repack = zip that dir's CONTENTS (extension.json at zip root), sha256 goes into `release/content/mcps/mcps-catalog.json` AND the live `mcps-catalog.json` asset on release `MCPs`. The brain wheel (`brain/dist/freefall-*-py3-none-any.whl`, built via `uv build --wheel` in brain/) ships inside the payload — provision prefers it over the source tree (no PEP 517 build = fewer subprocesses). Backend is Windows-gated: agent/provision/overlay/state/history + vendored deps are cfg(windows); commands.rs registers cross-platform stubs returning "Free Fall requires Windows"; os_name command hides the sidebar entry off-Windows. Brain = `python -m freefall.cli serve` spawned as the BASE interpreter from `venv/pyvenv.cfg` `home` with `__PYVENV_LAUNCHER__=<venv>/Scripts/python.exe` (provision::brain_python) — NEVER the venv redirector exe, which re-execs a child that pops a console. provider = `openai-compatible:` (local llama-server) or `anthropic:`/`gemini:`; decider `local` (offline). Console silence: `core::shell::output_hidden_console` (CreateProcessW + STARTF_USESHOWWINDOW/SW_HIDE) runs uv with a HIDDEN console so uv's python grandchildren stay silent — use it for any spawn that may create console children; `no_console` (CREATE_NO_WINDOW) alone is NOT enough for grandchildren. Sessions are fully autonomous: `agent.rs` sets `ConfirmPolicy::Approve` and `session.create` sends `confirmations:false` (only honoured with the owner proof — `session.py` requires `self.owner`), so the brain skips per-command asks except quit/close shortcuts, which the client auto-approves. The overlay consent screen is the only gate; Esc×2 / STOP still kills. Manual e2e: provision the venv with `uv pip install <ext>/brain/dist/*.whl` (NEVER bare `brain` — PyPI has an unrelated package), then `freefall-windows.exe --brain ws://127.0.0.1:PORT/v1/session --text "..." --mode dry-run --yes` with `FREEFALL_OWNER_TOKEN`+`FREEFALL_OWNER_BRAIN` set.

## llama.cpp spawn path (perf/diagnostics notes)

- `discover_local_models` (`core/capabilities.rs`) hides draft/mmproj/aux GGUFs via `marketplace::quantization::{is_draft_gguf,is_auxiliary_gguf}` — same rules as repo grouping.
- Readiness deadline in `core/client/monitored.rs` scales with model bytes (~80 MiB/s, 2–15 min). On timeout the child is LEFT RUNNING and `loading_target` lets the next call adopt the in-flight spawn instead of restarting it.
- `llama-server --help`/`--list-devices` probes are cached per binary (path+size+mtime) — do not re-add uncached spawns on the load path.
- Diagnostics: `data/logs/llama-server.log` (next to `auralyne.db`) mirrors spawn args + stderr, rotated at 4 MiB. `data/logs/app.log` (same dir, 4 MiB rotate) is the persistent app log — the release exe is GUI-subsystem so println! goes nowhere; Free Fall forwards brain stdout/stderr lines there as `[FreeFall:brain]`. Session transcripts: `<ext>/runs/s_*.jsonl`.
- Context-size ladder (`settings-config.js` `CONTEXT_TIERS`, shared by the per-model select and the global slider mapped by index): 1024-step up to 24000, 4096-step up to 64000, then 128000/256000/512000/1000000/unlimited. **`context_size = 0` = Auto** (default for fresh installs and migrated 12000 rows): the fit engine explores 12k–128k and picks the largest window that fits VRAM+RAM; a pinned global `default_context_size > 0` acts as the Auto ceiling, and `ctx_size = 0` falls back to model max clamped to the auto range when no fit plan exists. A KV-cache OOM at spawn retries once at half ctx (`monitored.rs`).
- `gpu/fit.rs` FitComputation carries `cpu_bytes_estimate`/`ram_exceeded` (VRAM budget ignores system RAM); frontend warns in `_promptModelFit`.

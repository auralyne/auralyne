# Auralyne — agent notes

## Release checklist (Windows + Linux)

1. Bump version in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` (+ `Cargo.lock` via `cargo check`).
2. Commit, push `main`, tag `auralyne-release-X.Y.Z`, push tag.
3. Trigger `.github/workflows/release-windows.yml` AND `.github/workflows/release-linux.yml` (`workflow_dispatch` on windows-latest / ubuntu-22.04) — installers are built by GitHub Actions, NOT locally. Both read the Google OAuth client from repo Variables `AURALYNE_GOOGLE_CLIENT_ID` / `AURALYNE_GOOGLE_CLIENT_SECRET` (same values as `dev-tauri.local.bat`).
4. Download the `auralyne-windows` and `auralyne-linux` artifacts, unzip, create GitHub release for the tag, then upload assets. **The README "Download" buttons use `releases/latest/download/<fixed-name>` — every release MUST include these unversioned alias assets:**
   - `Auralyne-Setup.exe` (alias of `Auralyne_X.Y.Z_x64-setup.exe`, from the NSIS bundle)
   - `Auralyne_X.Y.Z_x64_en-US.msi` (MSI bundle, versioned name only)
   - `Auralyne.AppImage`, `auralyne.deb`, `auralyne.rpm` (aliases of the versioned Linux bundles)
   - `auralyne-linux.zip` (the workflow artifact zip)
   Versioned names are uploaded alongside for archival.

## Build/test commands

- `cargo check` / `cargo test` need MSVC env: `call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"` first (see `%TEMP%\cargo_check_blender.bat`).
- Frontend dev server: `npm run dev` (vite :1420); Tauri dev via `dev-tauri.local.bat`.

## Architecture pointers

- MCP connectors: meta-tools `search_mcp`/`describe_mcp`/`call_mcp_tool` in `src/mcp/meta.rs`; runtime in `src/mcp/runtime.rs`; connector→skill hints + auto-install in `src/core/executor/actions.rs`.
- Skills: `src/skills.rs` (scan/materialize), `src/skills/tools.rs` (model-facing), `src/skills/catalog.rs` (remote catalog), `src/skills/builtin/*.md` (bundled, incl. `blender-mcp` + sub-skills).
- Chat scroll/spacer logic: `src/app/AuralyneApp.js` (`updateStreamSpacer`, `_smoothWheelScroll`) — spacer is capped at 3 viewports, wheel target is clamped.

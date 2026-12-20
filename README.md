<p align="center">
  <a href="https://github.com/auralyne/auralyne">
    <img alt="Auralyne" src="docs/assets/header.png" height="140" style="max-width:100%;">
  </a>
</p>

<p align="center">
  <b>Auralyne is a local AI workspace for your machine.</b><br>
  Run open-weight models on your own hardware, give the assistant real tools,
  and keep your data yours — no mandatory cloud, no subscription.
</p>

<p align="center">
  <a href="https://github.com/auralyne/auralyne/releases"><img alt="Release" src="https://img.shields.io/github/v/release/auralyne/auralyne?label=release"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg"></a>
  <a href="https://github.com/auralyne/auralyne/actions"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/auralyne/auralyne/ci.yml?label=CI"></a>
  <img alt="Windows" src="https://img.shields.io/badge/platform-Windows%20x64-lightgrey">
  <img alt="Linux" src="https://img.shields.io/badge/platform-Linux%20x86_64-lightgrey">
</p>

<p align="center">
  <img width="100%" alt="Auralyne screenshot" src="docs/assets/screenshot.png" />
</p>

## Get started

Download the latest Auralyne desktop app:

| Platform | Link |
| --- | --- |
| **Windows** | [Download](https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-Setup.exe) |
| **Linux (AppImage)** | [Download](https://github.com/auralyne/auralyne/releases/latest/download/auralyne.AppImage) |
| **Linux (deb)** | [Download](https://github.com/auralyne/auralyne/releases/latest/download/auralyne.deb) |

All releases: [GitHub Releases](https://github.com/auralyne/auralyne/releases)

After installing, launch Auralyne, pick a model from the built-in Marketplace (it downloads and verifies the files automatically), and start chatting. The app manages its own `llama-server` runtime — the right llama.cpp build for your hardware is fetched on first launch, no manual setup required.

## Why local AI

Cloud assistants are convenient, but they come with trade-offs: your prompts, files and conversations live on someone else's servers, usage is metered, and the model is whatever the provider chose to serve that week.

Auralyne takes the opposite approach. Models run on **your** CPU or GPU through llama.cpp, conversations are stored in a local SQLite database, and the app works fully offline once a model is installed. You choose the model, the quantization, the context size — and you can still plug in remote providers or external tools whenever you want to.

**Local AI. Real hardware. Your ideas.**

## Features

### Local inference
- GGUF model execution via llama.cpp, with automatic runtime selection (CPU, CUDA, Vulkan on Windows/Linux)
- Built-in Marketplace to browse, download and verify models, with hardware-aware recommendations based on your GPU and RAM
- Model profiles (Fast / Balanced / Code) and thinking mode for extended reasoning
- Import your own GGUF files — anything llama.cpp supports

### A workspace, not just a chat window
- Workspaces and projects to organize conversations around the folders you work in
- File tools: the agent can read, search, create and edit files in your projects, with backups and version history
- Document attachments with text extraction (PDF, DOCX, ODT, EPUB, PPTX, RTF, EML, SQLite, …)
- Conversation management: search, organization and long-context handling via automatic compaction

### Extensible by design
- **MCP servers** — connect external tools through the Model Context Protocol (GitHub, Google Workspace, Notion, Dropbox, Canva, Figma, Blender, browser automation, and more), with OAuth support for remote connectors
- **Skills** — installable capability packs that teach the agent new workflows
- **Plugins & packs** — extend the app with community packages; the official catalog ships curated, working connectors plus the **REA** reverse-engineering pack (auto-provisions its own runtime)

### Built for real use
- Guided first-run onboarding with live model downloads
- Ambient pixel-art wildlife that reacts to your conversations (7 species, per-species accent themes)
- Granular permission system: the agent asks before running sensitive commands
- Clean, dark, keyboard-friendly interface
- Local-first: no account required, no telemetry

## Extending Auralyne

Auralyne is designed as a platform, not a fixed product:

- **MCP (Model Context Protocol)** gives the model access to external tools and data sources. Connectors are browsable from the built-in catalog and authenticated individually — GitHub, Google Drive/Gmail/Calendar, Notion, Dropbox, Canva, Figma Dev Mode, Blender, browser automation (Puppeteer), persistent memory, and packs such as **REA** for reverse engineering.
- **Skills** are packaged instructions and resources that specialize the agent for a domain (engineering, research, writing, security review…).
- **Plugins** bundle tools and UI extensions distributed as packages.

All three are opt-in: nothing is loaded or sent anywhere unless you install and enable it.

## Tech stack

| Layer | Technology | Role |
| --- | --- | --- |
| Desktop shell | [Tauri](https://tauri.app/) | Native window, system integration, auto-updater |
| Backend | [Rust](https://www.rust-lang.org/) | Commands, SQLite storage, inference orchestration, MCP runtime |
| Frontend | [Vanilla JS](https://developer.mozilla.org/en-US/docs/Web/JavaScript) + [Vite](https://vite.dev/) | UI, state management, services |
| Database | [SQLite](https://www.sqlite.org/) | Conversations, settings, workspace data |
| Inference | [llama.cpp](https://github.com/ggml-org/llama.cpp) | Local GGUF model serving |
| Extensibility | [MCP](https://modelcontextprotocol.io/) · [Skills](https://agentskills.io/) · Plugins | Tools, workflows, ecosystem |
| Theme & motion | [ASCII Animals](https://github.com/Pawan-webdeveloper/Ascii-Animals-extension) by Pawan-webdeveloper (MIT) | Ambient pixel-art wildlife engine, adapted |

The backend/frontend split keeps the UI responsive while Rust handles model processes, file operations and protocol runtimes.

## Privacy & data

- Local models: prompts and files never leave your machine.
- Conversations and settings are stored locally (SQLite in the app data directory).
- Remote model providers and MCP connectors are **optional** — if you configure one, your data goes to that provider under its own policy.
- Catalog sync only downloads public metadata from this repository's releases.
- No telemetry, no analytics, no account.

Full details: [PRIVACY.md](PRIVACY.md)

## Installation & first run

1. **Download** the installer for your platform (table above).
2. **Install** — on Windows run `Auralyne-Setup.exe`; on Linux use the `.deb` (`sudo apt install ./auralyne_*.deb`) or make the AppImage executable (`chmod +x` then run it).
3. **Launch** — on first start Auralyne detects your hardware and offers compatible models.
4. **Pick a model** in the Marketplace; it downloads in the background.
5. **Chat** — create a workspace, attach files, connect MCP servers from Settings if needed.

Requirements: a 64-bit Windows 10/11 or Linux x86_64 machine. Local models need RAM/VRAM proportional to the model size — the app's compatibility engine warns you before you download something your hardware can't run. Integrated GPUs work; discrete GPUs are faster.

## Development

### Prerequisites

- Node.js 18+
- Rust (stable toolchain)
- Tauri CLI (`npm i -g @tauri-apps/cli` or use `npx tauri`)
- Windows: Visual Studio Build Tools with "Desktop development with C++"
- Linux: WebKitGTK dev packages (see platform notes below)

### Run from source

```bash
git clone https://github.com/auralyne/auralyne.git
cd auralyne
npm install
npm run tauri dev
```

`dev` starts the Vite dev server and launches the app with hot reload.

### Build

```bash
npm run tauri build
```

Output: `src-tauri/target/release/bundle/`

Platform notes:
- **Windows**: `npm run tauri` needs the MSVC environment; `scripts/windows/dev-tauri.bat` loads it automatically.
- **Linux**: install `libwebkit2gtk-4.0-dev libwebkit2gtk-4.1-dev libsoup2.4-dev libappindicator3-dev librsvg2-dev patchelf` (Debian/Ubuntu). `cargo check`/`cargo test` in `src-tauri/` works without them.

### Project structure

```
src/               Frontend — app core, UI components, services
src-tauri/         Rust backend — commands, database, inference, MCP runtime
src-tauri/src/     commands/ · core/ · database via commands · runtime/ (llama.cpp) · mcp/ · skills/ · marketplace/ · plugins/ · permissions/ · documents/ · edit_engine/ · file_safety/
sdk/               TypeScript SDK
sdk-python/        Python SDK
catalog/           Marketplace catalog source (models, media, categories)
release/content/   Built catalog payloads shipped to the Marketplace
tools/             Catalog & skills build pipeline
scripts/           Dev tooling (Windows launcher, i18n sync, icons)
internal/          Internal one-off patches and skill sources
assets/            Branding assets
```

### Verify

```bash
npm run build          # frontend production build
cd src-tauri && cargo test   # Rust test suite
```

## Roadmap

Directions the project is exploring — not committed features:

- **Hardware compatibility**: broader GPU/backend coverage and better low-end guidance
- **Models & engines**: more architectures, vision/multimodal models, alternative inference engines
- **Agents**: deeper tool-use loops, planning, and multi-step autonomy
- **Ecosystem**: more MCP connectors, skills and plugins; a possible public plugin registry
- **Reverse engineering**: richer REA-powered workflows (binary analysis, app recreation)
- **Ambient UX**: more wildlife species, themes and interactive behaviors
- **Platforms**: macOS build, ARM64 Linux, package-manager distribution

## Contributing

Contributions are welcome — bug reports, documentation, skills, MCP connectors and code.

1. Open an issue for larger changes first
2. Fork, branch, implement
3. Verify with `npm run build` and `cargo test`
4. Submit a pull request

Code style: match existing conventions; Rust should stay `cargo fmt`/`clippy` clean.

## License

[MIT](LICENSE) — see the license file for details. Every third-party component (Tauri, llama.cpp, the pixel-wildlife engine, fonts, icons, crates and libraries) is credited with its license in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

## Security

Auralyne is local-first, but it executes agent commands and connects to external services — review [SECURITY.md](SECURITY.md) for the security model and how to report vulnerabilities responsibly.

## Support

- **Issues**: [GitHub Issues](https://github.com/auralyne/auralyne/issues)
- **Discussions**: [GitHub Discussions](https://github.com/auralyne/auralyne/discussions)
- **Architecture**: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)

---

**Auralyne** — Local AI. Real hardware. Your ideas.

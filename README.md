<p align="center">
  <a href="https://github.com/auralyne/auralyne">
    <img alt="Auralyne" src="docs/assets/header.png" height="140" style="max-width:100%;">
  </a>
</p>

<p align="center">
  <b>Your own AI, on your own machine.</b><br>
  Auralyne runs powerful open models locally, gives them real tools,
  and even lets one drive your desktop for you — no subscription,
  no account, no cloud required.
</p>

<p align="center">
  <img width="100%" alt="Auralyne screenshot" src="docs/assets/screenshot.png" />
</p>

## Get it

Each link grabs the latest release automatically:

- **[Windows (x64)](https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-Setup.exe)** — classic installer
- **[Windows ARM64](https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-arm64-portable.zip)** — portable zip
- **[Linux](https://github.com/auralyne/auralyne/releases/latest/download/auralyne.AppImage)** — AppImage (`.deb` and `.rpm` on the [releases page](https://github.com/auralyne/auralyne/releases))
- **[Linux ARM64](https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-arm64.AppImage)** — AppImage
- **[macOS (Apple Silicon)](https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-macOS-arm64.dmg)** — disk image

## What it does

- **Sets up models for you.** The Marketplace recommends models and quants that actually fit your GPU and RAM, downloads them, and warns *before* you pick something your machine can't handle. The right llama.cpp runtime for your hardware is fetched automatically and swapped in live — no restarts.
- **Keeps long conversations sharp.** When a chat grows too big for the context window, Auralyne compacts it automatically — a summary carries the important parts forward instead of losing the thread.
- **Works offline.** It detects your connection at startup: internet features hide when you're offline and come back on their own. Local models, files and tools don't care either way.
- **Gets real work done.** Reads, searches, creates and edits files in your projects; attaches PDFs, DOCX, EPUB, PPTX; searches the web; connects GitHub, Notion, Figma, Blender, Dropbox and dozens more through MCP connectors, skills and plugins.
- **Stays on your machine.** Prompts and files never leave your computer with local models. Everything lives on disk, remote providers are opt-in, there's no account or subscription, and telemetry is strictly opt-in per category (off by default).

## And then there's Auralyne Flow

When chatting isn't enough, Auralyne Flow takes the wheel: a desktop agent that watches your screen and carries out real tasks with actual mouse and keyboard input — while you stay in control. It started life as the open-source [Free Fall](https://github.com/walidboulanouar/freefall) project and has been reworked and adapted for Auralyne, with its agent core and Python brain shipped under the same MIT license.

## Try it

Grab an installer above, open Auralyne, pick a model in the Marketplace (it downloads itself), and start chatting.

Curious how it works inside? The architecture notes are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Hacking on it

```bash
git clone https://github.com/auralyne/auralyne.git
cd auralyne
npm install
npm run tauri dev
```

You'll need Node.js 18+, a stable Rust toolchain and the Tauri CLI. `npm run tauri build` produces installers under `src-tauri/target/release/bundle/`. More detail — including Linux WebKitGTK packages — is in the sections below if you want the full story.

<details>
<summary><b>Development details</b></summary>

### Build

```bash
npm run tauri build   # installers land in src-tauri/target/release/bundle/
```

Platform notes:
- **Windows**: run through `tools/windows/dev-tauri.bat` or have the MSVC environment loaded.
- **Linux**: install `libwebkit2gtk-4.0-dev libwebkit2gtk-4.1-dev libsoup2.4-dev libappindicator3-dev librsvg2-dev patchelf` on Debian/Ubuntu. `cargo check`/`cargo test` in `src-tauri/` works without them.

### Verify

```bash
npm run build                    # frontend production build
cd src-tauri && cargo test       # Rust test suite
```

### Project layout

```
src/               Frontend — app core, UI components, services
src-tauri/         Rust backend — commands, database, inference, MCP runtime
tools/             Catalog & skills build pipeline + dev wrappers
sdk/               Client SDKs — sdk/python (PyPI `auralyne`) and sdk/typescript (@auralyne/sdk)
docs/              Documentation site sources

Catalog sources (`catalog/`), generated skill sources (`internal/`) and
release payloads (`release/`) are gitignored — they are built locally and
published as GitHub release assets. See docs/content-releases.md.
```

</details>

## License

[MIT](LICENSE). Auralyne, the Auralyne Flow agent core and its brain are all MIT-licensed; every third-party component is credited in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

## Support

- **Bugs & ideas**: [GitHub Issues](https://github.com/auralyne/auralyne/issues)
- **Chat**: [GitHub Discussions](https://github.com/auralyne/auralyne/discussions)
- **Security**: see [SECURITY.md](SECURITY.md) — please report vulnerabilities responsibly

---

**Auralyne** — your models, your machine, your call.

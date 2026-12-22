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
  <a href="https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-Setup.exe"><kbd>&nbsp;Windows&nbsp;</kbd></a>&nbsp;
  <a href="https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-arm64-portable.zip"><kbd>&nbsp;Windows ARM64&nbsp;</kbd></a>&nbsp;
  <a href="https://github.com/auralyne/auralyne/releases/latest/download/auralyne.AppImage"><kbd>&nbsp;Linux&nbsp;</kbd></a>&nbsp;
  <a href="https://github.com/auralyne/auralyne/releases/latest/download/auralyne-linux-arm64.AppImage"><kbd>&nbsp;Linux ARM64&nbsp;</kbd></a>&nbsp;
  <a href="https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-macOS-arm64.dmg"><kbd>&nbsp;macOS&nbsp;</kbd></a>
</p>

<p align="center">
  <sub>All releases on <a href="https://github.com/auralyne/auralyne/releases">GitHub Releases</a> ·
  Linux also ships as <code>.deb</code> and <code>.rpm</code></sub>
</p>

<p align="center">
  <img width="100%" alt="Auralyne screenshot" src="docs/assets/screenshot.png" />
</p>

## What is this?

Auralyne is a desktop app that puts a genuinely capable AI assistant on your computer. Instead of sending your questions to someone else's server, it runs open-weight models right on your hardware — and once they're downloaded, everything works offline.

You get a real workspace, not just a chat box: the assistant can read and edit your files, search your projects, attach documents, and connect to external tools when you ask it to. There's even a little pixel-art companion that reacts to your conversations if you feel like having one around.

## Meet Auralyne Flow

Auralyne Flow is the part people don't expect: a built-in desktop agent that *does things* for you.

Describe a task in plain words — "organize my downloads", "fill out this form", "research this and write a summary" — and Auralyne Flow watches your screen, plans the steps, and carries them out with real mouse and keyboard input. It sees all your monitors at once, keeps working after each task until you tell it to stop, and writes a clean summary of everything it did into your chat history.

A few things worth knowing:

- **You stay in control.** Touch the mouse or keyboard and it pauses; Esc twice or STOP and it's done. The overlay shrinks to a small bar while it waits for you, and pops back when there's work.
- **It asks before risky moves.** Sensitive actions go through a confirmation, and screen-capture consent only appears when your content would actually leave the machine — fully local models never see it.
- **It uses the model you already picked.** Run it on a local GGUF through llama.cpp, or plug in any supported API provider.
- **It's open source too.** The agent core and its Python brain ship under the MIT license, same as the app.

<p align="center">
  <img width="100%" alt="Auralyne Flow overlay" src="docs/assets/freefall.png" />
</p>

## What it can do

- **Chat with strong local models** — browse, download and pick models from the built-in Marketplace; the app fetches the right llama.cpp runtime for your GPU automatically
- **Work on real files** — the agent reads, searches, creates and edits files in your projects, with backups and version history
- **Read your documents** — PDF, DOCX, EPUB, PPTX and more, attached straight into the conversation
- **Connect your tools** — GitHub, Google Workspace, Notion, Figma, Blender and dozens more via MCP connectors, plus installable skills and plugins
- **Run on what you have** — integrated GPUs work fine, discrete GPUs are faster; the app warns you *before* you download a model your machine can't handle

## Your stuff stays yours

- Local models mean prompts and files never leave your machine
- Everything is stored locally — conversations, settings, the works
- Remote providers and connectors are opt-in, and only see what you send them
- No account, no telemetry, no subscription

## Try it

Grab an installer for your platform using the buttons above, open Auralyne, pick a model in the Marketplace (it downloads itself), and start chatting. Auralyne Flow lives in the Extensions panel whenever you want it.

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
- **Windows**: run through `scripts/windows/dev-tauri.bat` or have the MSVC environment loaded.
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
release/content/   Catalog payloads shipped to the Marketplace (incl. Auralyne Flow)
tools/             Catalog & skills build pipeline
scripts/           Dev tooling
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

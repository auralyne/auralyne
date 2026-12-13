<h1 align="center" style="margin:0;">
  <img alt="Auralyne logo" src="docs/assets/logo.png" height="120" style="max-width:100%; border-radius: 24px;">
</h1>
<h3 align="center" style="margin: 0; margin-top: 8px;">
Auralyne — Your private AI workspace. Local models, real tools, zero cloud.
</h3>

<p align="center">
  <a href="#-features">Features</a> •
  <a href="#-get-started">Get Started</a> •
  <a href="#-development">Development</a> •
  <a href="docs/ARCHITECTURE.md">Architecture</a> •
  <a href="SECURITY.md">Security</a>
</p>

<p align="center">
  <img width="100%" alt="Auralyne screenshot" src="docs/assets/screenshot.png" />
</p>

## ⚡ Get started
Download the Auralyne desktop app for your operating system:
<table>
  <tr>
    <td><b>Platform</b></td>
    <td><b>Link</b></td>
  </tr>
  <tr>
    <td><b>Windows</b></td>
    <td><a href='https://github.com/auralyne/auralyne/releases/latest/download/Auralyne-Setup.exe'>Download</a></td>
  </tr>
  <tr>
    <td><b>Linux (AppImage)</b></td>
    <td><a href='https://github.com/auralyne/auralyne/releases/latest/download/auralyne.AppImage'>Download</a></td>
  </tr>
  <tr>
    <td><b>Linux (deb)</b></td>
    <td><a href='https://github.com/auralyne/auralyne/releases/latest/download/auralyne.deb'>Download</a></td>
  </tr>
</table>

Or browse all releases on [GitHub Releases](https://github.com/auralyne/auralyne/releases).

> **Note:** release asset names are versioned (e.g. `Auralyne_0.1.30_x64-setup.exe`). The `releases/latest/download/` links above resolve to the newest release — make sure each release also ships assets under the stable names used here (`Auralyne-Setup.exe`, `auralyne.AppImage`, `auralyne.deb`), or update these links per release.

> **Note:** the app checks for updates automatically on startup and offers to download and install the latest release in one click.

## ⭐ Features

### Local AI, private by design
* **Fully local inference** via llama.cpp — your conversations and documents never leave your machine.
* **GGUF model support** — download models from the built-in marketplace or import your own.
* **Hardware aware** — detects your GPU (NVIDIA / AMD / Intel) and system RAM to recommend compatible models and quantizations.
* **Thinking mode** — extended reasoning for complex problems.

### A real workspace, not just a chat
* **Workspaces & projects** — organize conversations around the files and folders you actually work on.
* **File tools** — the agent can read, search, create and edit files in your projects, with backups and version history.
* **Documents** — attach and extract text from PDF, DOCX, ODT, EPUB, PPTX, RTF, EML, SQLite and more.
* **Conversations** — create, search and manage full chat histories stored locally in SQLite.

### Extensible
* **MCP servers** — connect external tools (filesystem, GitHub, Google Workspace…) via the Model Context Protocol, with OAuth support.
* **Skills** — install reusable capability packs that teach the model new workflows.
* **Plugins** — extend Auralyne with community plugins.

### Built for long sessions
* **Context management** — automatic compaction and conversation cycling keep long chats coherent.
* **Professional UI** — clean dark interface with a VS Code-inspired layout.
* **Permissions** — granular control over which commands the agent can run (ask / allow / deny).

## 🛠 Tech stack

| Layer | Technology |
| --- | --- |
| Desktop shell | [Tauri](https://tauri.app) (Rust) |
| Frontend | Vanilla JS + Vite, custom CSS |
| Database | SQLite |
| Inference | llama.cpp (`llama-server`) |
| Extensibility | MCP, skills & plugin system |

## 📦 Repository layout

```
├── src/               # Frontend (app core, UI, services)
├── src-tauri/         # Rust backend (commands, DB, inference, MCP)
├── sdk/               # TypeScript SDK
├── sdk-python/        # Python SDK
├── skills-src/        # Skill definitions
├── docs/              # Documentation & assets
└── catalog-release/   # Model/MCP/skills catalog data
```

## 📋 Prerequisites

### Required
- **Node.js** 18 or higher
- **Rust** toolchain (stable)
- **Tauri CLI**
- **Visual Studio Build Tools** (Windows) — required for Rust compilation

### Optional
- **GGUF models** — local AI model files
- **Git** — for version control

## 🚀 Installation

### 1. Clone the repository

```bash
git clone https://github.com/auralyne/auralyne.git
cd auralyne
```

### 2. Install dependencies

```bash
npm install
cd src-tauri && cargo fetch && cd ..
```

### 3. Add GGUF models

Install models from the built-in Marketplace once the app is running — they are downloaded and verified automatically. You can also drop GGUF files into the app's models directory manually.

### 4. Platform notes

- **Windows**: `npm run tauri` needs the MSVC environment (`cl.exe`). The included `dev-tauri.bat` wrapper loads it automatically if you have Visual Studio Build Tools installed.
- **Linux**: building the app requires WebKitGTK and its dev packages (e.g. `libwebkit2gtk-4.0-dev libwebkit2gtk-4.1-dev libsoup2.4-dev libappindicator3-dev librsvg2-dev patchelf` on Debian/Ubuntu). `cargo check`/`cargo test` in `src-tauri/` works without them.

## 💻 Development

### Start development server

```bash
npm run tauri dev
```

This will:
1. Start the Vite dev server
2. Launch the Tauri application
3. Enable hot-reloading for frontend changes

### Build for production

```bash
npm run tauri build
```

The built application will be in `src-tauri/target/release/bundle/`

## 🎯 Usage

### Model profiles

- **Fast**: Lightweight models for quick responses
- **Balanced**: Mid-sized models for quality and speed balance
- **Code**: Larger models optimized for code generation

### Thinking mode

Enable "Thinking mode" in the model selector for extended reasoning on complex queries.

### File attachments

Click the attachment button to add files to your conversation. Supported formats include text documents and PDFs.

## ⚙️ Configuration

### Inference configuration

Auralyne manages its own `llama-server` runtime: on first launch it picks the best official llama.cpp release for your hardware (CPU, CUDA or Vulkan on Windows/Linux, Metal on macOS) and downloads it automatically — no manual build required. Inference parameters (context size, threads, GPU layers) are configured in the application settings and persisted in the database.

### Model configuration

Models are installed from the built-in Marketplace or placed manually in the app's models directory; both are discovered automatically.

## 📊 Logging

Logs are stored in:
- **Frontend**: browser console and localStorage
- **Backend**: console output

To view detailed logs, open the browser DevTools (F12) while running in development mode.

## 🐛 Troubleshooting

### MSVC toolchain error (Windows)

**Error**: `failed to find tool "cl"`

**Solution**: Install Visual Studio Build Tools 2019 or later with the "Desktop development with C++" workload.

### Inference server failed to start

**Error**: Cannot connect to llama-server / model not responding

**Solution**:
1. Install a GGUF model from the Marketplace or place one in the app's models directory
2. Check that the managed runtime downloaded correctly (Settings → Runtime); it is fetched automatically on first launch
3. Verify your GPU/CPU drivers support the selected model's quantization

### Build errors

**Error**: Compilation errors in Rust code

**Solution**:
1. Ensure Rust is up to date: `rustup update`
2. Clean build artifacts: `cargo clean`
3. Rebuild: `npm run tauri build`

### Port already in use

**Error**: Port 1420 already in use

**Solution**: Change the dev port in `vite.config.js` or stop the process using the port.

## 🤝 Contributing

Contributions are welcome! Please open an issue first for larger changes.

### Development setup

1. Fork the repository
2. Create a feature branch
3. Make your changes
4. Verify: `npm run build` and `cargo check` in `src-tauri/` (with the MSVC environment loaded on Windows — `dev-tauri.bat` handles this)
5. Submit a pull request

### Code style

- Follow existing code style
- Use meaningful variable names
- Keep functions focused and small
- Rust: `cargo fmt` + `cargo clippy` clean
- JS: ES modules, no frameworks beyond what's already in `package.json`

## 📄 License

This project is licensed under the MIT License — see the [LICENSE](LICENSE) file for details.

## 🔐 Security

Auralyne is local-first: prompts, files and model weights stay on your device. For security guidelines and vulnerability reporting, see [SECURITY.md](SECURITY.md).

## 🙏 Acknowledgments

- [Tauri](https://tauri.app/) — desktop application framework
- [llama.cpp](https://github.com/ggml-org/llama.cpp) — local model inference
- [Vite](https://vitejs.dev/) — frontend build tool

## 📞 Support

- **Issues**: [GitHub Issues](https://github.com/auralyne/auralyne/issues)
- **Discussions**: [GitHub Discussions](https://github.com/auralyne/auralyne/discussions)

---

**Auralyne** — Professional Local AI Workspace

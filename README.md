# Auralyne

A professional desktop AI chatbot application built with Tauri, featuring fully local model support through llama.cpp and a clean, VS Code-inspired interface.

## 🌟 Features

- **Local AI Chat**: Run AI models locally on your machine for privacy and speed
- **Multiple Model Support**: Fast, Balanced, and Code model profiles
- **Conversation Management**: Create, delete, and search conversations
- **File Attachments**: Attach documents and files to conversations
- **Professional UI**: Clean, dark theme interface optimized for long sessions
- **Model Switching**: Easily switch between different AI models
- **Thinking Mode**: Enable extended reasoning for complex queries
- **Sidebar Navigation**: Quick access to conversations and settings

## 📸 Screenshots

*Coming soon*

## 🏗️ Architecture

Auralyne follows a clean, modular architecture:

### Frontend
- **Framework**: Vanilla JavaScript with Vite
- **Styling**: Custom CSS (no frameworks)
- **State Management**: Centralized AppState with event-driven updates
- **Services**: Modular service layer for business logic

### Backend
- **Framework**: Tauri (Rust)
- **Database**: SQLite for local data persistence
- **Inference**: llama.cpp (`llama-server`) integration for local AI model execution
- **File Processing**: Document extraction and attachment handling

### Directory Structure
```
auralyne tchat/
├── src/
│   ├── app/              # Application core (AuralyneApp, AppState)
│   ├── ui/               # UI components (panels, chat, components)
│   ├── services/         # Business logic (conversation, message, model, attachment)
│   ├── backend/          # Tauri client
│   ├── utils/            # Utilities
│   └── assets/           # Static assets
├── src-tauri/
│   ├── src/
│   │   ├── commands/     # Tauri command handlers
│   │   ├── database/     # SQLite operations
│   │   ├── inference/    # llama.cpp integration
│   │   ├── attachments/  # File attachment handling
│   │   ├── documents/    # Document processing
│   │   ├── system/       # Hardware detection
│   │   └── main.rs       # Entry point
│   └── Cargo.toml
└── package.json
```

## 📋 Prerequisites

### Required
- **Node.js** 18 or higher
- **Rust** toolchain (stable)
- **Tauri CLI**
- **Visual Studio Build Tools** (Windows) - Required for Rust compilation

### Optional
- **GGUF models** - Local AI model files (e.g. in `llama.cpp/models/`)
- **Git** - For version control

## 🚀 Installation

### 1. Clone the Repository

```bash
git clone https://github.com/auralyne/auralyne.git
cd auralyne
```

### 2. Install Dependencies

```bash
npm install
cd src-tauri && cargo fetch && cd ..
```

### 4. Add GGUF Models

Install models from the built-in Marketplace once the app is running —
they are downloaded and verified automatically. You can also drop GGUF
files into the app's models directory manually.

### 5. Platform Notes

- **Windows**: `npm run tauri` needs the MSVC environment (`cl.exe`). The
  included `dev-tauri.bat` wrapper loads it automatically if you have
  Visual Studio Build Tools installed.
- **Linux**: building the app requires WebKitGTK and its dev packages
  (e.g. `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`
  on Debian/Ubuntu). `cargo check`/`cargo test` in `src-tauri/` works
  without them.

## 💻 Development

### Start Development Server

```bash
npm run tauri dev
```

This will:
1. Start the Vite dev server
2. Launch the Tauri application
3. Enable hot-reloading for frontend changes

### Build for Production

```bash
npm run tauri build
```

The built application will be in `src-tauri/target/release/bundle/`

## 🎯 Usage

### Starting the Application

1. Launch Auralyne
2. The application will automatically detect local GGUF models
3. Select a model from the model selector
4. Start chatting!

### Creating Conversations

- Click "New Chat" in the sidebar
- Select a model profile (Fast, Balanced, or Code)
- Begin typing your message

### Model Profiles

- **Fast**: Lightweight models for quick responses
- **Balanced**: Mid-sized models for quality and speed balance
- **Code**: Larger models optimized for code generation

### Thinking Mode

Enable "Thinking mode" in the model selector for extended reasoning on complex queries.

### File Attachments

Click the attachment button to add files to your conversation. Supported formats include text documents and PDFs.

## 🔧 Configuration

### Inference Configuration

Auralyne manages its own `llama-server` runtime: on first launch it picks
the best official llama.cpp release for your hardware (CPU, CUDA or Vulkan
on Windows/Linux, Metal on macOS) and downloads it automatically — no
manual build required. Inference parameters (context size, threads, GPU
layers) are configured in the application settings and persisted in the
database.

### Model Configuration

Models are installed from the built-in Marketplace or placed manually in
the app's models directory; both are discovered automatically.

## 📊 Logging

Logs are stored in:
- **Frontend**: Browser console and localStorage
- **Backend**: Console output

To view detailed logs, open the browser DevTools (F12) while running in development mode.

## 🐛 Troubleshooting

### MSVC Toolchain Error (Windows)

**Error**: `failed to find tool "cl"`

**Solution**: Install Visual Studio Build Tools 2019 or later with "Desktop development with C++" workload.

### Inference Server Failed to Start

**Error**: Cannot connect to llama-server / model not responding

**Solution**: 
1. Install a GGUF model from the Marketplace or place one in the app's models directory
2. Check that the managed runtime downloaded correctly (Settings → Runtime); it is fetched automatically on first launch
3. Verify your GPU/CPU drivers support the selected model's quantization

### Build Errors

**Error**: Compilation errors in Rust code

**Solution**:
1. Ensure Rust is up to date: `rustup update`
2. Clean build artifacts: `cargo clean`
3. Rebuild: `npm run tauri build`

### Port Already in Use

**Error**: Port 1420 already in use

**Solution**: Change the dev port in `vite.config.js` or stop the process using the port.

## 🗺️ Roadmap

### v0.2.0 (Planned)
- [ ] Centralized logging system
- [ ] Request ID tracking
- [ ] Enhanced error handling
- [ ] Model download manager
- [ ] GPU acceleration support

### v0.3.0 (Future)
- [ ] Vision model support
- [ ] Plugin system
- [ ] Custom model profiles
- [ ] Export/import conversations

## 🤝 Contributing

Contributions are welcome! Please open an issue first for larger changes.

### Development Setup

1. Fork the repository
2. Create a feature branch
3. Make your changes
4. Verify: `npm run build` and `cargo check` in `src-tauri/` (with the MSVC environment loaded on Windows — `dev-tauri.bat` handles this)
5. Submit a pull request

### Code Style

- Follow existing code style
- Use meaningful variable names
- Keep functions focused and small
- Rust: `cargo fmt` + `cargo clippy` clean
- JS: ES modules, no frameworks beyond what's already in `package.json`

## 📄 License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

## 🔐 Security

For security guidelines and vulnerability reporting, see [SECURITY.md](SECURITY.md).

## 🙏 Acknowledgments

- [Tauri](https://tauri.app/) - Desktop application framework
- [llama.cpp](https://github.com/ggml-org/llama.cpp) - Local model inference
- [Vite](https://vitejs.dev/) - Frontend build tool

## 📞 Support

- **Issues**: [GitHub Issues](https://github.com/auralyne/auralyne/issues)
- **Discussions**: [GitHub Discussions](https://github.com/auralyne/auralyne/discussions)

---

**Auralyne** - Professional Local AI Chatbot


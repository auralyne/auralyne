# Auralyne

<p align="center">
  <img src="https://github.com/user-attachments/assets/260ce434-1501-42d1-a944-c75fbffcbf7c" alt="Auralyne logo" width="100" />
</p>

<h3 align="center">Local AI. Made simple.</h3>

<p align="center">
  Discover and run AI models directly on your computer.
  <br />
  No technical experience required. No data collection. Your AI, your hardware, your control.
</p>

<p align="center">
  <a href="#the-vision">Vision</a> ·
  <a href="#features">Features</a> ·
  <a href="#marketplace">Marketplace</a> ·
  <a href="#roadmap">Roadmap</a>
</p>

---

## The vision

**Local AI should be accessible to everyone.**

Auralyne makes running AI locally simple, even if you've never used a local model before.

On first launch, Auralyne analyzes your computer, recommends suitable AI models, and automatically installs the version of [llama.cpp](https://github.com/ggml-org/llama.cpp) best suited to your hardware and configuration.

No need to manually choose inference engines, search for compatible builds, or figure out which models your computer can handle.

Just install Auralyne, choose a model, and start using local AI.

## Features

### Simple setup

- **Automatic hardware detection** — Identify your system's capabilities and available resources.
- **Automatic llama.cpp installation** — Install a suitable inference engine build for your hardware.
- **Model recommendations** — Discover models selected according to your computer's capabilities.
- **Model imports** — Add your own compatible models.

### AI marketplace

- **1,000+ AI models** — Explore models for coding, reasoning, writing, vision, and more.
- **Direct downloads** — Discover and download models inside Auralyne.
- **Personal model collection** — Import and manage your own models.

The marketplace is still being improved. Model descriptions, compatibility information, and recommendations may not always be accurate. More reliable discovery and filtering are planned.

### Your AI, your way

- **Model customization** — Configure supported inference settings for every model.
- **Conversation history** — Keep and manage your previous conversations.
- **Adaptive context management** — Adapt conversation history to model context limits.
- **Text copy and paste** — Easily reuse external and AI-generated content.

### Work with your files

- **Documents** — Read and analyze supported document formats.
- **Images** — Analyze images with compatible vision models.
- **SQL databases** — Work with supported databases through AI assistance.

Supported formats and capabilities depend on the selected model and integrations.

### Privacy first

**Auralyne collects absolutely no user data.**

- No telemetry.
- No analytics.
- No tracking.
- No collection of conversations or personal files.

Local model inference runs on your own computer. External services, when configured and used by the user, remain subject to their own privacy policies.

---

## Marketplace

Auralyne brings a large collection of AI models into one interface, eliminating much of the manual work involved in finding and installing local models.

With over 1,000 models available to explore, users can discover different AI capabilities without constantly switching between platforms.

The marketplace is still under development. Improving model information, hardware compatibility detection, search accuracy, and recommendations is a priority.

## Technology

| Component | Technology |
|---|---|
| Desktop application | [Tauri](https://tauri.app/) |
| Frontend | [React](https://react.dev/) |
| Build tooling | [Vite](https://vite.dev/) |
| Native backend | [Rust](https://www.rust-lang.org/) |
| Local inference | [llama.cpp](https://github.com/ggml-org/llama.cpp) |
| Model format | [GGUF](https://github.com/ggml-org/llama.cpp/wiki) |
| Database | [SQLite](https://sqlite.org/) |

## Roadmap

Auralyne is actively evolving. Planned features include:

### Extensibility
- [ ] Plugin management.
- [ ] Public SDK for developers to create their own integrations and tools.

### Creative AI tools
- [ ] AI-assisted video editing.
- [ ] Photo editing.
- [ ] Image generation.
- [ ] Video generation.
- [ ] Music creation.
- [ ] Speech recognition and voice features.

### Improvements
- [ ] More accurate marketplace recommendations and compatibility information.
- [ ] Better model discovery and management.
- [ ] Inference and performance optimizations.
- [ ] Expanded model and hardware support.

## Project status

Auralyne is an independent project under active development. Features, model support, and integrations may evolve between releases. Roadmap items are planned, not guaranteed release dates.

The goal is to make local AI as easy to use as any other desktop application, while keeping users in control of their models, hardware, and data.

## Feedback & contributions

Ideas, feedback, bug reports, and contributions are welcome.

If you're interested in local AI and making it accessible to everyone, follow Auralyne's development and share your thoughts.

# Privacy Policy — Auralyne

**Last updated:** December 2026

Auralyne is a local-first desktop application. This policy explains what data the app handles and where it goes.

## Data that stays on your device

- **Conversations and chat history** — stored in a local SQLite database on your machine.
- **Prompts and model inputs** — sent only to the model endpoint you configure. With local models (llama.cpp), nothing leaves your device.
- **Files and documents you attach** — processed locally for text extraction.
- **Settings, API keys, OAuth tokens** — stored locally in the app's data directory.

## Data that may leave your device

- **Model downloads** — when you install a model from the Marketplace, the app downloads model files from the catalog sources (e.g. Hugging Face). Only the download request is made; your conversations are not involved.
- **Catalog sync** — the app fetches public catalog metadata (model lists, MCP/skills catalogs) from the project's GitHub releases. No personal data is sent.
- **Third-party connectors (optional)** — if you install an MCP connector that talks to an external service, that service receives only the requests the connector makes, under its own terms. Tokens are stored locally and can be revoked from the connector settings.
- **Optional usage telemetry** — disabled by default. If you explicitly opt in (per category, in Settings → Privacy), the app sends a small whitelisted set of coarse metrics at most once per day: GPU vendor, OS, backend, model family, VRAM/RAM size buckets, app version, daily focused-time bucket, and coarse error categories. No identifiers, file paths, model names or conversation content are included, and consent can be revoked at any time (stored consent defaults every category to OFF). Details: [telemetry policy](https://auralyne.github.io/telemetry.html). Note that like any HTTPS request, the telemetry server can see your IP address at connection time even though it is not stored in the payload.

## Third-party services

If you configure a remote model provider (OpenAI-compatible API, etc.), your prompts are sent to that provider under their own privacy policy. This is entirely optional — local models require no account and no internet connection.

## Your rights

All app data lives in the app's local data directory and can be deleted at any time by uninstalling the app or removing that directory. For questions, open an issue on the [GitHub repository](https://github.com/auralyne/auralyne/issues).

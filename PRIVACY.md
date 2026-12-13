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
- **Google connectors (optional)** — if you connect Gmail, Google Calendar or Google Drive, Auralyne uses the Google APIs you authorize. Access is limited to the scopes you grant and tokens are stored locally. You can revoke access at any time at [myaccount.google.com/permissions](https://myaccount.google.com/permissions).
- **Crash/error reports** — none. Auralyne does not include telemetry or analytics.

## Third-party services

If you configure a remote model provider (OpenAI-compatible API, etc.), your prompts are sent to that provider under their own privacy policy. This is entirely optional — local models require no account and no internet connection.

## Your rights

All app data lives in the app's local data directory and can be deleted at any time by uninstalling the app or removing that directory. For questions, open an issue on the [GitHub repository](https://github.com/auralyne/auralyne/issues).

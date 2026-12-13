# Google Workspace MCP — OAuth setup

Gmail, Google Calendar and Google Drive in Auralyne use Google's official
remote MCP servers (`https://{gmail,calendar,drive}mcp.googleapis.com/mcp/v1`).
These endpoints support **neither** RFC 7591 dynamic client registration
**nor** OAuth Client ID Metadata Documents, so they require **one shared
OAuth client owned by Auralyne**. End users never create a Google Cloud
project — they only click *Connecter* and sign in.

## One-time developer setup (Google Cloud Console)

1. Open <https://console.cloud.google.com> and pick/create the Auralyne
   project.
2. **APIs & Services → Library**: enable *Gmail API*, *Google Calendar
   API*, *Google Drive API* (and the Google Workspace MCP service if a
   separate toggle is shown).
3. **APIs & Services → OAuth consent screen**:
   - User type: *External* (or *Internal* for Workspace-only builds).
   - App name: Auralyne; support email + developer contact.
   - Scopes: add the scopes each connector requests (see below). While
     the app is in *Testing* mode, only listed test users can connect —
     add up to 100.
   - Publishing status: *Testing* → limited users; *In production* → any
     Google account (restricted scopes then require Google's verification
     — see "Going to production").
4. **APIs & Services → Credentials → Create Credentials → OAuth client
   ID**:
   - Application type: **Desktop app**.
   - Check **"Use this client for an AI-powered agent"** — this is what
   - allows the desktop/loopback flow the MCP servers expect.
   - Download the JSON; copy `client_id` and `client_secret`.

The embedded `client_secret` of a desktop client is **public by design**
(PKCE is the protection). Never present it as a confidential secret.

## Injecting the credentials

Resolution order (first match wins):

1. **Compile-time env vars** — production/release builds:

   ```bash
   AURALYNE_GOOGLE_CLIENT_ID=xxxx.apps.googleusercontent.com \
   AURALYNE_GOOGLE_CLIENT_SECRET=GOCSPX-xxxx \
   cargo tauri build
   ```

   Set them in your CI secrets — never commit them. `src-tauri/data/` is
   already gitignored, but env vars keep secrets out of the repo entirely.

2. **Runtime env vars** — same names, read at app start (dev override):

   ```powershell
   $env:AURALYNE_GOOGLE_CLIENT_ID="..."
   $env:AURALYNE_GOOGLE_CLIENT_SECRET="..."
   npm run tauri dev
   ```

3. **Local file** — `src-tauri/data/plugins/google-oauth.json`:

   ```json
   { "client_id": "xxxx.apps.googleusercontent.com",
     "client_secret": "GOCSPX-xxxx" }
   ```

   Gitignored via `src-tauri/data/` — safe for a developer machine.

## Scopes per connector

Each connector requests **only** the scopes its own resource metadata
advertises (`scopes_supported` from the protected-resource document):

| Connector | Endpoint | Scopes (examples) |
|---|---|---|
| Gmail | `gmailmcp.googleapis.com/mcp/v1` | `gmail.modify`, `gmail.compose`, … |
| Calendar | `calendarmcp.googleapis.com/mcp/v1` | `calendar.events`, `calendar.readonly`, … |
| Drive | `drivemcp.googleapis.com/mcp/v1` | `drive`, `drive.readonly`, `drive.file` |

The consent screen is mandatory — users always see Google's permission
page; `access_type=offline` + `prompt=consent` guarantee a refresh token.
Refresh tokens are stored AES-256-GCM sealed; the master key lives in the
OS credential store (Windows Credential Manager / macOS Keychain /
libsecret).

## Startup validation

At launch, if any installed connector points at `*.googleapis.com` and no
client is configured, the backend logs:

```
[MCP OAUTH] Google Workspace connectors are installed but no shared
OAuth client is configured. Set AURALYNE_GOOGLE_CLIENT_ID /
AURALYNE_GOOGLE_CLIENT_SECRET …
```

Clicking *Connecter* without configuration fails fast with the same
explanation instead of a cryptic Google error page.

## Going to production (verification)

While the OAuth consent screen is in **Testing** mode, only up to 100
explicitly listed test users can authorize — fine for development.

To let **any** Google user connect:

1. Submit the app for **Google OAuth verification** (APIs & Services →
   OAuth consent screen → *Publish app*). Restricted scopes (Gmail,
   Drive) require a demo video + justification; Calendar scopes are
   sensitive and usually verify faster.
2. Until verification completes, users see the *"Google hasn't verified
   this app"* interstitial — they can still proceed via *Advanced → Go to
   Auralyne (unsafe)* for unverified apps, but verification removes this.
3. The loopback redirect (`http://127.0.0.1:<port>/callback`) is covered
   by the Desktop-app client type — no domain verification needed for
   the redirect itself.

## End-user flow (target experience)

Install Gmail → Auralyne detects `401`/missing token → browser opens
Google sign-in → user picks account & accepts → loopback redirect →
tokens stored → connector starts → tools registered → card shows
*Connecté · N outils*. No manual configuration anywhere.

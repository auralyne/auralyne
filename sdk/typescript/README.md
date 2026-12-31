# @auralyne/sdk

TypeScript SDK for the **Auralyne API** — a typed client for both the
OpenAI-compatible inference surface (`/v1`) and the native Auralyne API
(`/api/v1`: models, chats, tools, plugins, skills, MCP, plugin storage).

Zero runtime dependencies. Requires Node ≥ 18 (or any fetch-capable
runtime — browsers included).

## Install

```bash
npm install @auralyne/sdk
```

## Quick start

```ts
import { AuralyneClient } from "@auralyne/sdk";

const auralyne = new AuralyneClient({
  baseUrl: "http://127.0.0.1:8787", // default
  apiKey: "aur_...",                // Settings → Auralyne API → New key
});

// 1. OpenAI-compatible chat (drop-in replacement shape)
const reply = await auralyne.openai.chat.completions.create({
  model: "default",
  messages: [{ role: "user", content: "Hello!" }],
});
console.log(reply.choices?.[0]?.message?.content);

// 2. Native multi-turn conversation (persisted server-side)
const chat = await auralyne.chats.create({ title: "My bot" });
await auralyne.chats.completions.create(chat.id, {
  content: "Remember the word PINEAPPLE.",
});
const answer = await auralyne.chats.completions.create(chat.id, {
  content: "What word did I ask you to remember?",
});

// 3. Streaming (SSE async iterator)
for await (const ev of auralyne.chats.completions.stream(chat.id, {
  content: "Tell me a story",
})) {
  if (ev.type === "chunk") {
    const delta = ev.chunk.choices?.[0]?.delta?.content;
    if (delta) process.stdout.write(delta);
  } else if (ev.type === "done") {
    console.log("\n[done]", ev.done);
  }
}
```

## OpenAI compatibility

`auralyne.openai.*` mirrors the OpenAI SDK surface — the official
`openai` npm package also works unchanged:

```ts
import OpenAI from "openai";
const client = new OpenAI({
  baseURL: "http://127.0.0.1:8787/v1",
  apiKey: "aur_...",
});
```

Supported: `chat.completions` (incl. `tools`, `tool_choice`,
`response_format`, SSE streaming), `completions`, `embeddings`,
`models.list/retrieve`.

## Native API surface

| Namespace | Covers |
|---|---|
| `auralyne.models` | list / retrieve / load / unload GGUF models |
| `auralyne.runtime` | engine status + hardware detection |
| `auralyne.chats` | conversation CRUD, messages, completions (persisted, streaming) |
| `auralyne.tools` | list / execute / register / permissions |
| `auralyne.plugins` | list / enable / disable / delete / install tool |
| `auralyne.skills` | list / retrieve skills |
| `auralyne.mcp` | MCP server config CRUD |
| `auralyne.storage` | per-plugin private JSON storage |
| `auralyne.health()` / `auralyne.status()` | liveness + server snapshot |

## Error handling

Non-2xx responses throw `AuralyneApiError` with `.status`, `.code`
(`missing_api_key`, `invalid_api_key`, `insufficient_scope`,
`engine_busy`, `not_found`, …) and `.details`.

```ts
import { AuralyneApiError, isEngineBusy } from "@auralyne/sdk";
try {
  await auralyne.models.load("gemma-4.gguf");
} catch (e) {
  if (e instanceof AuralyneApiError && isEngineBusy(e)) {
    // 503 — the engine is mid-generation; retry shortly
  }
}
```

`engine_busy` (HTTP 503) is returned when the inference engine is
occupied by another request — the GUI holds the engine for whole agentic
turns, so API calls made during a GUI generation get this error after a
bounded wait instead of hanging.

## External tools

Auralyne can *declare* tools that your process executes (OpenAI-style
function calling contract):

```ts
import { defineTool } from "@auralyne/sdk";

const weather = defineTool({
  name: "get_weather",
  description: "Get the current weather for a city",
  parameters: {
    type: "object",
    properties: { city: { type: "string" } },
    required: ["city"],
  },
  execute: async ({ city }) => ({ city, temp_c: 21 }),
});

await auralyne.tools.register(weather); // declaration only — executable:false
```

Then expose `weather.parameters` as an OpenAI `tools` entry; when the
model emits a `tool_calls` response, run `weather.execute(args)` yourself
and send the result back as a `role: "tool"` message.

## Notes & limits

- Loopback only by default; `allow_lan` must be enabled in Settings for
  remote access (still requires a valid, scoped API key).
- Reasoning models may put output in `reasoning_content` — give
  `max_tokens` headroom.
- Native streamed completions persist the assistant reply only when the
  stream is read to completion; the terminal `auralyne.done` event
  carries `conversation_id` and a `truncated` flag.
- `POST /plugins/install` accepts directories or .zip archives and
  auto-detects the kind (tool/pack/skill/mcp); packs install and
  delete cleanly via the unified plugins API.

## CLI — `auralyne`

The package ships a zero-dependency CLI (`bin/auralyne.mjs`) built on the
SDK. After `npm install -g @auralyne/sdk` (or `npm link` in this repo),
the `auralyne` command is available:

```bash
export AURALYNE_API_KEY=aur_...
auralyne status
auralyne chat "Hello!" --stream
auralyne models list
auralyne tools list
auralyne tools execute get_system_info --args '{}'
auralyne plugins list
auralyne plugins install ./my-plugin --overwrite
auralyne marketplace catalog
auralyne marketplace updates
auralyne dev stats
auralyne keys list
auralyne storage get core/general my_key

# Scaffold a plugin (tool | skill | pack | mcp)
auralyne plugin init ./my-pack --kind pack --name "My Pack"
```

Global flags: `--api-key/-k`, `--base-url/-u`, `--json` (raw JSON output).
Env vars: `AURALYNE_API_KEY`, `AURALYNE_BASE_URL`.

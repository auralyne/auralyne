# auralyne (Python SDK)

Python SDK for the **Auralyne API** — a typed client for both the
OpenAI-compatible inference surface (`/v1`) and the native Auralyne API
(`/api/v1`: models, chats, tools, plugins, skills, MCP, plugin storage).

**Zero dependencies** — standard library only (`urllib`). Requires
Python ≥ 3.9.

## Install

```bash
pip install .
# or, without installing:
PYTHONPATH=. python your_script.py
```

## Quick start

```python
from auralyne import AuralyneClient

auralyne = AuralyneClient(
    base_url="http://127.0.0.1:8787",  # default
    api_key="aur_...",                # Settings → Auralyne API → New key
)

# 1. OpenAI-compatible chat
reply = auralyne.openai.chat.completions.create({
    "model": "default",
    "messages": [{"role": "user", "content": "Hello!"}],
})
print(reply["choices"][0]["message"]["content"])

# 2. Native multi-turn conversation (persisted server-side)
chat = auralyne.chats.create({"title": "My bot"})
auralyne.chats.completions.create(chat["id"], {
    "content": "Remember the word PINEAPPLE.",
})
answer = auralyne.chats.completions.create(chat["id"], {
    "content": "What word did I ask you to remember?",
})

# 3. Streaming (SSE iterator)
for ev in auralyne.chats.completions.stream(chat["id"], {"content": "Tell me a story"}):
    if ev["type"] == "chunk":
        delta = ev["chunk"]["choices"][0]["delta"].get("content")
        if delta:
            print(delta, end="", flush=True)
    elif ev["type"] == "done" and "done" in ev:
        print("\n[done]", ev["done"])   # {"conversation_id": N, "truncated": bool}
```

## API surface

| Namespace | Methods |
|---|---|
| `auralyne.health()` / `.status()` | liveness probe / server snapshot |
| `auralyne.openai.models` | `list()`, `retrieve(id)` |
| `auralyne.openai.chat.completions` | `create(req)` (JSON or SSE iterator when `stream=True`), `stream(req)` |
| `auralyne.openai.completions` / `.embeddings` | `create(body)` |
| `auralyne.models` | `list()`, `retrieve(id)`, `load(id, eager=True)`, `unload(id)` |
| `auralyne.runtime` | `status()`, `hardware()` |
| `auralyne.chats` | `list/create/retrieve/update/delete` |
| `auralyne.chats.messages` | `list(chat_id, before_id=, limit=)`, `add(chat_id, msg)` |
| `auralyne.chats.completions` | `create(chat_id, input)` / `stream(chat_id, input)` |
| `auralyne.tools` | `list/retrieve/execute/register/permissions` |
| `auralyne.plugins` | `list/retrieve/enable/disable/delete/install_tool` |
| `auralyne.skills` | `list/retrieve` |
| `auralyne.mcp` | `list/create/update/delete` |
| `auralyne.storage` | `get/put/delete/list` per-plugin JSON storage |

All request bodies are plain `dict`s — extra keys are forwarded verbatim
to the engine where applicable.

## Errors

Non-2xx responses raise `AuralyneAPIError` with `.status`, `.code`
(`missing_api_key`, `invalid_api_key`, `insufficient_scope`,
`engine_busy`, `not_found`, …) and `.details`.

```python
from auralyne import AuralyneAPIError, is_engine_busy

try:
    auralyne.models.load("gemma-4-12b-it-Q4_K_M.gguf")
except AuralyneAPIError as e:
    if is_engine_busy(e):
        # 503 — engine mid-generation elsewhere; retry shortly
        ...
```

`engine_busy` (HTTP 503) is returned when the inference engine is
occupied — the GUI holds it for whole agentic turns, so API calls during
a GUI generation get this error after a bounded wait instead of hanging.

## External tools

```python
from auralyne import define_tool

weather = define_tool(
    name="get_weather",
    description="Get the current weather for a city",
    parameters={
        "type": "object",
        "properties": {"city": {"type": "string"}},
        "required": ["city"],
    },
    execute=lambda args: {"city": args["city"], "temp_c": 21},
)

auralyne.tools.register(weather)   # declaration only — executable: false
```

Expose `weather["parameters"]` as an OpenAI `tools` entry; when the model
emits `tool_calls`, run `weather["_execute"](args)` yourself and send the
result back as a `role: "tool"` message.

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

`pip install .` also installs an `auralyne` console script
(`auralyne/cli.py`, stdlib `argparse`):

```bash
export AURALYNE_API_KEY=aur_...
auralyne status
auralyne chat "Hello!" --stream
auralyne tools list
auralyne plugins install ./my-plugin --overwrite
auralyne marketplace catalog
auralyne keys create "ci bot" --scopes models:use,chats:read
auralyne plugin init ./my-pack --kind pack --name "My Pack"
```

Same commands as the TypeScript CLI; `--json` prints raw responses.

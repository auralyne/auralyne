"""AuralyneClient — typed client for the Auralyne API.

Covers the OpenAI-compatible surface (``/v1``) and the native API
(``/api/v1``): models, runtime, chats, tools, plugins, skills, MCP and
per-plugin storage.

Stdlib only (``urllib``) — no third-party dependencies.

Example::

    from auralyne import AuralyneClient

    auralyne = AuralyneClient(
        base_url="http://127.0.0.1:8787",
        api_key="aur_...",
    )

    reply = auralyne.openai.chat.completions.create({
        "model": "default",
        "messages": [{"role": "user", "content": "Hello!"}],
    })
    print(reply["choices"][0]["message"]["content"])

    chat = auralyne.chats.create({"title": "My bot"})
    for ev in auralyne.chats.completions.stream(chat["id"], {"content": "Hi"}):
        if ev["type"] == "chunk":
            print(ev["chunk"], end="")
"""

from __future__ import annotations

import json
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Dict, Iterator, Optional

from .errors import AuralyneAPIError
from .streaming import iter_sse, parse_json_event

DEFAULT_BASE_URL = "http://127.0.0.1:8787"


class AuralyneClient:
    """Client for the Auralyne HTTP API.

    Args:
        api_key: API key created in Settings → Auralyne API (``aur_…``).
        base_url: API server base URL. Defaults to
            ``http://127.0.0.1:8787``.
        timeout: Default request timeout in seconds (``None`` = wait
            indefinitely — useful for long generations). Streaming
            requests are never subject to a total timeout.
    """

    def __init__(
        self,
        api_key: str,
        base_url: str = DEFAULT_BASE_URL,
        timeout: Optional[float] = None,
    ) -> None:
        if not api_key:
            raise ValueError("api_key is required")
        self.api_key = api_key
        self.base_url = base_url.rstrip("/")
        self.timeout = timeout
        self.models = _ModelsAPI(self)
        self.runtime = _RuntimeAPI(self)
        self.chats = _ChatsAPI(self)
        self.tools = _ToolsAPI(self)
        self.plugins = _PluginsAPI(self)
        self.skills = _SkillsAPI(self)
        self.mcp = _McpAPI(self)
        self.dev = _DevAPI(self)
        self.keys = _KeysAPI(self)
        self.marketplace = _MarketplaceAPI(self)
        self.storage = _StorageAPI(self)
        self.openai = _OpenAIAPI(self)

    # -- public top-level -------------------------------------------------

    def health(self) -> Dict[str, Any]:
        """Public liveness probe — no API key required server-side."""
        return self._request_json("GET", "/health", auth=False)

    def status(self) -> Dict[str, Any]:
        """Authenticated server/runtime snapshot (needs ``api:status``)."""
        return self._request_json("GET", "/api/v1/status")

    # -- HTTP plumbing ----------------------------------------------------

    def _headers(self, extra: Optional[Dict[str, str]] = None) -> Dict[str, str]:
        h = {
            "Authorization": f"Bearer {self.api_key}",
            "Accept": "application/json",
        }
        if extra:
            h.update(extra)
        return h

    def _request(
        self,
        method: str,
        path: str,
        body: Optional[Any] = None,
        auth: bool = True,
        stream: bool = False,
        extra_headers: Optional[Dict[str, str]] = None,
    ):
        """Open a request. Returns the raw response for streams, parsed
        JSON otherwise. Raises AuralyneAPIError on non-2xx."""
        url = f"{self.base_url}{path}"
        data = None
        headers = self._headers(extra_headers) if auth else dict(extra_headers or {})
        if body is not None:
            data = json.dumps(body).encode("utf-8")
            headers.setdefault("Content-Type", "application/json")

        req = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            resp = urllib.request.urlopen(req, timeout=None if stream else self.timeout)
        except urllib.error.HTTPError as e:
            raise self._error_from_http(e) from e
        except urllib.error.URLError as e:
            raise AuralyneAPIError(
                0, "connection_error", f"Cannot reach Auralyne API at {url}: {e.reason}"
            ) from e

        if stream:
            return resp  # caller iterates SSE

        try:
            raw = resp.read()
            if resp.status == 204 or not raw:
                return {}
            return json.loads(raw.decode("utf-8"))
        except json.JSONDecodeError as e:
            raise AuralyneAPIError(
                resp.status, "invalid_response", f"Non-JSON response: {e}"
            ) from e
        finally:
            resp.close()

    def _request_json(self, method: str, path: str, body: Optional[Any] = None,
                      auth: bool = True) -> Dict[str, Any]:
        return self._request(method, path, body=body, auth=auth)

    def _error_from_http(self, e: urllib.error.HTTPError) -> AuralyneAPIError:
        try:
            payload = json.loads(e.read().decode("utf-8", errors="replace"))
            err = payload.get("error", {}) if isinstance(payload, dict) else {}
            return AuralyneAPIError(
                e.code,
                err.get("code", f"http_{e.code}"),
                err.get("message", f"HTTP {e.code}"),
                err.get("details"),
            )
        except Exception:
            return AuralyneAPIError(e.code, f"http_{e.code}", f"HTTP {e.code} {e.reason}")

    @staticmethod
    def _q(params: Dict[str, Any]) -> str:
        items = {k: v for k, v in params.items() if v is not None}
        return ("?" + urllib.parse.urlencode(items)) if items else ""

    @staticmethod
    def _seg(value: str) -> str:
        return urllib.parse.quote(str(value), safe="")


# ---------------------------------------------------------------------------
# SSE stream event helpers
# ---------------------------------------------------------------------------


def _sse_stream_events(resp) -> Iterator[Dict[str, Any]]:
    """Yield typed events from an SSE response.

    Event shapes:
      - ``{"type": "chunk", "chunk": {...}}`` — one OpenAI delta object
      - ``{"type": "done"}`` — ``data: [DONE]`` sentinel
      - ``{"type": "done", "done": {...}}`` — Auralyne ``auralyne.done``
        marker (native chat completions only)
      - ``{"type": "error", "error": {...}}`` — in-stream error object
    """
    for ev in iter_sse(resp):
        if ev.event == "auralyne.done":
            try:
                yield {"type": "done", "done": json.loads(ev.data)}
            except json.JSONDecodeError:
                pass
            continue
        if ev.data.strip() == "[DONE]":
            yield {"type": "done"}
            continue
        chunk = parse_json_event(ev)
        if chunk is None:
            continue
        if isinstance(chunk, dict) and chunk.get("error"):
            yield {"type": "error", "error": chunk["error"]}
        else:
            yield {"type": "chunk", "chunk": chunk}
    resp.close()


# ---------------------------------------------------------------------------
# Namespaces
# ---------------------------------------------------------------------------


class _OpenAIAPI:
    """OpenAI-compatible surface mounted at ``/v1``."""

    def __init__(self, client: AuralyneClient) -> None:
        self._c = client
        self.models = _OpenAIModels(client)
        self.chat = _OpenAIChat(client)
        self.completions = _OpenAICompletions(client)
        self.embeddings = _OpenAIEmbeddings(client)


class _OpenAIModels:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def list(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/v1/models")

    def retrieve(self, model_id: str) -> Dict[str, Any]:
        return self._c._request_json("GET", f"/v1/models/{self._c._seg(model_id)}")


class _OpenAIChat:
    def __init__(self, client: AuralyneClient) -> None:
        self.completions = _OpenAIChatCompletions(client)


class _OpenAIChatCompletions:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def create(self, request: Dict[str, Any]) -> Any:
        """Create a chat completion.

        Returns the parsed JSON response, or — when ``stream=True`` — an
        iterator of typed SSE events (see :func:`_sse_stream_events`).
        """
        streaming = request.get("stream") is True
        body = dict(request)
        if not streaming:
            return self._c._request_json(
                "POST", "/v1/chat/completions", body=body
            )
        resp = self._c._request(
            "POST",
            "/v1/chat/completions",
            body=body,
            extra_headers={"Accept": "text/event-stream"},
            stream=True,
        )
        return _sse_stream_events(resp)

    def stream(self, request: Dict[str, Any]) -> Iterator[Dict[str, Any]]:
        """Convenience: always returns the SSE event iterator."""
        body = dict(request)
        body["stream"] = True
        resp = self._c._request(
            "POST",
            "/v1/chat/completions",
            body=body,
            extra_headers={"Accept": "text/event-stream"},
            stream=True,
        )
        return _sse_stream_events(resp)


class _OpenAICompletions:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def create(self, body: Dict[str, Any]) -> Dict[str, Any]:
        return self._c._request_json("POST", "/v1/completions", body=body)


class _OpenAIEmbeddings:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def create(self, body: Dict[str, Any]) -> Dict[str, Any]:
        return self._c._request_json("POST", "/v1/embeddings", body=body)


class _ModelsAPI:
    """Native ``/api/v1/models`` — GGUF discovery + lifecycle."""

    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def list(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/models")

    def retrieve(self, model_id: str) -> Dict[str, Any]:
        return self._c._request_json("GET", f"/api/v1/models/{self._c._seg(model_id)}")

    def load(self, model_id: str, eager: bool = True) -> Dict[str, Any]:
        return self._c._request_json(
            "POST", f"/api/v1/models/{self._c._seg(model_id)}/load",
            body={"eager": eager},
        )

    def unload(self, model_id: str) -> Dict[str, Any]:
        return self._c._request_json(
            "POST", f"/api/v1/models/{self._c._seg(model_id)}/unload", body={}
        )


class _RuntimeAPI:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def status(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/runtime")

    def hardware(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/runtime/hardware")


class _ChatsAPI:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client
        self.messages = _ChatMessages(client)
        self.completions = _ChatCompletions(client)

    def list(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/chats")

    def create(self, input: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        return self._c._request_json("POST", "/api/v1/chats", body=input or {})

    def retrieve(self, chat_id: int) -> Dict[str, Any]:
        return self._c._request_json("GET", f"/api/v1/chats/{chat_id}")

    def update(self, chat_id: int, input: Dict[str, Any]) -> Dict[str, Any]:
        return self._c._request_json(
            "PATCH", f"/api/v1/chats/{chat_id}", body=input
        )

    def delete(self, chat_id: int) -> None:
        self._c._request("DELETE", f"/api/v1/chats/{chat_id}")


class _ChatMessages:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def list(self, chat_id: int, before_id: Optional[int] = None,
             limit: Optional[int] = None) -> Dict[str, Any]:
        q = self._c._q({"before_id": before_id, "limit": limit})
        return self._c._request_json("GET", f"/api/v1/chats/{chat_id}/messages{q}")

    def add(self, chat_id: int, input: Dict[str, Any]) -> Dict[str, Any]:
        return self._c._request_json(
            "POST", f"/api/v1/chats/{chat_id}/messages", body=input
        )


class _ChatCompletions:
    """Persisted multi-turn generation inside a chat."""

    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def create(self, chat_id: int, input: Optional[Dict[str, Any]] = None) -> Any:
        """Returns parsed JSON, or an SSE event iterator when
        ``input["stream"] is True``."""
        body = dict(input or {})
        streaming = body.get("stream") is True
        if not streaming:
            return self._c._request_json(
                "POST", f"/api/v1/chats/{chat_id}/completions", body=body
            )
        resp = self._c._request(
            "POST",
            f"/api/v1/chats/{chat_id}/completions",
            body=body,
            extra_headers={"Accept": "text/event-stream"},
            stream=True,
        )
        return _sse_stream_events(resp)

    def stream(self, chat_id: int, input: Optional[Dict[str, Any]] = None) -> Iterator[Dict[str, Any]]:
        """Always returns the SSE event iterator."""
        body = dict(input or {})
        body["stream"] = True
        resp = self._c._request(
            "POST",
            f"/api/v1/chats/{chat_id}/completions",
            body=body,
            extra_headers={"Accept": "text/event-stream"},
            stream=True,
        )
        return _sse_stream_events(resp)


class _ToolsAPI:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def list(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/tools")

    def retrieve(self, name: str) -> Dict[str, Any]:
        return self._c._request_json("GET", f"/api/v1/tools/{self._c._seg(name)}")

    def execute(self, name: str, arguments: Optional[Any] = None,
                conversation_id: Optional[int] = None) -> Dict[str, Any]:
        return self._c._request_json(
            "POST", f"/api/v1/tools/{self._c._seg(name)}/execute",
            body={"arguments": arguments if arguments is not None else {},
                  "conversation_id": conversation_id},
        )

    def register(self, input: Dict[str, Any]) -> Dict[str, Any]:
        # define_tool() attaches the executor under "_execute" — never
        # send private keys to the server.
        body = {k: v for k, v in input.items() if not k.startswith("_")}
        return self._c._request_json("POST", "/api/v1/tools/register", body=body)

    def permissions(self, name: str) -> Dict[str, Any]:
        return self._c._request_json(
            "GET", f"/api/v1/tools/{self._c._seg(name)}/permissions"
        )


class _PluginsAPI:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def list(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/plugins")

    def retrieve(self, plugin_id: str) -> Dict[str, Any]:
        return self._c._request_json("GET", f"/api/v1/plugins/{self._c._seg(plugin_id)}")

    def enable(self, plugin_id: str) -> Dict[str, Any]:
        return self._c._request_json(
            "POST", f"/api/v1/plugins/{self._c._seg(plugin_id)}/enable", body={}
        )

    def disable(self, plugin_id: str) -> Dict[str, Any]:
        return self._c._request_json(
            "POST", f"/api/v1/plugins/{self._c._seg(plugin_id)}/disable", body={}
        )

    def delete(self, plugin_id: str) -> None:
        self._c._request("DELETE", f"/api/v1/plugins/{self._c._seg(plugin_id)}")

    def install(self, path: str, overwrite: bool = False) -> Dict[str, Any]:
        """Install a plugin from a local directory or .zip archive.

        The kind is auto-detected: tool (tool.json), pack (pack.json /
        skills/ / tools/), skill (SKILL.md) or MCP connectors (mcp.json).
        """
        return self._c._request_json(
            "POST", "/api/v1/plugins/install",
            body={"path": path, "overwrite": overwrite},
        )

    def install_tool(self, path: str, overwrite: bool = False) -> Dict[str, Any]:
        """Deprecated alias of :meth:`install`."""
        return self.install(path, overwrite)


class _SkillsAPI:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def list(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/skills")

    def retrieve(self, skill_id: str) -> Dict[str, Any]:
        return self._c._request_json("GET", f"/api/v1/skills/{self._c._seg(skill_id)}")


class _McpAPI:
    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def list(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/mcp")

    def add(
        self,
        server_id: str,
        name: str,
        description: str = "",
        config: Optional[Dict[str, Any]] = None,
        enabled: bool = True,
        start: bool = True,
    ) -> Dict[str, Any]:
        """Add a connector. ``config`` accepts
        ``{"transport": "stdio", "command": ..., "args": [...], "env": {...}}``
        or ``{"transport": "http", "url": ..., "headers": {...}}``
        (transport auto-detected). Enabled connectors start immediately.
        """
        return self._c._request_json(
            "POST", "/api/v1/mcp",
            body={
                "id": server_id,
                "name": name,
                "description": description,
                "config": config or {},
                "enabled": enabled,
                "start": start,
            },
        )

    def enable(self, server_id: str) -> Dict[str, Any]:
        return self._c._request_json(
            "POST", f"/api/v1/mcp/{self._c._seg(server_id)}/enable", body={}
        )

    def disable(self, server_id: str) -> Dict[str, Any]:
        return self._c._request_json(
            "POST", f"/api/v1/mcp/{self._c._seg(server_id)}/disable", body={}
        )

    def start(self, server_id: str) -> Dict[str, Any]:
        """(Re)start the live session — handshake + tools/list."""
        return self._c._request_json(
            "POST", f"/api/v1/mcp/{self._c._seg(server_id)}/start", body={}
        )

    def stop(self, server_id: str) -> Dict[str, Any]:
        """Terminate the session (kills the stdio process)."""
        return self._c._request_json(
            "POST", f"/api/v1/mcp/{self._c._seg(server_id)}/stop", body={}
        )

    def status(self, server_id: str) -> Dict[str, Any]:
        """Session state + cached tools for one connector."""
        return self._c._request_json(
            "GET", f"/api/v1/mcp/{self._c._seg(server_id)}/status"
        )

    def delete(self, server_id: str) -> None:
        self._c._request("DELETE", f"/api/v1/mcp/{self._c._seg(server_id)}")


class _DevAPI:
    """Developer platform: stats + request/error logs (``api:status``)."""

    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def stats(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/dev/stats")

    def requests(self, limit: Optional[int] = None) -> Dict[str, Any]:
        q = f"?limit={limit}" if limit else ""
        return self._c._request_json("GET", f"/api/v1/dev/requests{q}")

    def errors(self, limit: Optional[int] = None) -> Dict[str, Any]:
        q = f"?limit={limit}" if limit else ""
        return self._c._request_json("GET", f"/api/v1/dev/errors{q}")


class _KeysAPI:
    """API key management over HTTP (``keys:read`` / ``keys:manage``).

    The full key is returned ONCE by ``create()`` — only its hash is
    persisted server-side.
    """

    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def list(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/keys")

    def create(
        self,
        name: str,
        permissions: Optional[list] = None,
        expires_at: Optional[str] = None,
    ) -> Dict[str, Any]:
        body: Dict[str, Any] = {"name": name}
        if permissions is not None:
            body["permissions"] = permissions
        if expires_at is not None:
            body["expires_at"] = expires_at
        return self._c._request_json("POST", "/api/v1/keys", body=body)

    def revoke(self, key_id: str) -> Dict[str, Any]:
        return self._c._request_json(
            "DELETE", f"/api/v1/keys/{self._c._seg(key_id)}"
        )


class _MarketplaceAPI:
    """Plugin marketplace catalog (``plugins:read`` / ``plugins:manage``).

    Catalog entries come from ``data/plugins/catalog.json`` plus every
    declared remote; installs resolve ``depends_on`` recursively and
    verify ``source.sha256`` when the catalog declares it.
    """

    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def catalog(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/marketplace/catalog")

    def updates(self) -> Dict[str, Any]:
        return self._c._request_json("GET", "/api/v1/marketplace/updates")

    def install(self, plugin_id: str) -> Dict[str, Any]:
        return self._c._request_json(
            "POST",
            f"/api/v1/marketplace/install/{self._c._seg(plugin_id)}",
        )


class _StorageAPI:
    """Per-plugin private JSON storage (``plugin_storage/{id}/{key}.json``)."""

    def __init__(self, client: AuralyneClient) -> None:
        self._c = client

    def _base(self, plugin_id: str) -> str:
        return f"/api/v1/plugins/{self._c._seg(plugin_id)}/storage"

    def get(self, plugin_id: str, key: str) -> Any:
        """Returns the stored JSON value (the API envelope is unwrapped)."""
        env = self._c._request_json(
            "GET", f"{self._base(plugin_id)}/{self._c._seg(key)}"
        )
        return env.get("value") if isinstance(env, dict) else env

    def put(self, plugin_id: str, key: str, value: Any) -> Dict[str, Any]:
        return self._c._request_json(
            "PUT", f"{self._base(plugin_id)}/{self._c._seg(key)}",
            body={"value": value},
        )

    def delete(self, plugin_id: str, key: str) -> None:
        self._c._request("DELETE", f"{self._base(plugin_id)}/{self._c._seg(key)}")

    def list(self, plugin_id: str) -> Dict[str, Any]:
        return self._c._request_json("GET", self._base(plugin_id))


def define_tool(
    name: str,
    description: str,
    parameters: Dict[str, Any],
    execute: Any = None,
) -> Dict[str, Any]:
    """Declare an external tool for ``tools.register()``.

    Auralyne only *declares* the tool (``executable: false``) — the model
    emits a ``tool_calls`` response and YOUR code runs ``execute``
    (OpenAI function-calling contract).

    Returns a dict with ``name``/``description``/``parameters`` plus the
    ``execute`` callable attached under ``"_execute"`` for convenience.
    """
    tool: Dict[str, Any] = {
        "name": name,
        "description": description,
        "parameters": parameters,
    }
    if execute is not None:
        tool["_execute"] = execute
    return tool

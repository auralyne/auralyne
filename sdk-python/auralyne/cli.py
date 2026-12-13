"""``auralyne`` command-line client for the Auralyne local API.

Zero-dependency (stdlib ``argparse`` + the ``auralyne`` SDK). Auth via
``AURALYNE_API_KEY`` / ``--api-key``, server via ``AURALYNE_BASE_URL`` /
``--base-url`` (default ``http://127.0.0.1:8787``).

Examples::

    auralyne status
    auralyne chat "Hello!" --stream
    auralyne tools list
    auralyne plugins install ./my-tool --overwrite
    auralyne marketplace catalog
    auralyne keys create "ci bot" --scopes models:use,chats:read
    auralyne plugin init ./my-plugin --kind pack
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path
from typing import Any, Dict, List, Optional

from .client import AuralyneClient
from .errors import AuralyneAPIError


def _client(args: argparse.Namespace) -> AuralyneClient:
    key = args.api_key or os.environ.get("AURALYNE_API_KEY")
    base = args.base_url or os.environ.get("AURALYNE_BASE_URL") or "http://127.0.0.1:8787"
    if not key:
        print("error: no API key — set AURALYNE_API_KEY or pass --api-key", file=sys.stderr)
        sys.exit(2)
    return AuralyneClient(api_key=key, base_url=base)


def _data(resp: Any) -> Any:
    """Unwrap {"object":"list","data":[...]} envelopes for display."""
    if isinstance(resp, dict) and resp.get("object") == "list" and "data" in resp:
        return resp["data"]
    return resp


def _emit(obj: Any, as_json: bool) -> None:
    if as_json:
        print(json.dumps(obj, indent=2, ensure_ascii=False, default=str))
        return
    rows = obj if isinstance(obj, list) else [obj]
    if not rows:
        print("(empty)")
        return
    for row in rows:
        if isinstance(row, dict):
            parts = []
            for k in ("id", "name", "kind", "type", "version", "status", "state",
                      "enabled", "installed", "update_available", "model", "title",
                      "role", "code", "message", "summary", "service", "api_version",
                      "model_loaded", "runtime", "uptime_secs"):
                v = row.get(k)
                if v not in (None, ""):
                    parts.append(f"{k}={v}")
            desc = row.get("description") or row.get("content")
            tail = ""
            if isinstance(desc, str) and 0 < len(desc) < 80:
                tail = f" — {desc[:77]}{'…' if len(desc) > 77 else ''}"
            print("  ".join(parts) + tail if parts else json.dumps(row, default=str))
        else:
            print(row)


def _slugify(name: str) -> str:
    import re
    s = re.sub(r"[^a-z0-9]+", "_", name.lower()).strip("_")
    return s or "my_plugin"


def _plugin_init(args: argparse.Namespace) -> None:
    kind = args.kind or "tool"
    name = args.name or Path(args.dir).name
    pid = _slugify(name)
    desc = args.description or f"{name} — Auralyne plugin"
    base = Path(args.dir)

    templates: Dict[str, List[tuple]] = {
        "tool": [
            ("tool.json", {
                "id": pid, "name": name, "description": desc, "version": "0.1.0",
                "author": "", "enabled": True, "ask_safe": False, "timeout_ms": 30000,
                "parameters": {"type": "object", "properties": {},
                               "additionalProperties": True},
                "command": "echo %AURALYNE_TOOL_ARGS%",
            }),
            ("scripts/run.ps1",
             f"# args arrive as JSON in $env:AURALYNE_TOOL_ARGS\n"
             f"Write-Output 'hello from {pid}'\n"),
        ],
        "skill": [
            ("SKILL.md",
             f"---\nname: {pid}\ndescription: {desc}\nversion: 0.1.0\nauthor: \n---\n\n"
             f"# {name}\n\nDescribe what this skill does.\n"),
        ],
        "pack": [
            ("pack.json", {"id": pid, "name": name, "description": desc,
                           "version": "0.1.0", "author": ""}),
            (f"skills/{pid}_skill/SKILL.md",
             f"---\nname: {pid}-skill\ndescription: {desc}\nversion: 0.1.0\n---\n\n# {name}\n"),
            (f"tools/{pid}_tool/tool.json",
             {"id": f"{pid}_tool", "name": f"{name} tool", "description": desc,
              "version": "0.1.0", "command": "echo %AURALYNE_TOOL_ARGS%"}),
            ("mcp.json",
             {"id": f"{pid}-server", "name": f"{name} MCP", "description": desc,
              "enabled": True,
              "config": {"command": "npx",
                         "args": ["-y", "@modelcontextprotocol/server-filesystem", "."]}}),
        ],
        "mcp": [
            ("mcp.json",
             {"id": f"{pid}-server", "name": name, "description": desc,
              "enabled": True,
              "config": {"command": "npx",
                         "args": ["-y", "@modelcontextprotocol/server-filesystem", "."]}}),
        ],
    }
    files = templates.get(kind)
    if files is None:
        print(f"error: unknown kind '{kind}' — use tool|skill|pack|mcp", file=sys.stderr)
        sys.exit(2)
    for rel, content in files:
        p = base / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        if p.exists():
            print(f"skip (exists): {p}")
            continue
        if isinstance(content, str):
            p.write_text(content, encoding="utf-8")
        else:
            p.write_text(json.dumps(content, indent=2, ensure_ascii=False) + "\n",
                         encoding="utf-8")
        print(f"created {p}")
    print(f"\nPlugin '{pid}' scaffolded ({kind}). Install with:")
    print(f"  auralyne plugins install \"{args.dir}\"")


def main(argv: Optional[List[str]] = None) -> None:
    p = argparse.ArgumentParser(
        prog="auralyne",
        description="Auralyne API CLI — auth via AURALYNE_API_KEY / --api-key",
    )
    p.add_argument("--api-key", "-k", default=None)
    p.add_argument("--base-url", "-u", default=None)
    p.add_argument("--json", action="store_true", help="raw JSON output")
    sub = p.add_subparsers(dest="cmd", required=True)

    sub.add_parser("health")
    sub.add_parser("status")

    pm = sub.add_parser("models"); pm.add_argument("action", nargs="?", default="list")
    pm.add_argument("id", nargs="?")
    pr = sub.add_parser("runtime"); pr.add_argument("action", nargs="?", default="status")

    pc = sub.add_parser("chat")
    pc.add_argument("message", nargs="*", default=[])
    pc.add_argument("--model", "-m", default=None)
    pc.add_argument("--system", "-s", default=None)
    pc.add_argument("--stream", action="store_true")

    pch = sub.add_parser("chats"); pch.add_argument("action", nargs="?", default="list")
    pch.add_argument("id", nargs="?")

    pt = sub.add_parser("tools"); pt.add_argument("action", nargs="?", default="list")
    pt.add_argument("name", nargs="?")
    pt.add_argument("--args", default="{}")

    pp = sub.add_parser("plugins"); pp.add_argument("action", nargs="?", default="list")
    pp.add_argument("id", nargs="?")
    pp.add_argument("--overwrite", action="store_true")

    psk = sub.add_parser("skills"); psk.add_argument("action", nargs="?", default="list")

    pmcp = sub.add_parser("mcp"); pmcp.add_argument("action", nargs="?", default="list")
    pmcp.add_argument("id", nargs="?")

    pmp = sub.add_parser("marketplace")
    pmp.add_argument("action", nargs="?", default="catalog")
    pmp.add_argument("id", nargs="?")

    pd = sub.add_parser("dev"); pd.add_argument("action", nargs="?", default="stats")
    pd.add_argument("n", nargs="?", type=int, default=None)

    pk = sub.add_parser("keys"); pk.add_argument("action", nargs="?", default="list")
    pk.add_argument("name", nargs="?")
    pk.add_argument("--scopes", default=None)

    ps = sub.add_parser("storage")
    ps.add_argument("action", choices=["get", "put", "list", "delete"], nargs="?")
    ps.add_argument("plugin", nargs="?")
    ps.add_argument("key", nargs="?")
    ps.add_argument("value", nargs="?")

    pi = sub.add_parser("plugin"); pi.add_argument("action", nargs="?", default="init")
    pi.add_argument("dir", nargs="?")
    pi.add_argument("--kind", default=None, choices=["tool", "skill", "pack", "mcp"])
    pi.add_argument("--name", default=None)
    pi.add_argument("--description", default=None)

    args = p.parse_args(argv)

    if args.cmd == "plugin":
        if args.action == "init":
            if not args.dir:
                print("error: plugin init <dir> --kind <kind>", file=sys.stderr)
                sys.exit(2)
            _plugin_init(args)
            return
        print(f"error: unknown plugin action '{args.action}'", file=sys.stderr)
        sys.exit(2)

    if args.cmd == "health":
        _emit(_client(args).health(), args.json)
        return

    c = _client(args)

    try:
        if args.cmd == "status":
            _emit(c.status(), args.json)
        elif args.cmd == "models":
            if args.action == "load":
                _emit(c.models.load(args.id), args.json)
            elif args.action == "unload":
                _emit(c.models.unload(args.id), args.json)
            else:
                _emit(_data(c.models.list()), args.json)
        elif args.cmd == "runtime":
            _emit(c.runtime.hardware() if args.action == "hardware" else c.runtime.status(),
                  args.json)
        elif args.cmd == "chat":
            messages = []
            if args.system:
                messages.append({"role": "system", "content": args.system})
            messages.append({"role": "user", "content": " ".join(args.message)})
            req = {"model": args.model or "default", "messages": messages}
            if args.stream:
                for ev in c.openai.chat.completions.stream(req):
                    if ev.get("type") != "chunk":
                        continue
                    ch = (ev.get("chunk") or {}).get("choices") or []
                    d = ch[0].get("delta", {}).get("content") if ch else None
                    if d:
                        sys.stdout.write(d)
                print()
            else:
                r = c.openai.chat.completions.create(req)
                content = ((r.get("choices") or [{}])[0].get("message") or {}).get("content")
                _emit(r if args.json else (content if content is not None else r), args.json)
        elif args.cmd == "chats":
            if args.action == "messages" and args.id:
                _emit(_data(c.chats.messages.list(int(args.id))), args.json)
            else:
                _emit(_data(c.chats.list()), args.json)
        elif args.cmd == "tools":
            if args.action == "execute" and args.name:
                _emit(c.tools.execute(args.name, json.loads(args.args)), args.json)
            else:
                _emit(_data(c.tools.list()), args.json)
        elif args.cmd == "plugins":
            if args.action in ("enable", "disable", "delete") and args.id:
                fn = getattr(c.plugins, args.action)
                _emit(fn(args.id), args.json)
            elif args.action == "install" and args.id:
                _emit(c.plugins.install(args.id, overwrite=args.overwrite), args.json)
            else:
                _emit(_data(c.plugins.list()), args.json)
        elif args.cmd == "skills":
            _emit(_data(c.skills.list()), args.json)
        elif args.cmd == "mcp":
            if args.action in ("status", "start", "stop", "enable", "disable", "delete") and args.id:
                fn = getattr(c.mcp, args.action)
                _emit(fn(args.id), args.json)
            else:
                _emit(_data(c.mcp.list()), args.json)
        elif args.cmd == "marketplace":
            if args.action == "updates":
                _emit(_data(c.marketplace.updates()), args.json)
            elif args.action == "install" and args.id:
                _emit(c.marketplace.install(args.id), args.json)
            else:
                _emit(_data(c.marketplace.catalog()), args.json)
        elif args.cmd == "dev":
            if args.action == "requests":
                _emit(_data(c.dev.requests(args.n)), args.json)
            elif args.action == "errors":
                _emit(_data(c.dev.errors(args.n)), args.json)
            else:
                _emit(c.dev.stats(), args.json)
        elif args.cmd == "keys":
            if args.action == "create":
                scopes = [s.strip() for s in args.scopes.split(",")] if args.scopes else None
                _emit(c.keys.create(args.name or "cli key", permissions=scopes), args.json)
            elif args.action == "revoke" and args.name:
                _emit(c.keys.revoke(args.name), args.json)
            else:
                _emit(_data(c.keys.list()), args.json)
        elif args.cmd == "storage":
            if args.action == "get":
                _emit(c.storage.get(args.plugin, args.key), args.json)
            elif args.action == "put":
                _emit(c.storage.put(args.plugin, args.key, json.loads(args.value or "null")),
                      args.json)
            elif args.action == "delete":
                c.storage.delete(args.plugin, args.key)
                print("deleted")
            else:
                _emit(_data(c.storage.list(args.plugin)), args.json)
        else:
            p.error(f"unknown command '{args.cmd}'")
    except AuralyneAPIError as e:
        print(f"error: {e.code}: {e.message}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()

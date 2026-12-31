"""Status overview: API health, models, runtime, hardware.

Usage:
    set AURALYNE_API_KEY=aur_...
    python examples/status_overview.py
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
except Exception:
    pass

from auralyne import AuralyneClient, AuralyneAPIError  # noqa: E402


def main() -> int:
    api_key = os.environ.get("AURALYNE_API_KEY")
    if not api_key:
        print("Set AURALYNE_API_KEY first")
        return 1
    client = AuralyneClient(
        api_key=api_key,
        base_url=os.environ.get("AURALYNE_BASE_URL", "http://127.0.0.1:8787"),
    )

    health = client.health()
    print(f"API      : {health['service']} v{health['version']} (up {health['uptime_secs']}s)")

    try:
        status = client.status()
        srv = status.get("server", {})
        print(f"Server   : {srv.get('host')}:{srv.get('port')} "
              f"(LAN={'yes' if srv.get('allow_lan') else 'no'}, key={srv.get('key_name')!r})")
        print(f"Model    : {'loaded' if status.get('model_loaded') else 'none loaded'}")
    except AuralyneAPIError as e:
        print(f"Status   : {e.code} — {e}")

    models = client.models.list()
    print(f"\nModels ({len(models['data'])} installed):")
    for m in models["data"]:
        size_gb = m.get("size_bytes", 0) / 1e9
        caps = m.get("capabilities") or {}
        flags = "".join(k[0].upper() for k, v in caps.items() if v)
        loaded = " <-- loaded" if m.get("loaded") else ""
        print(f"  - {m.get('name', m.get('id'))}  {size_gb:.1f} GB  [{flags or '-'}]{loaded}")

    try:
        rt = client.runtime.status()
        print(f"\nRuntime  : engine={rt.get('engine')} running={rt.get('server_running')} "
              f"ctx={rt.get('context_size')} in_flight={rt.get('in_flight_requests')}")
    except AuralyneAPIError as e:
        print(f"Runtime  : {e.code} — {e}")

    try:
        hw = client.runtime.hardware()
        gpus = hw.get("gpus") or []
        print(f"Hardware : RAM={hw.get('system_ram_gb')} GB, GPUs={len(gpus)}")
        for g in gpus[:4]:
            name = g.get("name") or g.get("device_name") or str(g)[:60]
            print(f"           - {name}")
    except AuralyneAPIError as e:
        print(f"Hardware : {e.code} — {e}")

    skills = client.skills.list()
    print(f"\nSkills   : {len(skills.get('data', []))} available")
    mcp = client.mcp.list()
    print(f"MCP      : {len(mcp.get('data', []))} configured")
    return 0


if __name__ == "__main__":
    sys.exit(main())

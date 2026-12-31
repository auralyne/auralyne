"""Tool calling demo: built-in tools + external tool declaration.

Shows three things:
  1. Listing tools Auralyne exposes.
  2. Executing a built-in tool directly.
  3. Registering an EXTERNAL tool and running the OpenAI function-calling
     loop yourself (Auralyne declares, you execute).

Usage:
    set AURALYNE_API_KEY=aur_...
    python examples/tool_demo.py
"""

import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
except Exception:
    pass

from auralyne import AuralyneClient, define_tool  # noqa: E402


def get_weather(city: str) -> dict:
    """Fake weather lookup — replace with a real API call."""
    return {"city": city, "temp_c": 21, "condition": "sunny"}


def main() -> int:
    api_key = os.environ.get("AURALYNE_API_KEY")
    if not api_key:
        print("Set AURALYNE_API_KEY first")
        return 1
    client = AuralyneClient(
        api_key=api_key,
        base_url=os.environ.get("AURALYNE_BASE_URL", "http://127.0.0.1:8787"),
    )

    # 1. What tools exist?
    tools = client.tools.list()["data"]
    builtin = [t for t in tools if t.get("source") == "builtin"]
    plugin = [t for t in tools if t.get("source") == "plugin"]
    external = [t for t in tools if t.get("source") == "external"]
    print(f"Tools: {len(builtin)} builtin, {len(plugin)} plugin, {len(external)} external")

    # 2. Execute a built-in directly.
    info = client.tools.execute("get_system_info", {})
    result = info.get("result", {})
    if isinstance(result, str):
        try:
            result = json.loads(result)
        except json.JSONDecodeError:
            pass
    print("\nget_system_info →", json.dumps(result)[:300])

    # 3. External tool + OpenAI function-calling loop.
    weather = define_tool(
        name="get_weather",
        description="Get the current weather for a city",
        parameters={
            "type": "object",
            "properties": {"city": {"type": "string", "description": "City name"}},
            "required": ["city"],
        },
        execute=lambda args: get_weather(args.get("city", "?")),
    )
    try:
        client.tools.register(weather)
        print("\nRegistered external tool 'get_weather'")
    except Exception as e:
        print(f"\nRegister skipped/failed: {e}")

    messages = [
        {"role": "system", "content": "You are helpful. Use tools when needed."},
        {"role": "user", "content": "What's the weather in Paris? Use the tool."},
    ]
    openai_tools = [{
        "type": "function",
        "function": {
            "name": weather["name"],
            "description": weather["description"],
            "parameters": weather["parameters"],
        },
    }]

    # Function-calling loop (max 3 rounds).
    for round_no in range(3):
        resp = client.openai.chat.completions.create({
            "model": "default",
            "messages": messages,
            "tools": openai_tools,
            "tool_choice": "auto",
            "max_tokens": 4000,
        })
        msg = resp["choices"][0]["message"]
        tool_calls = msg.get("tool_calls") or []
        if not tool_calls:
            print(f"\nFinal answer: {msg.get('content') or msg.get('reasoning_content', '')[:300]}")
            break
        # Echo the assistant turn (with tool_calls) back into history.
        messages.append({
            "role": "assistant",
            "content": msg.get("content") or "",
            "tool_calls": tool_calls,
        })
        for tc in tool_calls:
            fn = tc["function"]
            args = json.loads(fn.get("arguments") or "{}")
            print(f"\n[tool_call] {fn['name']}({json.dumps(args)})")
            if fn["name"] == "get_weather":
                output = weather["_execute"](args)
            else:
                output = {"error": f"unknown tool {fn['name']}"}
            print(f"[tool_result] {json.dumps(output)}")
            messages.append({
                "role": "tool",
                "tool_call_id": tc["id"],
                "content": json.dumps(output),
            })
    return 0


if __name__ == "__main__":
    sys.exit(main())

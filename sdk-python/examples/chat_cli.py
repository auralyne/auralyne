"""Interactive chat with Auralyne — persisted multi-turn conversation.

Usage:
    set AURALYNE_API_KEY=aur_...   (Windows)
    export AURALYNE_API_KEY=aur_... (Linux/macOS)
    python examples/chat_cli.py [--new] [--no-stream]

Requires the Auralyne app running with the API enabled
(Settings → Auralyne API).
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
except Exception:
    pass

from auralyne import AuralyneClient, AuralyneAPIError  # noqa: E402


def main() -> int:
    parser = argparse.ArgumentParser(description="Auralyne chat CLI")
    parser.add_argument("--new", action="store_true", help="start a new conversation")
    parser.add_argument("--no-stream", action="store_true", help="disable streaming")
    parser.add_argument("--chat-id", type=int, default=None, help="resume a chat id")
    args = parser.parse_args()

    api_key = os.environ.get("AURALYNE_API_KEY")
    if not api_key:
        print("Set AURALYNE_API_KEY first (Settings → Auralyne API → New key)")
        return 1

    base_url = os.environ.get("AURALYNE_BASE_URL", "http://127.0.0.1:8787")
    client = AuralyneClient(api_key=api_key, base_url=base_url)

    try:
        client.health()
    except AuralyneAPIError as e:
        print(f"Cannot reach Auralyne API: {e}")
        return 1

    chat_id = args.chat_id
    if chat_id is None or args.new:
        chat = client.chats.create({"title": "CLI chat"})
        chat_id = chat["id"]
        print(f"[new conversation #{chat_id}]")
    else:
        print(f"[resuming conversation #{chat_id}]")

    print("Type 'exit' or Ctrl+C to quit.\n")
    while True:
        try:
            user = input("you> ").strip()
        except (EOFError, KeyboardInterrupt):
            print()
            break
        if not user or user.lower() in {"exit", "quit"}:
            break

        if args.no_stream:
            result = client.chats.completions.create(chat_id, {"content": user})
            msg = (result.get("choices") or [{}])[0].get("message", {})
            content = msg.get("content") or ""
            reasoning = msg.get("reasoning_content") or ""
            if reasoning:
                print(f"  (thinking) {reasoning[:200]}{'...' if len(reasoning) > 200 else ''}")
            print(f"ai> {content}\n")
        else:
            print("ai> ", end="", flush=True)
            reasoning_parts = []
            for ev in client.chats.completions.stream(chat_id, {"content": user}):
                if ev["type"] == "chunk":
                    delta = ev["chunk"].get("choices", [{}])[0].get("delta", {})
                    if delta.get("reasoning_content"):
                        reasoning_parts.append(delta["reasoning_content"])
                    if delta.get("content"):
                        print(delta["content"], end="", flush=True)
                elif ev["type"] == "done" and "done" in ev:
                    print()
                    if ev["done"].get("truncated"):
                        print("  [warning: reply truncated by accumulator cap]")
            if reasoning_parts:
                r = "".join(reasoning_parts)
                print(f"  (reasoning: {r[:120]}{'...' if len(r) > 120 else ''})")
            print()

    print(f"Conversation #{chat_id} saved — resume with --chat-id {chat_id}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

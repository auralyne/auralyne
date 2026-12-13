"""Auralyne Python SDK — client for the Auralyne local API.

Quick start::

    from auralyne import AuralyneClient

    auralyne = AuralyneClient(api_key="aur_...", base_url="http://127.0.0.1:8787")

    # OpenAI-compatible
    reply = auralyne.openai.chat.completions.create({
        "model": "default",
        "messages": [{"role": "user", "content": "Hello!"}],
    })

    # Native persisted conversation
    chat = auralyne.chats.create({"title": "My bot"})
    auralyne.chats.completions.create(chat["id"], {"content": "Hi there"})

    # Streaming
    for ev in auralyne.chats.completions.stream(chat["id"], {"content": "Tell me more"}):
        if ev["type"] == "chunk":
            delta = ev["chunk"].get("choices", [{}])[0].get("delta", {}).get("content")
            if delta:
                print(delta, end="", flush=True)
"""

from .client import AuralyneClient, define_tool
from .errors import AuralyneAPIError, is_engine_busy
from .types import (
    AuralyneDoneEvent,
    ApiStatusResponse,
    Chat,
    ChatMessage,
    CompletionInput,
    CompletionResult,
    DiscoveredModel,
    ExecuteToolResult,
    HardwareStatus,
    HealthResponse,
    LoadModelResponse,
    McpServerConfig,
    OpenAIChatCompletionRequest,
    OpenAIChatMessage,
    PluginEntry,
    RegisterToolInput,
    RuntimeStatus,
    SkillSummary,
    ToolDefinition,
)

__all__ = [
    "AuralyneClient",
    "AuralyneAPIError",
    "is_engine_busy",
    "define_tool",
    "AuralyneDoneEvent",
    "ApiStatusResponse",
    "Chat",
    "ChatMessage",
    "CompletionInput",
    "CompletionResult",
    "DiscoveredModel",
    "ExecuteToolResult",
    "HardwareStatus",
    "HealthResponse",
    "LoadModelResponse",
    "McpServerConfig",
    "OpenAIChatCompletionRequest",
    "OpenAIChatMessage",
    "PluginEntry",
    "RegisterToolInput",
    "RuntimeStatus",
    "SkillSummary",
    "ToolDefinition",
]

__version__ = "0.1.0"

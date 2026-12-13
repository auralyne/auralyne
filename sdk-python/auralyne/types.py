"""Typed(ish) payloads for the Auralyne API.

The API returns plain JSON; these TypedDicts document the shapes without
adding runtime overhead. All fields are optional-tolerant — treat them as
documentation, access via .get() when unsure.
"""

from typing import Any, Dict, List, Optional, TypedDict


class ErrorBody(TypedDict, total=False):
    code: str
    message: str
    details: Any


class HealthResponse(TypedDict):
    status: str
    service: str
    version: str
    uptime_secs: int


class ApiStatusResponse(TypedDict, total=False):
    service: str
    api_version: str
    app_version: str
    uptime_secs: int
    runtime: str
    model_loaded: bool
    server: Dict[str, Any]


class ModelCapabilities(TypedDict, total=False):
    vision: bool
    tools: bool
    embedding: bool


class DiscoveredModel(TypedDict, total=False):
    id: str
    object: str
    name: str
    path: str
    size_bytes: int
    format: str
    quantization: str
    capabilities: ModelCapabilities
    loaded: bool
    server_running: bool


class LoadModelResponse(TypedDict, total=False):
    status: str
    model: str
    server_running: bool
    lazy_start: bool


class RuntimeStatus(TypedDict, total=False):
    engine: str
    server_running: bool
    compatible_server: bool
    loaded_model: str
    context_size: int
    in_flight_requests: int
    base_url: str
    fit: Any


class HardwareStatus(TypedDict, total=False):
    gpus: List[Any]
    system_ram_gb: float
    loaded_model: str
    runtime_stats: Any


class Chat(TypedDict, total=False):
    id: int
    object: str
    title: str
    model: str
    created_at: str
    updated_at: str
    tools_enabled: bool
    workspace_id: Optional[int]
    message_count: int


class ChatMessage(TypedDict, total=False):
    id: int
    object: str
    conversation_id: int
    role: str
    content: str
    reasoning_content: Optional[str]
    tool_call_id: Optional[str]
    created_at: str


class CompletionInput(TypedDict, total=False):
    """Extra keys are forwarded verbatim to the engine."""
    content: Optional[str]
    stream: bool
    temperature: float
    top_p: float
    max_tokens: int
    stop: List[str]
    presence_penalty: float
    frequency_penalty: float
    seed: int


class CompletionResult(TypedDict, total=False):
    id: str
    object: str
    choices: List[Dict[str, Any]]
    usage: Dict[str, int]
    auralyne: Dict[str, Any]


class AuralyneDoneEvent(TypedDict, total=False):
    conversation_id: int
    truncated: bool


class ToolDefinition(TypedDict, total=False):
    name: str
    description: str
    parameters: Dict[str, Any]
    source: str
    executable: bool
    registered_at: str


class ExecuteToolResult(TypedDict, total=False):
    tool: str
    conversation_id: int
    result: Any


class RegisterToolInput(TypedDict):
    name: str
    description: str
    parameters: Dict[str, Any]


class PluginEntry(TypedDict, total=False):
    id: str
    name: str
    type: str
    enabled: bool
    version: str
    description: str


class SkillSummary(TypedDict, total=False):
    id: str
    name: str
    description: str


class McpServerConfig(TypedDict, total=False):
    id: str
    name: str
    command: str
    args: List[str]
    env: Dict[str, str]
    url: str
    enabled: bool


class OpenAIChatMessage(TypedDict, total=False):
    role: str
    content: Any
    name: str
    tool_call_id: str
    tool_calls: List[Dict[str, Any]]


class OpenAIChatCompletionRequest(TypedDict, total=False):
    model: str
    messages: List[OpenAIChatMessage]
    stream: bool
    temperature: float
    top_p: float
    max_tokens: int
    max_completion_tokens: int
    stop: Any
    presence_penalty: float
    frequency_penalty: float
    seed: int
    response_format: Dict[str, Any]
    tools: List[Dict[str, Any]]
    tool_choice: Any

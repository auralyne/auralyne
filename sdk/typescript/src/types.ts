/**
 * Types for the Auralyne native API (/api/v1) and the OpenAI-compatible
 * surface (/v1). Shapes mirror docs/AURALYNE_API.md.
 */

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

export interface AuralyneErrorBody {
  error: {
    code: string;
    message: string;
    details?: unknown;
  };
}

// ---------------------------------------------------------------------------
// Status / health
// ---------------------------------------------------------------------------

export interface HealthResponse {
  status: string;
  service: string;
  version: string;
  uptime_secs: number;
}

export interface ApiStatusResponse {
  service: string;
  api_version: string;
  app_version: string;
  uptime_secs: number;
  runtime: string;
  model_loaded: boolean;
  server: {
    host: string;
    port: number;
    allow_lan: boolean;
    authenticated: boolean;
    key_name: string;
  };
}

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

export interface ModelCapabilities {
  vision?: boolean;
  tools?: boolean;
  embedding?: boolean;
}

export interface DiscoveredModel {
  id: string;
  object: "model";
  name: string;
  path: string;
  size_bytes: number;
  format: string;
  quantization?: string;
  capabilities?: ModelCapabilities;
  loaded: boolean;
  server_running: boolean;
}

export interface LoadModelResponse {
  status: string;
  model: string;
  server_running: boolean;
  lazy_start: boolean;
}

export interface RuntimeStatus {
  engine: string;
  server_running: boolean;
  compatible_server: boolean;
  loaded_model: string;
  context_size: number;
  in_flight_requests: number;
  base_url: string;
  fit?: unknown;
}

export interface HardwareStatus {
  gpus: unknown[];
  system_ram_gb: number;
  loaded_model: string;
  runtime_stats?: unknown;
}

// ---------------------------------------------------------------------------
// Chats & messages
// ---------------------------------------------------------------------------

export interface Chat {
  id: number;
  object: "chat";
  title: string;
  model: string;
  created_at: string;
  updated_at: string;
  tools_enabled: boolean;
  workspace_id?: number | null;
  message_count: number;
}

export interface ChatMessage {
  id: number;
  object: "message";
  conversation_id: number;
  role: "user" | "assistant" | "system" | "tool" | "developer" | string;
  content: string;
  reasoning_content?: string | null;
  tool_call_id?: string | null;
  created_at: string;
}

export interface CreateChatInput {
  title?: string;
  model?: string;
}

export interface UpdateChatInput {
  title?: string;
  model?: string;
  tools_enabled?: boolean;
}

export interface AddMessageInput {
  role: "user" | "assistant" | "system" | "tool" | "developer";
  content: string;
  reasoning_content?: string;
  tool_call_id?: string;
}

export interface CompletionInput {
  /** Persisted as a user message before generation. Omit to continue
   *  an existing conversation as-is. */
  content?: string;
  stream?: boolean;
  temperature?: number;
  top_p?: number;
  max_tokens?: number;
  stop?: string[];
  presence_penalty?: number;
  frequency_penalty?: number;
  seed?: number;
  /** Any extra fields are forwarded verbatim to the engine. */
  [key: string]: unknown;
}

export interface CompletionResult {
  id?: string;
  object?: string;
  choices?: Array<{
    index: number;
    message?: {
      role: string;
      content: string;
      reasoning_content?: string;
      tool_calls?: unknown[];
    };
    finish_reason?: string;
  }>;
  usage?: {
    prompt_tokens: number;
    completion_tokens: number;
    total_tokens: number;
  };
  auralyne?: {
    conversation_id: number;
    assistant_message?: { id: number };
    [k: string]: unknown;
  };
  [k: string]: unknown;
}

/** Terminal SSE event emitted by Auralyne after a streamed completion. */
export interface AuralyneDoneEvent {
  conversation_id: number;
  /** True when the internal accumulator hit its cap and the persisted
   *  reply may be truncated. */
  truncated?: boolean;
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

export interface ToolDefinition {
  name: string;
  description: string;
  parameters: Record<string, unknown>;
  source: "builtin" | "plugin" | "external" | string;
  executable: boolean;
  registered_at?: string;
  [k: string]: unknown;
}

export interface ExecuteToolResult {
  tool: string;
  conversation_id: number;
  result: unknown;
}

export interface RegisterToolInput {
  name: string;
  description: string;
  /** JSON Schema — must be an object schema ("type": "object"). */
  parameters: Record<string, unknown>;
}

// ---------------------------------------------------------------------------
// Plugins / skills / MCP / storage
// ---------------------------------------------------------------------------

export interface PluginEntry {
  id: string;
  name: string;
  /** Unified kind: "tool" | "pack" | "skill" | "mcp". */
  kind?: "tool" | "pack" | "skill" | "mcp" | string;
  /** Legacy alias of `kind` kept for older servers. */
  type?: "tool" | "pack" | "skill" | "mcp" | string;
  enabled: boolean;
  version?: string;
  description?: string;
  /** Pack only: installed component counts. */
  components?: { skills?: number; tools?: number; mcp?: number };
  [k: string]: unknown;
}

export interface MarketplaceEntry {
  id: string;
  name: string;
  kind: "tool" | "pack" | "skill" | "mcp" | string;
  version: string;
  description?: string;
  author?: string;
  installed: boolean;
  installed_version?: string;
  update_available?: boolean;
  depends_on?: string[];
  /** "local" for catalog.json entries, the remote URL otherwise. */
  origin?: string;
  source_label?: string;
  [k: string]: unknown;
}

export interface SkillSummary {
  id: string;
  name: string;
  description?: string;
  [k: string]: unknown;
}

export interface McpServerConfig {
  id: string;
  name?: string;
  command?: string;
  args?: string[];
  env?: Record<string, string>;
  url?: string;
  enabled?: boolean;
  [k: string]: unknown;
}

// ---------------------------------------------------------------------------
// OpenAI-compatible surface
// ---------------------------------------------------------------------------

export interface OpenAIChatMessage {
  role: "system" | "user" | "assistant" | "tool" | "developer";
  content: string | Array<{ type: string; [k: string]: unknown }> | null;
  name?: string;
  tool_call_id?: string;
  tool_calls?: Array<{
    id: string;
    type: "function";
    function: { name: string; arguments: string };
  }>;
}

export interface OpenAIChatCompletionRequest {
  model?: string;
  messages: OpenAIChatMessage[];
  stream?: boolean;
  temperature?: number;
  top_p?: number;
  max_tokens?: number;
  max_completion_tokens?: number;
  stop?: string | string[];
  presence_penalty?: number;
  frequency_penalty?: number;
  seed?: number;
  response_format?: Record<string, unknown>;
  tools?: Array<{
    type: "function";
    function: {
      name: string;
      description?: string;
      parameters?: Record<string, unknown>;
    };
  }>;
  tool_choice?: "none" | "auto" | "required" | Record<string, unknown>;
  [k: string]: unknown;
}

export interface OpenAIModel {
  id: string;
  object: "model";
  created: number;
  owned_by: string;
}

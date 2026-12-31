export { AuralyneClient } from "./client.js";
export type {
  AuralyneClientOptions,
  NativeStreamEvent,
  OpenAIStreamEvent,
} from "./client.js";
export { AuralyneApiError, isEngineBusy } from "./errors.js";
export { defineTool } from "./client.js";
export type { ToolDeclaration } from "./client.js";
export type {
  AddMessageInput,
  AuralyneDoneEvent,
  AuralyneErrorBody,
  ApiStatusResponse,
  Chat,
  ChatMessage,
  CompletionInput,
  CompletionResult,
  CreateChatInput,
  DiscoveredModel,
  ExecuteToolResult,
  HardwareStatus,
  HealthResponse,
  LoadModelResponse,
  McpServerConfig,
  ModelCapabilities,
  OpenAIChatCompletionRequest,
  OpenAIChatMessage,
  OpenAIModel,
  PluginEntry,
  RegisterToolInput,
  RuntimeStatus,
  SkillSummary,
  ToolDefinition,
  UpdateChatInput,
} from "./types.js";

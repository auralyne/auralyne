import { ensureOk } from "./errors.js";
import { iterateSse, SseEvent } from "./sse.js";
import type {
  AddMessageInput,
  AuralyneDoneEvent,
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
  MarketplaceEntry,
  OpenAIChatCompletionRequest,
  OpenAIModel,
  PluginEntry,
  RegisterToolInput,
  RuntimeStatus,
  SkillSummary,
  ToolDefinition,
  UpdateChatInput,
  ApiStatusResponse,
} from "./types.js";

export interface AuralyneClientOptions {
  /** Base URL of the Auralyne API server. Default http://127.0.0.1:8787 */
  baseUrl?: string;
  /** API key created in Settings → Auralyne API (aur_…). */
  apiKey: string;
  /** Optional fetch implementation (defaults to globalThis.fetch). */
  fetch?: typeof fetch;
}

/** One event from a streamed native chat completion. */
export type NativeStreamEvent =
  | { type: "chunk"; chunk: Record<string, unknown> }
  | { type: "done"; done: AuralyneDoneEvent }
  | { type: "error"; error: { message: string } };

/** One event from a streamed OpenAI-compatible completion. */
export type OpenAIStreamEvent =
  | { type: "chunk"; chunk: Record<string, unknown> }
  | { type: "done" }
  | { type: "error"; error: { message: string } };

/**
 * Typed client for the Auralyne API.
 *
 * @example
 * ```ts
 * import { AuralyneClient } from "@auralyne/sdk";
 * const auralyne = new AuralyneClient({
 *   baseUrl: "http://127.0.0.1:8787",
 *   apiKey: "aur_...",
 * });
 * const reply = await auralyne.openai.chat.completions.create({
 *   model: "default",
 *   messages: [{ role: "user", content: "Hello" }],
 * });
 * ```
 */
export class AuralyneClient {
  readonly baseUrl: string;
  private readonly apiKey: string;
  private readonly fetchImpl: typeof fetch;

  /** OpenAI-compatible surface mounted at /v1. */
  readonly openai: {
    models: {
      list(): Promise<{ object: "list"; data: OpenAIModel[] }>;
      retrieve(id: string): Promise<Record<string, unknown>>;
    };
    chat: {
      completions: {
        create(
          req: OpenAIChatCompletionRequest & { stream?: false },
        ): Promise<CompletionResult>;
        create(
          req: OpenAIChatCompletionRequest & { stream: true },
        ): Promise<AsyncGenerator<OpenAIStreamEvent>>;
        create(
          req: OpenAIChatCompletionRequest,
        ): Promise<CompletionResult | AsyncGenerator<OpenAIStreamEvent>>;
        /** Streaming convenience — always returns an async generator. */
        stream(
          req: Omit<OpenAIChatCompletionRequest, "stream">,
        ): AsyncGenerator<OpenAIStreamEvent>;
      };
    };
    completions: {
      create(body: Record<string, unknown>): Promise<Record<string, unknown>>;
    };
    embeddings: {
      create(body: Record<string, unknown>): Promise<Record<string, unknown>>;
    };
  };

  /** Native /api/v1 surface. */
  readonly models: {
    list(): Promise<{ object: "list"; data: DiscoveredModel[]; loaded_model: string | null }>;
    retrieve(id: string): Promise<DiscoveredModel>;
    load(id: string, opts?: { eager?: boolean }): Promise<LoadModelResponse>;
    unload(id: string): Promise<{ status: string; unloaded: boolean; note?: string }>;
  };

  readonly runtime: {
    status(): Promise<RuntimeStatus>;
    hardware(): Promise<HardwareStatus>;
  };

  readonly chats: {
    list(): Promise<{ object: "list"; data: Chat[] }>;
    create(input?: CreateChatInput): Promise<Chat>;
    retrieve(id: number): Promise<Chat>;
    update(id: number, input: UpdateChatInput): Promise<Chat>;
    delete(id: number): Promise<void>;
    messages: {
      list(
        chatId: number,
        opts?: { before_id?: number; limit?: number },
      ): Promise<{ object: "list"; data: ChatMessage[] }>;
      add(chatId: number, input: AddMessageInput): Promise<ChatMessage>;
    };
    completions: {
      create(
        chatId: number,
        input?: CompletionInput & { stream?: false },
      ): Promise<CompletionResult>;
      create(
        chatId: number,
        input: CompletionInput & { stream: true },
      ): Promise<AsyncGenerator<NativeStreamEvent>>;
      create(
        chatId: number,
        input?: CompletionInput,
      ): Promise<CompletionResult | AsyncGenerator<NativeStreamEvent>>;
      stream(chatId: number, input?: CompletionInput): AsyncGenerator<NativeStreamEvent>;
    };
  };

  readonly tools: {
    list(): Promise<{ object: "list"; data: ToolDefinition[] }>;
    retrieve(name: string): Promise<ToolDefinition>;
    execute(name: string, args?: unknown, conversationId?: number): Promise<ExecuteToolResult>;
    register(input: RegisterToolInput): Promise<Record<string, unknown>>;
    permissions(name: string): Promise<Record<string, unknown>>;
  };

  readonly plugins: {
    list(): Promise<{ object: "list"; data: PluginEntry[] }>;
    retrieve(id: string): Promise<PluginEntry>;
    enable(id: string): Promise<Record<string, unknown>>;
    disable(id: string): Promise<Record<string, unknown>>;
    delete(id: string): Promise<Record<string, unknown>>;
    /**
     * Install a plugin from a local directory or .zip archive.
     * The kind is auto-detected: tool (tool.json), pack (pack.json /
     * skills/ / tools/), skill (SKILL.md) or MCP connectors (mcp.json).
     */
    install(source: string, overwrite?: boolean): Promise<Record<string, unknown>>;
    /** @deprecated Use `install` — kept for compatibility. */
    installTool(dir: string, overwrite?: boolean): Promise<Record<string, unknown>>;
  };

  readonly skills: {
    list(): Promise<{ object: "list"; data: SkillSummary[] }>;
    retrieve(id: string): Promise<Record<string, unknown>>;
  };

  readonly mcp: {
    list(): Promise<{ object: "list"; data: McpServerConfig[]; sessions?: unknown[] }>;
    /**
     * Add a connector. `config` accepts {"transport":"stdio","command":…,
     * "args":[…],"env":{…}} or {"transport":"http","url":…,"headers":{…}}
     * (transport auto-detected). Enabled connectors start immediately.
     */
    add(input: {
      id: string;
      name: string;
      description?: string;
      config?: Record<string, unknown>;
      enabled?: boolean;
      start?: boolean;
    }): Promise<Record<string, unknown>>;
    enable(id: string): Promise<Record<string, unknown>>;
    disable(id: string): Promise<Record<string, unknown>>;
    /** (Re)start the live session — handshake + tools/list. */
    start(id: string): Promise<Record<string, unknown>>;
    /** Terminate the session (kills the stdio process). */
    stop(id: string): Promise<Record<string, unknown>>;
    /** Session state + cached tools for one connector. */
    status(id: string): Promise<Record<string, unknown>>;
    delete(id: string): Promise<void>;
  };

  /** Developer platform: stats + request/error logs (api:status scope). */
  readonly dev: {
    stats(): Promise<Record<string, unknown>>;
    requests(limit?: number): Promise<{ object: "list"; data: unknown[] }>;
    errors(limit?: number): Promise<{ object: "list"; data: unknown[] }>;
  };

  /** API key management over HTTP (keys:read / keys:manage scopes). */
  readonly keys: {
    list(): Promise<{ object: "list"; data: unknown[] }>;
    /** Returns the full key ONCE — only its hash is persisted. */
    create(input: {
      name: string;
      permissions?: string[];
      expires_at?: string | null;
    }): Promise<{ key: string; meta: unknown; warning: string }>;
    revoke(id: string): Promise<Record<string, unknown>>;
  };

  /** Plugin marketplace catalog (plugins:read / plugins:manage). */
  readonly marketplace: {
    catalog(): Promise<{ object: "list"; data: MarketplaceEntry[] }>;
    updates(): Promise<{ object: "list"; data: MarketplaceEntry[] }>;
    /** Install or update a catalog entry (deps resolved, sha256 verified). */
    install(id: string): Promise<{ status: string; id: string; summary: string }>;
  };

  /** Per-plugin private JSON storage (plugin_storage/{id}/{key}.json). */
  readonly storage: {
    get(pluginId: string, key: string): Promise<unknown>;
    put(pluginId: string, key: string, value: unknown): Promise<Record<string, unknown>>;
    delete(pluginId: string, key: string): Promise<void>;
    list(pluginId: string): Promise<{ plugin_id: string; keys: string[] }>;
  };

  constructor(options: AuralyneClientOptions) {
    let baseUrl = options.baseUrl ?? "http://127.0.0.1:8787";
    while (baseUrl.endsWith("/")) baseUrl = baseUrl.slice(0, -1);
    this.baseUrl = baseUrl;
    this.apiKey = options.apiKey;
    this.fetchImpl = options.fetch ?? globalThis.fetch;
    if (!this.fetchImpl) {
      throw new Error("No fetch implementation available — pass options.fetch");
    }
    this.openai = this.buildOpenAI();
    this.models = this.buildModels();
    this.runtime = this.buildRuntime();
    this.chats = this.buildChats();
    this.tools = this.buildTools();
    this.plugins = this.buildPlugins();
    this.skills = this.buildSkills();
    this.mcp = this.buildMcp();
    this.dev = this.buildDev();
    this.keys = this.buildKeys();
    this.marketplace = this.buildMarketplace();
    this.storage = this.buildStorage();
  }

  /** Public liveness probe — no API key required server-side. */
  async health(): Promise<HealthResponse> {
    const res = await this.fetchImpl(`${this.baseUrl}/health`);
    await ensureOk(res);
    return (await res.json()) as HealthResponse;
  }

  /** Authenticated server/runtime snapshot (requires api:status scope). */
  async status(): Promise<ApiStatusResponse> {
    return this.requestJson("/api/v1/status");
  }

  // ------------------------------------------------------------------
  // HTTP plumbing
  // ------------------------------------------------------------------

  private headers(extra?: Record<string, string>): Record<string, string> {
    return {
      Authorization: `Bearer ${this.apiKey}`,
      Accept: "application/json",
      ...extra,
    };
  }

  private async request(path: string, init: RequestInit = {}): Promise<Response> {
    const res = await this.fetchImpl(`${this.baseUrl}${path}`, {
      ...init,
      headers: this.headers(init.headers as Record<string, string> | undefined),
    });
    return ensureOk(res);
  }

  private async requestJson<T>(path: string, init: RequestInit = {}): Promise<T> {
    const res = await this.request(path, init);
    if (res.status === 204) return undefined as T;
    return (await res.json()) as T;
  }

  private postJson<T>(path: string, body?: unknown): Promise<T> {
    return this.requestJson<T>(path, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  }

  private patchJson<T>(path: string, body: unknown): Promise<T> {
    return this.requestJson<T>(path, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
  }

  private delete(path: string): Promise<void> {
    return this.request(path, { method: "DELETE" }).then(() => undefined);
  }

  /** POST that may return either JSON or an SSE stream. */
  private async postMaybeStream(
    path: string,
    body: unknown,
    wantsStream: boolean,
  ): Promise<Response> {
    return this.request(path, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: wantsStream ? "text/event-stream" : "application/json",
      },
      body: JSON.stringify(body),
    });
  }

  // ------------------------------------------------------------------
  // SSE helpers
  // ------------------------------------------------------------------

  /** Parse a native chat completion stream into typed events. */
  private async *nativeStream(response: Response): AsyncGenerator<NativeStreamEvent> {
    for await (const ev of iterateSse(response)) {
      const out = this.sseToEvent<NativeStreamEvent>(ev, true);
      if (out) yield out;
    }
  }

  private async *openAIStream(response: Response): AsyncGenerator<OpenAIStreamEvent> {
    for await (const ev of iterateSse(response)) {
      const out = this.sseToEvent<OpenAIStreamEvent>(ev, false);
      if (out) yield out;
    }
  }

  private sseToEvent<T>(ev: SseEvent, native: boolean): T | null {
    if (native && ev.event === "auralyne.done") {
      try {
        return { type: "done", done: JSON.parse(ev.data) } as T;
      } catch {
        return null;
      }
    }
    if (ev.data === "[DONE]") {
      return { type: "done" } as T;
    }
    try {
      const chunk = JSON.parse(ev.data) as Record<string, unknown>;
      if (chunk.error) {
        return {
          type: "error",
          error: (chunk.error as { message?: string }) ?? { message: "stream error" },
        } as T;
      }
      return { type: "chunk", chunk } as T;
    } catch {
      return null; // non-JSON data line — ignore
    }
  }

  // ------------------------------------------------------------------
  // Namespace builders
  // ------------------------------------------------------------------

  private buildOpenAI() {
    const self = this;
    const createCompletion = async (
      req: OpenAIChatCompletionRequest,
    ): Promise<CompletionResult | AsyncGenerator<OpenAIStreamEvent>> => {
      const streaming = req.stream === true;
      const res = await self.postMaybeStream("/v1/chat/completions", req, streaming);
      if (!streaming) {
        return (await res.json()) as CompletionResult;
      }
      return self.openAIStream(res);
    };

    return {
      models: {
        async list() {
          return self.requestJson<{ object: "list"; data: OpenAIModel[] }>(
            "/v1/models",
          );
        },
        async retrieve(id: string) {
          return self.requestJson<Record<string, unknown>>(
            `/v1/models/${encodeURIComponent(id)}`,
          );
        },
      },
      chat: {
        completions: {
          create: createCompletion as {
            (
              req: OpenAIChatCompletionRequest & { stream?: false },
            ): Promise<CompletionResult>;
            (
              req: OpenAIChatCompletionRequest & { stream: true },
            ): Promise<AsyncGenerator<OpenAIStreamEvent>>;
            (
              req: OpenAIChatCompletionRequest,
            ): Promise<CompletionResult | AsyncGenerator<OpenAIStreamEvent>>;
          },
          stream(req: Omit<OpenAIChatCompletionRequest, "stream">) {
            return self.openAIStreamGenerator(req);
          },
        },
      },
      completions: {
        async create(body: Record<string, unknown>) {
          return self.requestJson<Record<string, unknown>>("/v1/completions", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body),
          });
        },
      },
      embeddings: {
        async create(body: Record<string, unknown>) {
          return self.requestJson<Record<string, unknown>>("/v1/embeddings", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body),
          });
        },
      },
    };
  }

  /** Internal: stream generator for the OpenAI surface. */
  private openAIStreamGenerator(
    req: Omit<OpenAIChatCompletionRequest, "stream">,
  ): AsyncGenerator<OpenAIStreamEvent> {
    const self = this;
    return (async function* () {
      const res = await self.postMaybeStream(
        "/v1/chat/completions",
        { ...req, stream: true },
        true,
      );
      yield* self.openAIStream(res);
    })();
  }

  private buildModels() {
    const self = this;
    return {
      list() {
        return self.requestJson<{
          object: "list";
          data: DiscoveredModel[];
          loaded_model: string | null;
        }>("/api/v1/models");
      },
      retrieve(id: string) {
        return self.requestJson<DiscoveredModel>(
          `/api/v1/models/${encodeURIComponent(id)}`,
        );
      },
      load(id: string, opts?: { eager?: boolean }) {
        return self.postJson<LoadModelResponse>(
          `/api/v1/models/${encodeURIComponent(id)}/load`,
          { eager: opts?.eager ?? true },
        );
      },
      unload(id: string) {
        return self.postJson<{ status: string; unloaded: boolean; note?: string }>(
          `/api/v1/models/${encodeURIComponent(id)}/unload`,
        );
      },
    };
  }

  private buildRuntime() {
    const self = this;
    return {
      status() {
        return self.requestJson<RuntimeStatus>("/api/v1/runtime");
      },
      hardware() {
        return self.requestJson<HardwareStatus>("/api/v1/runtime/hardware");
      },
    };
  }

  private buildChats() {
    const self = this;

    const completionCreate = async (
      chatId: number,
      input: CompletionInput = {},
    ): Promise<CompletionResult | AsyncGenerator<NativeStreamEvent>> => {
      const streaming = input.stream === true;
      const res = await self.postMaybeStream(
        `/api/v1/chats/${chatId}/completions`,
        input,
        streaming,
      );
      if (!streaming) {
        return (await res.json()) as CompletionResult;
      }
      return self.nativeStream(res);
    };

    return {
      list() {
        return self.requestJson<{ object: "list"; data: Chat[] }>("/api/v1/chats");
      },
      create(input?: CreateChatInput) {
        return self.postJson<Chat>("/api/v1/chats", input ?? {});
      },
      retrieve(id: number) {
        return self.requestJson<Chat>(`/api/v1/chats/${id}`);
      },
      update(id: number, input: UpdateChatInput) {
        return self.patchJson<Chat>(`/api/v1/chats/${id}`, input);
      },
      delete(id: number) {
        return self.delete(`/api/v1/chats/${id}`);
      },
      messages: {
        list(chatId: number, opts?: { before_id?: number; limit?: number }) {
          const q = new URLSearchParams();
          if (opts?.before_id !== undefined) q.set("before_id", String(opts.before_id));
          if (opts?.limit !== undefined) q.set("limit", String(opts.limit));
          const qs = q.toString();
          const suffix = qs ? `?${qs}` : "";
          return self.requestJson<{ object: "list"; data: ChatMessage[] }>(
            `/api/v1/chats/${chatId}/messages${suffix}`,
          );
        },
        add(chatId: number, input: AddMessageInput) {
          return self.postJson<ChatMessage>(`/api/v1/chats/${chatId}/messages`, input);
        },
      },
      completions: {
        create: completionCreate as {
          (
            chatId: number,
            input?: CompletionInput & { stream?: false },
          ): Promise<CompletionResult>;
          (
            chatId: number,
            input: CompletionInput & { stream: true },
          ): Promise<AsyncGenerator<NativeStreamEvent>>;
          (
            chatId: number,
            input?: CompletionInput,
          ): Promise<CompletionResult | AsyncGenerator<NativeStreamEvent>>;
        },
        stream(chatId: number, input: CompletionInput = {}) {
          const self2 = self;
          return (async function* () {
            const res = await self2.postMaybeStream(
              `/api/v1/chats/${chatId}/completions`,
              { ...input, stream: true },
              true,
            );
            yield* self2.nativeStream(res);
          })();
        },
      },
    };
  }

  private buildTools() {
    const self = this;
    return {
      list() {
        return self.requestJson<{ object: "list"; data: ToolDefinition[] }>(
          "/api/v1/tools",
        );
      },
      retrieve(name: string) {
        return self.requestJson<ToolDefinition>(
          `/api/v1/tools/${encodeURIComponent(name)}`,
        );
      },
      execute(name: string, args: unknown = {}, conversationId?: number) {
        return self.postJson<ExecuteToolResult>(
          `/api/v1/tools/${encodeURIComponent(name)}/execute`,
          { arguments: args ?? {}, conversation_id: conversationId ?? null },
        );
      },
      register(input: RegisterToolInput) {
        return self.postJson<Record<string, unknown>>("/api/v1/tools/register", input);
      },
      permissions(name: string) {
        return self.requestJson<Record<string, unknown>>(
          `/api/v1/tools/${encodeURIComponent(name)}/permissions`,
        );
      },
    };
  }

  private buildPlugins() {
    const self = this;
    return {
      list() {
        return self.requestJson<{ object: "list"; data: PluginEntry[] }>(
          "/api/v1/plugins",
        );
      },
      retrieve(id: string) {
        return self.requestJson<PluginEntry>(
          `/api/v1/plugins/${encodeURIComponent(id)}`,
        );
      },
      enable(id: string) {
        return self.postJson<Record<string, unknown>>(
          `/api/v1/plugins/${encodeURIComponent(id)}/enable`,
        );
      },
      disable(id: string) {
        return self.postJson<Record<string, unknown>>(
          `/api/v1/plugins/${encodeURIComponent(id)}/disable`,
        );
      },
      delete(id: string) {
        return self.request(
          `/api/v1/plugins/${encodeURIComponent(id)}`,
          { method: "DELETE" },
        ).then(() => ({}));
      },
      install(source: string, overwrite = false) {
        return self.postJson<Record<string, unknown>>("/api/v1/plugins/install", {
          path: source,
          overwrite,
        });
      },
      installTool(dir: string, overwrite = false) {
        return self.plugins.install(dir, overwrite);
      },
    };
  }

  private buildSkills() {
    const self = this;
    return {
      list() {
        return self.requestJson<{ object: "list"; data: SkillSummary[] }>(
          "/api/v1/skills",
        );
      },
      retrieve(id: string) {
        return self.requestJson<Record<string, unknown>>(
          `/api/v1/skills/${encodeURIComponent(id)}`,
        );
      },
    };
  }

  private buildMcp() {
    const self = this;
    return {
      list() {
        return self.requestJson<{ object: "list"; data: McpServerConfig[] }>(
          "/api/v1/mcp",
        );
      },
      add(input: {
        id: string;
        name: string;
        description?: string;
        config?: Record<string, unknown>;
        enabled?: boolean;
        start?: boolean;
      }) {
        return self.postJson<Record<string, unknown>>("/api/v1/mcp", input);
      },
      enable(id: string) {
        return self.postJson<Record<string, unknown>>(
          `/api/v1/mcp/${encodeURIComponent(id)}/enable`,
        );
      },
      disable(id: string) {
        return self.postJson<Record<string, unknown>>(
          `/api/v1/mcp/${encodeURIComponent(id)}/disable`,
        );
      },
      start(id: string) {
        return self.postJson<Record<string, unknown>>(
          `/api/v1/mcp/${encodeURIComponent(id)}/start`,
        );
      },
      stop(id: string) {
        return self.postJson<Record<string, unknown>>(
          `/api/v1/mcp/${encodeURIComponent(id)}/stop`,
        );
      },
      status(id: string) {
        return self.requestJson<Record<string, unknown>>(
          `/api/v1/mcp/${encodeURIComponent(id)}/status`,
        );
      },
      delete(id: string) {
        return self.delete(`/api/v1/mcp/${encodeURIComponent(id)}`);
      },
    };
  }

  private buildDev() {
    const self = this;
    const q = (limit?: number) => (limit ? `?limit=${limit}` : "");
    return {
      stats() {
        return self.requestJson<Record<string, unknown>>("/api/v1/dev/stats");
      },
      requests(limit?: number) {
        return self.requestJson<{ object: "list"; data: unknown[] }>(
          `/api/v1/dev/requests${q(limit)}`,
        );
      },
      errors(limit?: number) {
        return self.requestJson<{ object: "list"; data: unknown[] }>(
          `/api/v1/dev/errors${q(limit)}`,
        );
      },
    };
  }

  private buildKeys() {
    const self = this;
    return {
      list() {
        return self.requestJson<{ object: "list"; data: unknown[] }>("/api/v1/keys");
      },
      create(input: {
        name: string;
        permissions?: string[];
        expires_at?: string | null;
      }) {
        return self.postJson<{ key: string; meta: unknown; warning: string }>(
          "/api/v1/keys",
          input,
        );
      },
      revoke(id: string) {
        return self.requestJson<Record<string, unknown>>(
          `/api/v1/keys/${encodeURIComponent(id)}`,
          { method: "DELETE" },
        );
      },
    };
  }

  private buildMarketplace() {
    const self = this;
    return {
      catalog() {
        return self.requestJson<{ object: "list"; data: MarketplaceEntry[] }>(
          "/api/v1/marketplace/catalog",
        );
      },
      updates() {
        return self.requestJson<{ object: "list"; data: MarketplaceEntry[] }>(
          "/api/v1/marketplace/updates",
        );
      },
      install(id: string) {
        return self.postJson<{ status: string; id: string; summary: string }>(
          `/api/v1/marketplace/install/${encodeURIComponent(id)}`,
        );
      },
    };
  }

  private buildStorage() {
    const self = this;
    const base = (pluginId: string) =>
      `/api/v1/plugins/${encodeURIComponent(pluginId)}/storage`;
    return {
      /** Returns the stored JSON value (the API envelope is unwrapped). */
      async get(pluginId: string, key: string): Promise<unknown> {
        const env = await self.requestJson<{ value: unknown }>(
          `${base(pluginId)}/${encodeURIComponent(key)}`,
        );
        return env.value;
      },
      put(pluginId: string, key: string, value: unknown) {
        return self.putJson<Record<string, unknown>>(
          `${base(pluginId)}/${encodeURIComponent(key)}`,
          { value },
        );
      },
      delete(pluginId: string, key: string) {
        return self.delete(`${base(pluginId)}/${encodeURIComponent(key)}`);
      },
      list(pluginId: string) {
        return self.requestJson<{ plugin_id: string; keys: string[] }>(base(pluginId));
      },
    };
  }

  private putJson<T>(path: string, body: unknown): Promise<T> {
    return this.requestJson<T>(path, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
  }
}

// ---------------------------------------------------------------------------
// External tool declaration helper
// ---------------------------------------------------------------------------

export interface ToolDeclaration<TArgs = Record<string, unknown>> {
  name: string;
  description: string;
  /** JSON Schema for arguments — must be an object schema. */
  parameters: Record<string, unknown>;
  /**
   * Executor run on YOUR side. Auralyne only declares the tool; the
   * model emits a tool_call and your code runs this function, then you
   * feed the result back (same contract as OpenAI function calling).
   */
  execute: (args: TArgs) => Promise<unknown> | unknown;
}

/**
 * Declare an external tool for `tools.register()`. Keeps name/description/
 * schema together and type-checks the executor's argument shape.
 */
export function defineTool<TArgs = Record<string, unknown>>(
  def: ToolDeclaration<TArgs>,
): ToolDeclaration<TArgs> & RegisterToolInput {
  return {
    name: def.name,
    description: def.description,
    parameters: def.parameters,
    execute: def.execute,
  };
}

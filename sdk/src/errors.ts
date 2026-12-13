import { AuralyneErrorBody } from "./types.js";

/** Error thrown for any non-2xx Auralyne response. */
export class AuralyneApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly details?: unknown;

  constructor(status: number, body: AuralyneErrorBody | undefined, fallback: string) {
    const err = body?.error;
    super(err?.message ?? fallback);
    this.name = "AuralyneApiError";
    this.status = status;
    this.code = err?.code ?? `http_${status}`;
    this.details = err?.details;
  }
}

/** 503 engine_busy — the inference engine is mid-generation elsewhere. */
export function isEngineBusy(err: unknown): boolean {
  return err instanceof AuralyneApiError && err.code === "engine_busy";
}

export async function readError(response: Response): Promise<AuralyneApiError> {
  let body: AuralyneErrorBody | undefined;
  try {
    body = (await response.json()) as AuralyneErrorBody;
  } catch {
    // Non-JSON error body — fall through to status-based message.
  }
  return new AuralyneApiError(
    response.status,
    body,
    `Auralyne API request failed with HTTP ${response.status}`,
  );
}

/** Ensure a 2xx response or throw AuralyneApiError. */
export async function ensureOk(response: Response): Promise<Response> {
  if (!response.ok) throw await readError(response);
  return response;
}

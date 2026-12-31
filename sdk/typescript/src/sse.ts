/**
 * Minimal SSE (Server-Sent Events) parser over a fetch ReadableStream.
 * Zero dependencies — works in Node 18+ (web streams) and browsers.
 */

export interface SseEvent {
  /** The `event:` field, or "message" when absent. */
  event: string;
  /** The `data:` payloads joined with newlines. */
  data: string;
}

/**
 * Async-iterate SSE events from a fetch Response body.
 * Throws if the body is missing or not a readable stream.
 */
export async function* iterateSse(response: Response): AsyncGenerator<SseEvent> {
  const body = response.body;
  if (!body) {
    throw new Error("Response has no body to stream");
  }
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let buffer = "";

  // SSE event block state.
  let eventName = "message";
  let dataLines: string[] = [];

  const dispatch = function* (): Generator<SseEvent> {
    if (dataLines.length === 0) {
      eventName = "message";
      return;
    }
    const ev: SseEvent = { event: eventName, data: dataLines.join("\n") };
    eventName = "message";
    dataLines = [];
    yield ev;
  };

  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });

      // Process complete lines; keep the trailing partial line buffered.
      let nl: number;
      while ((nl = buffer.indexOf("\n")) !== -1) {
        let line = buffer.slice(0, nl);
        buffer = buffer.slice(nl + 1);
        if (line.endsWith("\r")) line = line.slice(0, -1);

        if (line === "") {
          // Blank line = dispatch the event.
          yield* dispatch();
        } else if (line.startsWith(":")) {
          // Comment / keep-alive — ignore.
        } else {
          const colon = line.indexOf(":");
          const field = colon === -1 ? line : line.slice(0, colon);
          let val = colon === -1 ? "" : line.slice(colon + 1);
          if (val.startsWith(" ")) val = val.slice(1);
          if (field === "event") {
            eventName = val;
          } else if (field === "data") {
            dataLines.push(val);
          }
          // id:/retry: are ignored — not needed for this API.
        }
      }
    }
    // Flush decoder + any trailing buffered content.
    buffer += decoder.decode();
    if (buffer.length > 0) {
      if (buffer.endsWith("\n")) buffer = buffer.slice(0, -1);
      if (buffer.endsWith("\r")) buffer = buffer.slice(0, -1);
      const colon = buffer.indexOf(":");
      const field = colon === -1 ? buffer : buffer.slice(0, colon);
      let val = colon === -1 ? "" : buffer.slice(colon + 1);
      if (val.startsWith(" ")) val = val.slice(1);
      if (field === "data") dataLines.push(val);
      else if (field === "event") eventName = val;
    }
    yield* dispatch();
  } finally {
    reader.releaseLock();
  }
}

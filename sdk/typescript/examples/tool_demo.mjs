/**
 * Tool calling demo: built-in tools + external tool declaration + the
 * OpenAI function-calling loop (Auralyne declares, you execute).
 *
 * Usage:
 *   set AURALYNE_API_KEY=aur_...
 *   node examples/tool_demo.mjs
 */
import { AuralyneClient, defineTool } from "../dist/index.js";

const apiKey = process.env.AURALYNE_API_KEY;
if (!apiKey) {
  console.error("Set AURALYNE_API_KEY first");
  process.exit(1);
}
const client = new AuralyneClient({
  baseUrl: process.env.AURALYNE_BASE_URL ?? "http://127.0.0.1:8787",
  apiKey,
});

// 1. Inventory.
const { data: tools } = await client.tools.list();
const bySource = (s) => tools.filter((t) => t.source === s);
console.log(
  `Tools: ${bySource("builtin").length} builtin, ${bySource("plugin").length} plugin, ${bySource("external").length} external`,
);

// 2. Execute a built-in directly.
const info = await client.tools.execute("get_system_info", {});
console.log("\nget_system_info →", JSON.stringify(info.result).slice(0, 300));

// 3. External tool + function-calling loop.
const weather = defineTool({
  name: "get_weather",
  description: "Get the current weather for a city",
  parameters: {
    type: "object",
    properties: { city: { type: "string", description: "City name" } },
    required: ["city"],
  },
  execute: async ({ city }) => ({ city, temp_c: 21, condition: "sunny" }),
});
try {
  await client.tools.register(weather);
  console.log("\nRegistered external tool 'get_weather'");
} catch (e) {
  console.log(`\nRegister skipped/failed: ${e.message ?? e}`);
}

const messages = [
  { role: "system", content: "You are helpful. Use tools when needed." },
  { role: "user", content: "What's the weather in Paris? Use the tool." },
];
const openaiTools = [
  {
    type: "function",
    function: {
      name: weather.name,
      description: weather.description,
      parameters: weather.parameters,
    },
  },
];

for (let round = 0; round < 3; round++) {
  const resp = await client.openai.chat.completions.create({
    model: "default",
    messages,
    tools: openaiTools,
    tool_choice: "auto",
    max_tokens: 4000,
  });
  const msg = resp.choices?.[0]?.message ?? {};
  const toolCalls = msg.tool_calls ?? [];
  if (toolCalls.length === 0) {
    console.log(`\nFinal answer: ${msg.content ?? "(reasoning model — check reasoning_content)"}`);
    break;
  }
  messages.push({
    role: "assistant",
    content: msg.content ?? "",
    tool_calls: toolCalls,
  });
  for (const tc of toolCalls) {
    const args = JSON.parse(tc.function.arguments || "{}");
    console.log(`\n[tool_call] ${tc.function.name}(${JSON.stringify(args)})`);
    const output =
      tc.function.name === "get_weather"
        ? await weather.execute(args)
        : { error: `unknown tool ${tc.function.name}` };
    console.log(`[tool_result] ${JSON.stringify(output)}`);
    messages.push({
      role: "tool",
      tool_call_id: tc.id,
      content: JSON.stringify(output),
    });
  }
}

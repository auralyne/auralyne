/**
 * Interactive chat with Auralyne — persisted multi-turn conversation.
 *
 * Usage:
 *   set AURALYNE_API_KEY=aur_...        (Windows)
 *   export AURALYNE_API_KEY=aur_...     (Linux/macOS)
 *   node examples/chat_cli.mjs [--new] [--chat-id N]
 *
 * Requires the Auralyne app running with the API enabled.
 */
import { createInterface } from "node:readline/promises";
import { stdin as input, stdout as output } from "node:process";
import { AuralyneClient, AuralyneApiError } from "../dist/index.js";

const args = process.argv.slice(2);
const apiKey = process.env.AURALYNE_API_KEY;
if (!apiKey) {
  console.error("Set AURALYNE_API_KEY first (Settings → Auralyne API → New key)");
  process.exit(1);
}
const baseUrl = process.env.AURALYNE_BASE_URL ?? "http://127.0.0.1:8787";
const client = new AuralyneClient({ baseUrl, apiKey });

try {
  await client.health();
} catch (e) {
  console.error("Cannot reach Auralyne API:", e.message ?? e);
  process.exit(1);
}

const chatIdArg = args.indexOf("--chat-id");
let chatId = chatIdArg >= 0 ? Number(args[chatIdArg + 1]) : null;
if (chatId === null || args.includes("--new")) {
  const chat = await client.chats.create({ title: "CLI chat" });
  chatId = chat.id;
  console.log(`[new conversation #${chatId}]`);
} else {
  console.log(`[resuming conversation #${chatId}]`);
}

const rl = createInterface({ input, output });
console.log("Type 'exit' or Ctrl+C to quit.\n");

for (;;) {
  let user;
  try {
    user = (await rl.question("you> ")).trim();
  } catch {
    break; // Ctrl+C
  }
  if (!user || ["exit", "quit"].includes(user.toLowerCase())) break;

  process.stdout.write("ai> ");
  let reasoning = "";
  for await (const ev of client.chats.completions.stream(chatId, { content: user })) {
    if (ev.type === "chunk") {
      const delta = ev.chunk.choices?.[0]?.delta ?? {};
      if (delta.reasoning_content) reasoning += delta.reasoning_content;
      if (delta.content) process.stdout.write(delta.content);
    } else if (ev.type === "done" && ev.done) {
      if (ev.done.truncated) console.log("\n  [warning: reply truncated]");
    } else if (ev.type === "error") {
      console.log(`\n[stream error] ${ev.error.message}`);
    }
  }
  console.log();
  if (reasoning) console.log(`  (reasoning: ${reasoning.slice(0, 120)}…)`);
  console.log();
}

rl.close();
console.log(`Conversation #${chatId} saved — resume with --chat-id ${chatId}`);

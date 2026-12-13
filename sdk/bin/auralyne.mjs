#!/usr/bin/env node
/**
 * auralyne — CLI for the Auralyne local API.
 *
 * Zero-dependency wrapper around @auralyne/sdk (../dist). Auth via
 * AURALYNE_API_KEY / --api-key, server via AURALYNE_BASE_URL /
 * --base-url (default http://127.0.0.1:8787).
 *
 * Usage: auralyne <command> [args] [--json] [--api-key K] [--base-url U]
 */
import { AuralyneClient } from "../dist/client.js";
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";

const argv = process.argv.slice(2);

// ---- flags ------------------------------------------------------------
const flags = {};
const positional = [];
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  if (a === "--json") flags.json = true;
  else if (a === "--stream") flags.stream = true;
  else if (a === "--api-key" || a === "-k") flags.apiKey = argv[++i];
  else if (a === "--base-url" || a === "-u") flags.baseUrl = argv[++i];
  else if (a === "--model" || a === "-m") flags.model = argv[++i];
  else if (a === "--system" || a === "-s") flags.system = argv[++i];
  else if (a === "--chat-id") flags.chatId = Number(argv[++i]);
  else if (a === "--args") flags.args = argv[++i];
  else if (a === "--scopes") flags.scopes = argv[++i];
  else if (a === "--kind") flags.kind = argv[++i];
  else if (a === "--name") flags.name = argv[++i];
  else if (a === "--description") flags.description = argv[++i];
  else if (a === "--overwrite") flags.overwrite = true;
  else if (a === "--help" || a === "-h") flags.help = true;
  else if (a.startsWith("--")) flags[a.slice(2)] = argv[++i];
  else positional.push(a);
}

const [cmd, sub, ...rest] = positional;

// ---- output helpers ---------------------------------------------------
const isTTY = process.stdout.isTTY;
function out(data) {
  if (flags.json) {
    console.log(JSON.stringify(data, null, 2));
    return;
  }
  if (typeof data === "string") { console.log(data); return; }
  if (Array.isArray(data)) {
    if (data.length === 0) { console.log("(empty)"); return; }
    for (const row of data) console.log(formatRow(row));
    return;
  }
  console.log(formatRow(data));
}
function formatRow(o) {
  if (o == null) return "";
  if (typeof o !== "object") return String(o);
  // Pick the most informative scalar fields for one-line display.
  const keys = ["id", "name", "kind", "type", "version", "status", "state",
    "enabled", "installed", "update_available", "model", "path", "summary",
    "title", "role", "code", "message", "uptime_secs", "total", "count",
    "service", "api_version", "model_loaded", "runtime", "object"];
  const parts = [];
  for (const k of keys) {
    if (o[k] !== undefined && o[k] !== null && o[k] !== "") {
      parts.push(`${k}=${typeof o[k] === "object" ? JSON.stringify(o[k]) : o[k]}`);
    }
  }
  if (parts.length === 0) return JSON.stringify(o);
  // Append a short description tail when present.
  const desc = o.description || o.content;
  const tail = desc && typeof desc === "string" && desc.length < 80
    ? ` — ${desc.slice(0, 77)}${desc.length > 77 ? "…" : ""}` : "";
  return parts.join("  ") + tail;
}
function fail(e) {
  const msg = e?.error ? `${e.error.code}: ${e.error.message}` : (e?.message || String(e));
  console.error(`error: ${msg}`);
  process.exit(1);
}

function makeClient(requireKey = true) {
  const apiKey = flags.apiKey || process.env.AURALYNE_API_KEY;
  const baseUrl = flags.baseUrl || process.env.AURALYNE_BASE_URL || "http://127.0.0.1:8787";
  if (requireKey && !apiKey) {
    console.error("error: no API key — set AURALYNE_API_KEY or pass --api-key");
    process.exit(2);
  }
  return new AuralyneClient({ baseUrl, apiKey: apiKey || "unused" });
}

const USAGE = `auralyne — Auralyne API CLI

Global flags: --api-key/-k KEY  --base-url/-u URL  --json  --help
Env: AURALYNE_API_KEY, AURALYNE_BASE_URL

Commands:
  status                      server/runtime status
  health                      liveness probe (no key needed)
  models list | load <id> | unload <id>
  runtime status | hardware
  chat "message" [--model m] [--stream] [--system s] [--chat-id n]
  chats list | messages <chatId>
  tools list | execute <name> [--args JSON]
  plugins list | install <path> [--overwrite] | enable|disable|delete <id>
  skills list
  mcp list | status|start|stop|enable|disable|delete <id>
  marketplace catalog | updates | install <id>
  dev stats | requests [n] | errors [n]
  keys list | create <name> [--scopes a,b,c] | revoke <id>
  storage get|put|list|delete <pluginId> [key] [value-json]
  plugin init <dir> --kind tool|skill|pack|mcp [--name n] [--description d]
`;

// ---- plugin templates -----------------------------------------------
function slugify(s) {
  return s.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "") || "my_plugin";
}

function pluginInit(dir, kind, name, description) {
  const id = slugify(name || dir.split(/[\\/]/).pop() || "plugin");
  const desc = description || `${name || id} — Auralyne plugin`;
  const targets = {
    tool: [
      ["tool.json", JSON.stringify({
        id, name: name || id, description: desc, version: "0.1.0",
        author: "", enabled: true, ask_safe: false, timeout_ms: 30000,
        parameters: { type: "object", properties: {}, additionalProperties: true },
        command: "echo %AURALYNE_TOOL_ARGS%",
      }, null, 2)],
      ["scripts/run.ps1", "# Tool script — args arrive as JSON in $env:AURALYNE_TOOL_ARGS\nWrite-Output 'hello from " + id + "'\n"],
    ],
    skill: [
      ["SKILL.md", `---\nname: ${id}\ndescription: ${desc}\nversion: 0.1.0\nauthor: \n---\n\n# ${name || id}\n\nDescribe what this skill does and when the model should use it.\n`],
    ],
    pack: [
      ["pack.json", JSON.stringify({
        id, name: name || id, description: desc, version: "0.1.0", author: "",
      }, null, 2)],
      [join("skills", id, "SKILL.md"), `---\nname: ${id}-skill\ndescription: ${desc}\nversion: 0.1.0\n---\n\n# ${name || id} skill\n`],
      [join("tools", `${id}_tool`, "tool.json"), JSON.stringify({
        id: `${id}_tool`, name: `${name || id} tool`, description: desc,
        version: "0.1.0", command: "echo %AURALYNE_TOOL_ARGS%",
      }, null, 2)],
      ["mcp.json", JSON.stringify({
        id: `${id}-server`, name: `${name || id} MCP`, description: desc,
        enabled: true, config: { command: "npx", args: ["-y", "@modelcontextprotocol/server-filesystem", "."] },
      }, null, 2)],
    ],
    mcp: [
      ["mcp.json", JSON.stringify({
        id: `${id}-server`, name: name || id, description: desc,
        enabled: true,
        config: { command: "npx", args: ["-y", "@modelcontextprotocol/server-filesystem", "."] },
      }, null, 2)],
    ],
  };
  const files = targets[kind];
  if (!files) { console.error(`error: unknown kind '${kind}' — use tool|skill|pack|mcp`); process.exit(2); }
  for (const [rel, content] of files) {
    const p = join(dir, rel);
    mkdirSync(dirname(p), { recursive: true });
    if (existsSync(p)) { console.error(`skip (exists): ${p}`); continue; }
    writeFileSync(p, content);
    console.log(`created ${p}`);
  }
  console.log(`\nPlugin '${id}' scaffolded (${kind}). Install with:`);
  console.log(`  auralyne plugins install "${dir}"${kind !== "tool" ? "" : ""}`);
}

// ---- command dispatch -----------------------------------------------
async function main() {
  if (!cmd || flags.help) { console.log(USAGE); process.exit(cmd ? 0 : 2); }

  // Commands that don't need a key.
  if (cmd === "health") {
    out(await makeClient(false).health());
    return;
  }
  if (cmd === "plugin" && sub === "init") {
    const dir = rest[0];
    if (!dir) { console.error("error: plugin init <dir> --kind <kind>"); process.exit(2); }
    pluginInit(dir, flags.kind || "tool", flags.name, flags.description);
    return;
  }

  const c = makeClient();

  // `chat` takes free text — every positional after the command is the
  // message, so it cannot be dispatched via the cmd+sub key.
  if (cmd === "chat") {
    const text = positional.slice(1).join(" ");
    if (!text) { console.error('error: chat "message"'); process.exit(2); }
    const messages = [];
    if (flags.system) messages.push({ role: "system", content: flags.system });
    messages.push({ role: "user", content: text });
    if (flags.stream) {
      for await (const ev of c.openai.chat.completions.stream({
        model: flags.model || "default", messages,
      })) {
        const d = ev.choices?.[0]?.delta?.content;
        if (d) process.stdout.write(d);
      }
      console.log();
    } else {
      const r = await c.openai.chat.completions.create({
        model: flags.model || "default", messages,
      });
      const content = r.choices?.[0]?.message?.content;
      out(flags.json ? r : content ?? r);
    }
    return;
  }

  switch (`${cmd} ${sub || ""}`.trim()) {
    case "status":
      out(await c.status());
      break;

    case "models list":
      out((await c.models.list()).data);
      break;
    case "models load":
      out(await c.models.load(rest[0], { eager: flags.eager === "true" }));
      break;
    case "models unload":
      out(await c.models.unload(rest[0]));
      break;
    case "models":
      out(await c.models.list());
      break;

    case "runtime status":
      out(await c.runtime.status());
      break;
    case "runtime hardware":
      out(await c.runtime.hardware());
      break;
    case "runtime":
      out(await c.runtime.status());
      break;

    case "chats list":
      out((await c.chats.list()).data);
      break;
    case "chats messages": {
      const id = Number(rest[0]);
      out((await c.chats.messages.list(id)).data);
      break;
    }
    case "chats":
      out((await c.chats.list()).data);
      break;

    case "tools list":
      out((await c.tools.list()).data);
      break;
    case "tools execute": {
      const args = flags.args ? JSON.parse(flags.args) : {};
      out(await c.tools.execute(rest[0], args, flags.chatId));
      break;
    }
    case "tools":
      out((await c.tools.list()).data);
      break;

    case "plugins list":
      out((await c.plugins.list()).data);
      break;
    case "plugins install":
      out(await c.plugins.install(rest[0], flags.overwrite));
      break;
    case "plugins enable":
      out(await c.plugins.enable(rest[0]));
      break;
    case "plugins disable":
      out(await c.plugins.disable(rest[0]));
      break;
    case "plugins delete":
      out(await c.plugins.delete(rest[0]));
      break;
    case "plugins":
      out((await c.plugins.list()).data);
      break;

    case "skills list":
      out((await c.skills.list()).data);
      break;
    case "skills":
      out((await c.skills.list()).data);
      break;

    case "mcp list":
      out((await c.mcp.list()).data);
      break;
    case "mcp status":
      out(await c.mcp.status(rest[0]));
      break;
    case "mcp start":
      out(await c.mcp.start(rest[0]));
      break;
    case "mcp stop":
      out(await c.mcp.stop(rest[0]));
      break;
    case "mcp enable":
      out(await c.mcp.enable(rest[0]));
      break;
    case "mcp disable":
      out(await c.mcp.disable(rest[0]));
      break;
    case "mcp delete":
      out(await c.mcp.delete(rest[0]));
      break;
    case "mcp":
      out(await c.mcp.list());
      break;

    case "marketplace catalog":
      out((await c.marketplace.catalog()).data);
      break;
    case "marketplace updates":
      out((await c.marketplace.updates()).data);
      break;
    case "marketplace install":
      out(await c.marketplace.install(rest[0]));
      break;
    case "marketplace":
      out((await c.marketplace.catalog()).data);
      break;

    case "dev stats":
      out(await c.dev.stats());
      break;
    case "dev requests":
      out((await c.dev.requests(rest[0] ? Number(rest[0]) : undefined)).data);
      break;
    case "dev errors":
      out((await c.dev.errors(rest[0] ? Number(rest[0]) : undefined)).data);
      break;
    case "dev":
      out(await c.dev.stats());
      break;

    case "keys list":
      out((await c.keys.list()).data);
      break;
    case "keys create": {
      const scopes = flags.scopes ? flags.scopes.split(",").map(s => s.trim()).filter(Boolean) : undefined;
      out(await c.keys.create({ name: rest[0] || flags.name || "cli key", permissions: scopes }));
      break;
    }
    case "keys revoke":
      out(await c.keys.revoke(rest[0]));
      break;
    case "keys":
      out((await c.keys.list()).data);
      break;

    case "storage get":
      out(await c.storage.get(rest[0], rest[1]));
      break;
    case "storage put":
      out(await c.storage.put(rest[0], rest[1], JSON.parse(rest[2] ?? "null")));
      break;
    case "storage list":
      out(await c.storage.list(rest[0]));
      break;
    case "storage delete":
      await c.storage.delete(rest[0], rest[1]);
      console.log("deleted");
      break;
    case "storage":
      console.error("usage: storage get|put|list|delete <pluginId> [key] [value]");
      process.exit(2);

    default:
      console.error(`error: unknown command '${[cmd, sub].filter(Boolean).join(" ")}'\n`);
      console.log(USAGE);
      process.exit(2);
  }
}

main().catch(fail);

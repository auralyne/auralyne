/**
 * Status overview: API health, models, runtime, hardware, skills, MCP.
 *
 * Usage:
 *   set AURALYNE_API_KEY=aur_...
 *   node examples/status_overview.mjs
 */
import { AuralyneClient, AuralyneApiError, isEngineBusy } from "../dist/index.js";

const apiKey = process.env.AURALYNE_API_KEY;
if (!apiKey) {
  console.error("Set AURALYNE_API_KEY first");
  process.exit(1);
}
const client = new AuralyneClient({
  baseUrl: process.env.AURALYNE_BASE_URL ?? "http://127.0.0.1:8787",
  apiKey,
});

const health = await client.health();
console.log(`API      : ${health.service} v${health.version} (up ${health.uptime_secs}s)`);

try {
  const status = await client.status();
  const srv = status.server ?? {};
  console.log(
    `Server   : ${srv.host}:${srv.port} (LAN=${srv.allow_lan ? "yes" : "no"}, key=${srv.key_name})`,
  );
  console.log(`Model    : ${status.model_loaded ? "loaded" : "none loaded"}`);
} catch (e) {
  console.log(`Status   : ${e.code ?? e.message}`);
}

const { data: models, loaded_model } = await client.models.list();
console.log(`\nModels (${models.length} installed, loaded=${loaded_model ?? "none"}):`);
for (const m of models) {
  const gb = ((m.size_bytes ?? 0) / 1e9).toFixed(1);
  const caps = Object.entries(m.capabilities ?? {})
    .filter(([, v]) => v)
    .map(([k]) => k[0].toUpperCase())
    .join("");
  console.log(`  - ${m.name ?? m.id}  ${gb} GB  [${caps || "-"}]${m.loaded ? " <-- loaded" : ""}`);
}

try {
  const rt = await client.runtime.status();
  console.log(
    `\nRuntime  : engine=${rt.engine} running=${rt.server_running} ctx=${rt.context_size} in_flight=${rt.in_flight_requests}`,
  );
} catch (e) {
  console.log(`Runtime  : ${e.code ?? e.message}`);
}

try {
  const hw = await client.runtime.hardware();
  const gpus = hw.gpus ?? [];
  console.log(`Hardware : RAM=${hw.system_ram_gb} GB, GPUs=${gpus.length}`);
  for (const g of gpus.slice(0, 4)) {
    console.log(`           - ${g.name ?? g.device_name ?? JSON.stringify(g).slice(0, 60)}`);
  }
} catch (e) {
  console.log(`Hardware : ${e.code ?? e.message}`);
}

const skills = await client.skills.list();
console.log(`\nSkills   : ${skills.data?.length ?? 0} available`);
const mcp = await client.mcp.list();
console.log(`MCP      : ${mcp.data?.length ?? 0} configured`);

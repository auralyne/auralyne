// Bench one llama-server config: spawn -> health -> fixed gen -> timings -> kill.
// Usage: node bench.mjs '<json overrides>'   e.g. '{"n-cpu-moe":"16","moe-cache-mib":"2048"}'
// Prints one JSON line: {cfg, ok, decode_tps, prompt_tps, draft_acc, err}
import { spawn } from 'child_process';
import { readFileSync, openSync } from 'fs';

const EXE = 'C:/Users/Admin/Desktop/Auralyne tchat/data/runtime/active/llama-server.exe';
const overrides = JSON.parse(process.argv[2] || '{}');
const PORT = +(process.env.BENCH_PORT || 8090);
const BASE_FILE = process.env.BENCH_BASE || 'C:/Users/Admin/AppData/Local/Temp/bench_base_args.txt';

// base args (one per line)
let argv = readFileSync(BASE_FILE, 'utf8')
  .split('\n').map(s => s.trim()).filter(Boolean);

// apply overrides: "--key value" pairs; value "" removes the flag+value
const setArg = (key, val) => {
  const ki = argv.indexOf(key);
  if (ki >= 0) { argv.splice(ki, 2); }
  if (val === true) { argv.push(key); return; }
  if (val !== '' && val !== null && val !== undefined && val !== false) argv.push(key, String(val));
};
for (const [k, v] of Object.entries(overrides)) {
  if (k === '__remove') { for (const f of v) setArg(f, ''); continue; }
  setArg('--' + k, v);
}

const out = openSync('C:/Users/Admin/AppData/Local/Temp/bench_srv.log', 'w');
const err = openSync('C:/Users/Admin/AppData/Local/Temp/bench_srv_err.log', 'w');
const child = spawn(EXE, argv, { stdio: ['ignore', out, err], windowsHide: true });

const result = { cfg: overrides, ok: false };
const deadline = Date.now() + 300000;
try {
  // wait health
  let ready = false;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) break;
    try {
      const r = await fetch(`http://127.0.0.1:${PORT}/health`, { signal: AbortSignal.timeout(2000) });
      if (r.ok) { ready = true; break; }
    } catch {}
    await new Promise(r => setTimeout(r, 2000));
  }
  if (!ready) { result.err = 'not_ready'; throw new Error('not_ready'); }

  // warmup: fill MoE caches, then measure steady-state decode
  const filler = 'The quick brown fox jumps over the lazy dog. '.repeat(160);
  const mkBody = (n) => JSON.stringify({
    messages: [
      { role: 'system', content: filler },
      { role: 'user', content: 'In one short paragraph, explain what attention is in transformers.' },
    ],
    max_tokens: n, temperature: 0, seed: 42, stream: false, timings_per_token: true,
  });
  try {
    await fetch(`http://127.0.0.1:${PORT}/v1/chat/completions`, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: mkBody(80), signal: AbortSignal.timeout(300000),
    });
  } catch {}
  const t0 = Date.now();
  const resp = await fetch(`http://127.0.0.1:${PORT}/v1/chat/completions`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: mkBody(220),
    signal: AbortSignal.timeout(600000),
  });
  const j = await resp.json();
  const tm = j.timings || {};
  result.ok = true;
  result.decode_tps = +(tm.predicted_per_second || 0).toFixed(2);
  result.prompt_tps = +(tm.prompt_per_second || 0).toFixed(1);
  result.prompt_n = tm.prompt_n;
  result.pred_n = tm.predicted_n;
  result.draft_acc = tm.draft_n ? +(tm.draft_n_accepted / tm.draft_n).toFixed(2) : null;
  result.elapsed_s = +((Date.now() - t0) / 1000).toFixed(0);
} catch (e) {
  result.err = String(e.message || e).slice(0, 200);
  // grab last stderr lines for diagnosis
  try {
    const tail = readFileSync('C:/Users/Admin/AppData/Local/Temp/bench_srv_err.log', 'utf8').trim().split('\n').slice(-4).join(' | ');
    result.stderr_tail = tail.slice(0, 400);
  } catch {}
} finally {
  try { child.kill('SIGKILL'); } catch {}
  await new Promise(r => setTimeout(r, 1500));
  try { process.kill(child.pid); } catch {}
}
console.log(JSON.stringify(result));
process.exit(0);

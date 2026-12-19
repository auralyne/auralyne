// Minimal CDP evaluator: node cdp_eval.mjs <expr-file> [timeout-ms]
// Evaluates the file contents as an async JS expression on the first
// http(s) page target and prints the JSON result.
import { readFileSync } from 'node:fs';

const expr = readFileSync(process.argv[2], 'utf8');
const timeout = Number(process.argv[3] || 30000);

const targets = await (await fetch('http://localhost:9223/json')).json();
const page = targets.find(t => t.type === 'page' && t.url.startsWith('http'));
if (!page) { console.error('no page target'); process.exit(1); }

const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0;
const pending = new Map();
const send = (method, params = {}) => new Promise((res, rej) => {
  const mid = ++id;
  pending.set(mid, { res, rej });
  ws.send(JSON.stringify({ id: mid, method, params }));
});
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    const { res, rej } = pending.get(m.id);
    pending.delete(m.id);
    m.error ? rej(new Error(m.error.message)) : res(m.result);
  }
};
await new Promise(r => { ws.onopen = r; });
await send('Runtime.enable');
const out = await Promise.race([
  send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true, timeout }),
  new Promise((_, rej) => setTimeout(() => rej(new Error('eval timeout')), timeout + 5000)),
]);
if (out.exceptionDetails) {
  console.log('EXC:', JSON.stringify(out.exceptionDetails.exception?.description || out.exceptionDetails.text));
} else {
  console.log(JSON.stringify(out.result?.value ?? out.result, null, 1)?.slice(0, 6000));
}
ws.close();
process.exit(0);

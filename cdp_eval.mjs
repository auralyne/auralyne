// Evaluate a JS expression in the Auralyne webview via CDP (port 9222).
// Usage: node cdp_eval.mjs '<expression>'
const expr = process.argv[2];
if (!expr) { console.error('usage: node cdp_eval.mjs <expr>'); process.exit(1); }

const list = await (await fetch('http://localhost:9222/json')).json();
const page = list.find(t => t.type === 'page' && (t.url.includes('localhost:1420') || t.url.includes('tauri.localhost')));
if (!page) { console.error('page target not found', JSON.stringify(list)); process.exit(1); }

const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0;
const pending = new Map();
const send = (method, params) => new Promise((res, rej) => {
  const mid = ++id;
  pending.set(mid, { res, rej });
  ws.send(JSON.stringify({ id: mid, method, params }));
});
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { res, rej } = pending.get(msg.id);
    pending.delete(msg.id);
    msg.error ? rej(new Error(JSON.stringify(msg.error))) : res(msg.result);
  }
};
await new Promise(r => ws.onopen = r);
const result = await send('Runtime.evaluate', {
  expression: expr,
  awaitPromise: true,
  returnByValue: true,
});
if (result.exceptionDetails) {
  console.error('EXCEPTION:', JSON.stringify(result.exceptionDetails, null, 2));
  process.exit(2);
}
console.log(JSON.stringify(result.result.value ?? result.result, null, 2));
ws.close();
process.exit(0);

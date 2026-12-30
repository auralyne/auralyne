// Navigate the Auralyne webview page to a URL via CDP (port 9222).
const url = process.argv[2];
if (!url) { console.error('usage: node cdp_navigate.mjs <url>'); process.exit(1); }
const list = await (await fetch('http://localhost:9222/json')).json();
const page = list.find(t => t.type === 'page');
if (!page) { console.error('no page target'); process.exit(1); }
const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0; const pending = new Map();
const send = (m, p) => new Promise((res, rej) => { const i = ++id; pending.set(i, {res, rej}); ws.send(JSON.stringify({id: i, method: m, params: p})); });
ws.onmessage = ev => { const msg = JSON.parse(ev.data); if (msg.id && pending.has(msg.id)) { const {res, rej} = pending.get(msg.id); pending.delete(msg.id); msg.error ? rej(new Error(JSON.stringify(msg.error))) : res(msg.result); } };
await new Promise(r => ws.onopen = r);
await send('Page.enable', {});
await send('Page.navigate', { url });
console.log('navigated to', url);
ws.close(); process.exit(0);

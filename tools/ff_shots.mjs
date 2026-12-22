// Screenshot the Free Fall overlay states for the What's New popup.
// Opens freefall-overlay.html in a throwaway CDP target with a mocked
// window.__TAURI__ (status payload per ?shot=) and captures the webview.
// Usage: node tools/ff_shots.mjs
import { writeFileSync } from 'node:fs';

const CDP = 'http://localhost:9223';
const OUT = 'src/assets/whatsnew';

const MOCK = `
(function () {
    var shot = new URLSearchParams(location.search).get('shot') || 'compose';
    var base = {
        installed: true, provisioned: true, phase: 'idle', phase_detail: '',
        task_title: '', task_state: '', label: '', label_detail: '',
        current_action: '', last_say: '', last_error: '', resume_in: 0,
        model_label: 'OpenAI · gpt-4o', vision_ok: true,
        external_provider: true, events_count: 0
    };
    var states = {
        compose: {},
        running: {
            phase: 'running',
            task_title: 'Open Chrome and summarize the latest AI news',
            task_state: 'active', label: 'Working',
            current_action: 'press ctrl+l', last_say: 'Opening Chrome…'
        },
        thinking: {
            phase: 'running',
            task_title: 'Organize my desktop files by type',
            task_state: 'active', label: 'Thinking',
            current_action: '', last_say: ''
        },
        compact: {
            phase: 'running',
            task_title: 'Fill out the form on the current page',
            task_state: 'done', label: 'Listening',
            last_say: 'Form filled — check the result.'
        }
    };
    var s = Object.assign({}, base, states[shot] || {});
    window.__TAURI__ = {
        invoke: function (cmd) {
            if (cmd === 'freefall_status') return Promise.resolve(s);
            if (cmd === 'freefall_expand_overlay' || cmd === 'freefall_stop' ||
                cmd === 'freefall_hide_overlay' || cmd === 'freefall_send_text' ||
                cmd === 'freefall_submit_task' || cmd === 'freefall_confirm') {
                return Promise.resolve(cmd === 'freefall_send_text' || cmd === 'freefall_submit_task' ? true : undefined);
            }
            return Promise.resolve(undefined);
        },
        event: {
            listen: function () { return Promise.resolve(function () {}); }
        }
    };
})();
`;

const shots = [
    { name: 'ff-compose', shot: 'compose', w: 400, h: 600 },
    { name: 'ff-running', shot: 'running', w: 400, h: 600 },
    { name: 'ff-thinking', shot: 'thinking', w: 400, h: 600 },
    { name: 'ff-compact', shot: 'compact', w: 400, h: 72 },
];

let msgId = 0;
async function rpc(ws, method, params = {}) {
    return new Promise((res, rej) => {
        const id = ++msgId;
        const onMsg = (ev) => {
            const m = JSON.parse(ev.data);
            if (m.id === id) {
                ws.removeEventListener('message', onMsg);
                m.error ? rej(new Error(m.error.message)) : res(m.result);
            }
        };
        ws.addEventListener('message', onMsg);
        ws.send(JSON.stringify({ id, method, params }));
    });
}

for (const s of shots) {
    // Create a fresh tab target.
    const created = await (await fetch(`${CDP}/json/new?${encodeURIComponent(`http://localhost:1420/freefall-overlay.html?shot=${s.shot}`)}`, { method: 'PUT' })).json();
    const ws = new WebSocket(created.webSocketDebuggerUrl);
    await new Promise(r => { ws.onopen = r; });
    await rpc(ws, 'Page.enable');
    await rpc(ws, 'Page.addScriptToEvaluateOnNewDocument', { source: MOCK });
    await rpc(ws, 'Emulation.setDeviceMetricsOverride', {
        width: s.w, height: s.h, deviceScaleFactor: 2, mobile: false
    });
    await rpc(ws, 'Page.navigate', { url: `http://localhost:1420/freefall-overlay.html?shot=${s.shot}` });
    await new Promise(r => setTimeout(r, 1400));
    const shot = await rpc(ws, 'Page.captureScreenshot', { format: 'png' });
    writeFileSync(`${OUT}/${s.name}.png`, Buffer.from(shot.data, 'base64'));
    console.log('saved', s.name);
    ws.close();
    await fetch(`${CDP}/json/close/${created.id}`).catch(() => {});
}
process.exit(0);

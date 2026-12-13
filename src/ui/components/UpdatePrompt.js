// Auralyne self-update popup.
//
// The Rust updater emits `auralyne-update` events (checking → available →
// downloading → ready) and persists the last state under the app-data
// update dir. This component listens for those events, shows download
// progress, and — once the installer is downloaded — offers
// "Restart to install" / "Later". Dismissing does NOT cancel the update:
// the pending marker makes the next launch install it silently.
import { t, getLang } from '../../i18n/index.js';
import { tauriClient } from '../../backend/TauriClient.js';

const STYLE_ID = 'auralyne-update-styles';

function ensureStyles() {
    if (document.getElementById(STYLE_ID)) return;
    const style = document.createElement('style');
    style.id = STYLE_ID;
    style.textContent = `
        .auralyne-update-overlay {
            position: fixed; inset: 0; z-index: 10060;
            background: rgba(0,0,0,0.45);
            display: flex; align-items: center; justify-content: center;
            animation: auralyne-update-fade .25s ease;
        }
        @keyframes auralyne-update-fade { from { opacity: 0; } to { opacity: 1; } }
        .auralyne-update-card {
            width: 380px; max-width: calc(100vw - 48px);
            background: var(--bg-secondary, #1e2420);
            border: 1px solid var(--border-color, rgba(255,255,255,0.08));
            border-radius: 14px; padding: 22px 22px 18px;
            color: var(--text-primary, #e8ece9);
            font-family: inherit;
            box-shadow: 0 18px 50px rgba(0,0,0,0.45);
            animation: auralyne-update-pop .3s cubic-bezier(.2,.9,.3,1.2);
        }
        @keyframes auralyne-update-pop { from { transform: translateY(14px) scale(.97); opacity: 0; } to { transform: none; opacity: 1; } }
        .auralyne-update-title { font-size: 17px; font-weight: 600; margin: 0 0 4px; }
        .auralyne-update-sub { font-size: 12.5px; opacity: .65; margin: 0 0 14px; }
        .auralyne-update-bar {
            height: 6px; border-radius: 3px; overflow: hidden;
            background: rgba(255,255,255,0.08); margin: 10px 0 6px;
        }
        .auralyne-update-bar > div {
            height: 100%; border-radius: 3px;
            background: var(--accent-primary, #7fb069);
            transition: width .3s ease;
        }
        .auralyne-update-pct { font-size: 11.5px; opacity: .6; text-align: right; }
        .auralyne-update-actions { display: flex; gap: 10px; justify-content: flex-end; margin-top: 16px; }
        .auralyne-update-btn {
            border: none; border-radius: 8px; padding: 8px 16px;
            font-size: 13px; font-weight: 500; cursor: pointer;
            font-family: inherit;
        }
        .auralyne-update-btn-primary { background: var(--accent-primary, #7fb069); color: #0e130e; }
        .auralyne-update-btn-primary:hover { filter: brightness(1.08); }
        .auralyne-update-btn-secondary {
            background: transparent; color: inherit;
            border: 1px solid rgba(255,255,255,0.15);
        }
        .auralyne-update-btn-secondary:hover { background: rgba(255,255,255,0.06); }
    `;
    document.head.appendChild(style);
}

function fmtSize(bytes) {
    if (!bytes) return '';
    const units = ['o', 'Ko', 'Mo', 'Go'];
    let v = bytes, i = 0;
    while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
    return `${v.toFixed(v >= 100 || i === 0 ? 0 : 1)} ${units[i]}`;
}

export function initUpdatePrompt() {
    if (!window.__TAURI__) return;
    ensureStyles();

    let overlay = null;
    let lastStage = null;

    const remove = () => {
        overlay?.remove();
        overlay = null;
    };

    const showCard = (html) => {
        if (!overlay) {
            overlay = document.createElement('div');
            overlay.className = 'auralyne-update-overlay';
            document.body.appendChild(overlay);
        }
        overlay.innerHTML = `<div class="auralyne-update-card">${html}</div>`;
        overlay.querySelector('#auralyne-update-restart')?.addEventListener('click', async () => {
            try { await tauriClient.invoke('app_update_restart'); }
            catch (e) { console.warn('[UPDATER] restart failed:', e); }
        });
        overlay.querySelector('#auralyne-update-later')?.addEventListener('click', async () => {
            remove();
            try { await tauriClient.invoke('app_update_dismiss'); } catch (e) { /* noop */ }
        });
    };

    const onState = (s) => {
        if (!s || !s.stage) return;
        lastStage = s.stage;
        const version = s.version || s.tag || '';
        const cleanVer = version.replace(/^v/i, '');
        switch (s.stage) {
            case 'checking':
            case 'available':
            case 'uptodate':
            case 'error':
            case 'dismissed':
                if (s.stage !== 'available') remove();
                break;
            case 'downloading': {
                const pct = s.total ? Math.round((s.downloaded / s.total) * 100) : 0;
                showCard(`
                    <h2 class="auralyne-update-title">${t('Auralyne update available')}</h2>
                    <p class="auralyne-update-sub">${t('Downloading version')} ${cleanVer} — ${fmtSize(s.total)}</p>
                    <div class="auralyne-update-bar"><div style="width:${pct}%"></div></div>
                    <div class="auralyne-update-pct">${pct}%</div>
                `);
                break;
            }
            case 'ready':
                showCard(`
                    <h2 class="auralyne-update-title">${t('Auralyne update ready')}</h2>
                    <p class="auralyne-update-sub">${t('Version')} ${cleanVer} ${t('is downloaded. Restart Auralyne to install it — your chats, settings and models are kept.')} ${fmtSize(s.size)}</p>
                    <div class="auralyne-update-actions">
                        <button type="button" class="auralyne-update-btn auralyne-update-btn-secondary" id="auralyne-update-later">${t('Later')}</button>
                        <button type="button" class="auralyne-update-btn auralyne-update-btn-primary" id="auralyne-update-restart">${t('Restart to install')}</button>
                    </div>
                `);
                break;
        }
    };

    // Live events + persisted state for late-joining frontend.
    if (window.__TAURI__?.event?.listen) {
        window.__TAURI__.event.listen('auralyne-update', (e) => onState(e.payload));
    }
    tauriClient.invoke('app_update_status')
        .then(onState)
        .catch(() => {});
}

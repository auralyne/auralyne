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
            background: color-mix(in srgb, var(--bg-primary, #101013) 42%, transparent);
            -webkit-backdrop-filter: blur(22px) saturate(1.5);
            backdrop-filter: blur(22px) saturate(1.5);
            display: flex; align-items: center; justify-content: center;
            animation: auralyne-update-fade .25s ease;
        }
        @keyframes auralyne-update-fade { from { opacity: 0; } to { opacity: 1; } }
        .auralyne-update-card {
            width: 400px; max-width: calc(100vw - 48px);
            background: color-mix(in srgb, var(--bg-secondary, #1e2420) 78%, transparent);
            -webkit-backdrop-filter: blur(14px) saturate(1.3);
            backdrop-filter: blur(14px) saturate(1.3);
            border: 1px solid color-mix(in srgb, var(--accent, #8bc176) 22%, var(--border-color, rgba(255,255,255,0.08)));
            border-radius: 16px; padding: 24px 24px 20px;
            color: var(--text-primary, #e8ece9);
            font-family: inherit;
            box-shadow: 0 24px 70px rgba(0,0,0,0.5), 0 0 0 1px rgba(255,255,255,0.03) inset;
            animation: auralyne-update-pop .35s cubic-bezier(.2,.9,.3,1.2);
        }
        @keyframes auralyne-update-pop { from { transform: translateY(14px) scale(.97); opacity: 0; } to { transform: none; opacity: 1; } }
        .auralyne-update-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-bottom: 6px; }
        .auralyne-update-title { font-size: 18px; font-weight: 650; margin: 0; letter-spacing: -0.01em; }
        .auralyne-update-badge {
            display: inline-flex; align-items: center; gap: 6px;
            font-size: 11px; font-weight: 600; letter-spacing: .04em; text-transform: uppercase;
            padding: 4px 10px; border-radius: 999px; white-space: nowrap;
            color: var(--accent, #8bc176);
            background: color-mix(in srgb, var(--accent, #8bc176) 14%, transparent);
            border: 1px solid color-mix(in srgb, var(--accent, #8bc176) 35%, transparent);
        }
        .auralyne-update-dot {
            width: 7px; height: 7px; border-radius: 50%;
            background: var(--accent, #8bc176);
            animation: auralyne-update-pulse 1.6s ease-in-out infinite;
        }
        @keyframes auralyne-update-pulse { 0%,100% { opacity: 1; transform: scale(1); } 50% { opacity: .45; transform: scale(.8); } }
        .auralyne-update-sub { font-size: 13px; line-height: 1.55; opacity: .72; margin: 10px 0 0; }
        .auralyne-update-size { font-family: var(--font-mono, monospace); font-size: 11px; opacity: .5; margin-top: 8px; }
        .auralyne-update-bar {
            height: 6px; border-radius: 3px; overflow: hidden;
            background: rgba(255,255,255,0.08); margin: 10px 0 6px;
        }
        .auralyne-update-bar > div {
            height: 100%; border-radius: 3px;
            background: var(--accent, #8bc176);
            transition: width .3s ease;
        }
        .auralyne-update-pct { font-size: 11.5px; opacity: .6; text-align: right; }
        .auralyne-update-actions { display: flex; gap: 10px; justify-content: flex-end; margin-top: 18px; }
        .auralyne-update-btn {
            border: none; border-radius: 9px; padding: 9px 18px;
            font-size: 13px; font-weight: 550; cursor: pointer;
            font-family: inherit;
            transition: transform .15s ease, filter .15s ease;
        }
        .auralyne-update-btn:active { transform: scale(.97); }
        .auralyne-update-btn-primary { background: var(--accent, #8bc176); }
        .auralyne-update-btn-primary:hover { filter: brightness(1.1); }
        .auralyne-update-btn-secondary {
            background: transparent; color: inherit;
            border: 1px solid color-mix(in srgb, var(--accent, #8bc176) 30%, transparent);
        }
        .auralyne-update-btn-secondary:hover { background: color-mix(in srgb, var(--accent, #8bc176) 10%, transparent); }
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

/* Pick readable text color for the accent-colored primary button by
   relative luminance — accents range from pale yellow to deep magenta
   depending on the active wildlife theme. */
function applyAccentContrast(root) {
    const btn = root.querySelector('.auralyne-update-btn-primary');
    if (!btn) return;
    const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#8bc176';
    const m = accent.match(/^#?([0-9a-f]{6})$/i);
    if (!m) { btn.style.color = '#101013'; return; }
    const n = parseInt(m[1], 16);
    const lum = (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
    btn.style.color = lum > 0.62 ? '#101013' : '#f4f6f2';
    btn.style.boxShadow = `0 6px 24px color-mix(in srgb, ${accent} 40%, transparent)`;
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
            case 'downloading':
                // Silent: the update downloads in the background with no
                // popup — the user is only prompted once it is ready.
                remove();
                break;
            case 'ready':
                showCard(`
                    <div class="auralyne-update-head">
                        <h2 class="auralyne-update-title">${t('Auralyne {version} is ready', { version: cleanVer })}</h2>
                        <span class="auralyne-update-badge"><span class="auralyne-update-dot"></span>${t('Ready to install')}</span>
                    </div>
                    <p class="auralyne-update-sub">${t('Everything is downloaded and waiting. Restart whenever suits you — your chats, settings and models stay exactly as they are.')}</p>
                    <div class="auralyne-update-size">${fmtSize(s.size)}</div>
                    <div class="auralyne-update-actions">
                        <button type="button" class="auralyne-update-btn auralyne-update-btn-secondary" id="auralyne-update-later">${t('Later')}</button>
                        <button type="button" class="auralyne-update-btn auralyne-update-btn-primary" id="auralyne-update-restart">${t('Restart to install')}</button>
                    </div>
                `);
                applyAccentContrast(overlay);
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

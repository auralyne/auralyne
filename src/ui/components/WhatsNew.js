// "What's New" popup — multi-page release notes shown once per version
// after an update installs. Only versions with an entry in
// src/whatsnew/releases.js trigger it; users can skip or disable it
// forever from the footer checkbox.
import { getVersion } from '@tauri-apps/api/app';
import { t } from '../../i18n/index.js';
import auralyneLogo from '../../assets/auralyne-logo.png';
import { WHATSNEW_RELEASES } from '../../whatsnew/releases.js';

const STYLE_ID = 'auralyne-whatsnew-styles';
const LS_LAST = 'auralyne_whatsnew_last_version';
const LS_DISABLED = 'auralyne_whatsnew_disabled';

function ensureStyles() {
    if (document.getElementById(STYLE_ID)) return;
    const style = document.createElement('style');
    style.id = STYLE_ID;
    style.textContent = `
        .auralyne-wn-overlay {
            position: fixed; inset: 0; z-index: 10070;
            background: rgba(0,0,0,0.55);
            backdrop-filter: blur(4px);
            display: flex; align-items: center; justify-content: center;
            animation: auralyne-wn-fade .25s ease;
            padding: 24px;
        }
        @keyframes auralyne-wn-fade { from { opacity: 0; } to { opacity: 1; } }
        .auralyne-wn-card {
            width: min(680px, 100%);
            height: min(640px, calc(100vh - 48px));
            display: flex; flex-direction: column;
            background: var(--bg-secondary, #1e2420);
            border: 1px solid var(--border-color, rgba(255,255,255,0.08));
            border-radius: 18px;
            color: var(--text-primary, #e8ece9);
            font-family: inherit;
            box-shadow: 0 24px 70px rgba(0,0,0,0.5);
            overflow: hidden;
            animation: auralyne-wn-pop .3s cubic-bezier(.2,.9,.3,1.15);
        }
        @keyframes auralyne-wn-pop { from { transform: translateY(16px) scale(.97); opacity: 0; } to { transform: none; opacity: 1; } }
        .auralyne-wn-head {
            display: flex; align-items: center; gap: 12px;
            padding: 18px 24px 14px;
            border-bottom: 1px solid rgba(255,255,255,0.06);
            flex-shrink: 0;
        }
        .auralyne-wn-logo { width: 34px; height: 34px; border-radius: 9px; object-fit: cover; }
        .auralyne-wn-head-text { display: flex; flex-direction: column; gap: 1px; min-width: 0; }
        .auralyne-wn-title { font-size: 16px; font-weight: 700; margin: 0; }
        .auralyne-wn-version { font-size: 12px; opacity: .55; }
        .auralyne-wn-body {
            flex: 1; min-height: 0; overflow-y: auto;
            padding: 22px 28px;
            display: flex; flex-direction: column; gap: 14px;
        }
        .auralyne-wn-page-title { font-size: 17px; font-weight: 650; margin: 0 0 4px; }
        .auralyne-wn-page-body { font-size: 13.5px; line-height: 1.65; opacity: .85; margin: 0; }
        .auralyne-wn-page-body p { margin: 0 0 10px; }
        .auralyne-wn-page-body p:last-child { margin-bottom: 0; }
        .auralyne-wn-img {
            width: 100%; border-radius: 12px; margin-top: 6px;
            border: 1px solid rgba(255,255,255,0.08);
            display: block; object-fit: cover; max-height: 300px;
            background: rgba(255,255,255,0.03);
        }
        .auralyne-wn-dots { display: flex; gap: 6px; align-items: center; }
        .auralyne-wn-dot {
            width: 7px; height: 7px; border-radius: 50%;
            background: rgba(255,255,255,0.18); transition: background .2s ease, transform .2s ease;
        }
        .auralyne-wn-dot.active { background: var(--accent-primary, #7fb069); transform: scale(1.25); }
        .auralyne-wn-foot {
            display: flex; align-items: center; gap: 14px;
            padding: 14px 24px;
            border-top: 1px solid rgba(255,255,255,0.06);
            flex-shrink: 0; flex-wrap: wrap;
        }
        .auralyne-wn-never {
            display: flex; align-items: center; gap: 8px;
            font-size: 12px; opacity: .7; cursor: pointer; user-select: none;
            margin-right: auto;
        }
        .auralyne-wn-never input { accent-color: var(--accent-primary, #7fb069); }
        .auralyne-wn-actions { display: flex; gap: 10px; margin-left: auto; }
        .auralyne-wn-btn {
            border: none; border-radius: 9px; padding: 8px 18px;
            font-size: 13px; font-weight: 600; cursor: pointer; font-family: inherit;
        }
        .auralyne-wn-btn-primary { background: var(--accent-primary, #7fb069); color: #0e130e; }
        .auralyne-wn-btn-primary:hover { filter: brightness(1.08); }
        .auralyne-wn-btn-ghost {
            background: transparent; color: inherit;
            border: 1px solid rgba(255,255,255,0.15);
        }
        .auralyne-wn-btn-ghost:hover { background: rgba(255,255,255,0.06); }
        html[data-theme="light-nature"] .auralyne-wn-head,
        html[data-theme="light-plain"] .auralyne-wn-head,
        html[data-theme="light-nature"] .auralyne-wn-foot,
        html[data-theme="light-plain"] .auralyne-wn-foot {
            border-color: rgba(30,30,26,0.08);
        }
        html[data-theme="light-nature"] .auralyne-wn-dot,
        html[data-theme="light-plain"] .auralyne-wn-dot { background: rgba(30,30,26,0.15); }
        html[data-theme="light-nature"] .auralyne-wn-btn-ghost,
        html[data-theme="light-plain"] .auralyne-wn-btn-ghost { border-color: rgba(30,30,26,0.2); }
    `;
    document.head.appendChild(style);
}

function lsGet(k) { try { return localStorage.getItem(k); } catch { return null; } }
function lsSet(k, v) { try { localStorage.setItem(k, v); } catch { /* noop */ } }

export async function initWhatsNew() {
    try {
        if (lsGet(LS_DISABLED) === '1') return;
        const version = (await getVersion()).replace(/^v/i, '');
        const release = WHATSNEW_RELEASES[version];
        if (!release || !release.pages?.length) return;
        // Already seen this version (any dismissal path records it).
        if (lsGet(LS_LAST) === version) return;
        // Let the main UI settle first — never compete with onboarding
        // or the update-restart prompt.
        setTimeout(() => showWhatsNew(version, release), 2500);
    } catch (e) {
        console.warn('[WhatsNew] init failed:', e);
    }
}

function showWhatsNew(version, release) {
    ensureStyles();
    const pages = release.pages;
    let page = 0;
    let neverShow = false;

    const overlay = document.createElement('div');
    overlay.className = 'auralyne-wn-overlay';
    document.body.appendChild(overlay);

    const esc = (s) => String(s ?? '').replace(/[&<>"']/g, c =>
        ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

    const bodyHtml = (p) => {
        const paras = Array.isArray(p.body) ? p.body : [p.body];
        const text = paras.filter(Boolean).map(x => `<p>${esc(x)}</p>`).join('');
        const img = p.image ? `<img class="auralyne-wn-img" src="${esc(p.image)}" alt="" />` : '';
        return `${p.title ? `<h3 class="auralyne-wn-page-title">${esc(p.title)}</h3>` : ''}<div class="auralyne-wn-page-body">${text}</div>${img}`;
    };

    const render = () => {
        const p = pages[page];
        const last = page === pages.length - 1;
        overlay.innerHTML = `
            <div class="auralyne-wn-card" role="dialog" aria-modal="true">
                <div class="auralyne-wn-head">
                    <img class="auralyne-wn-logo" src="${auralyneLogo}" alt="Auralyne" />
                    <div class="auralyne-wn-head-text">
                        <h2 class="auralyne-wn-title">${t("What's new in Auralyne")}</h2>
                        <span class="auralyne-wn-version">v${esc(version)}</span>
                    </div>
                </div>
                <div class="auralyne-wn-body">${bodyHtml(p)}</div>
                <div class="auralyne-wn-foot">
                    <label class="auralyne-wn-never">
                        <input type="checkbox" id="auralyne-wn-never" ${neverShow ? 'checked' : ''} />
                        ${t('Never show update info again')}
                    </label>
                    <div class="auralyne-wn-dots">
                        ${pages.map((_, i) => `<span class="auralyne-wn-dot ${i === page ? 'active' : ''}"></span>`).join('')}
                    </div>
                    <div class="auralyne-wn-actions">
                        <button type="button" class="auralyne-wn-btn auralyne-wn-btn-ghost" id="auralyne-wn-skip">${t('Skip')}</button>
                        ${last
                            ? `<button type="button" class="auralyne-wn-btn auralyne-wn-btn-primary" id="auralyne-wn-next">${t('Get started')}</button>`
                            : `<button type="button" class="auralyne-wn-btn auralyne-wn-btn-primary" id="auralyne-wn-next">${t('Next')}</button>`}
                    </div>
                </div>
            </div>`;

        overlay.querySelector('#auralyne-wn-never').addEventListener('change', (e) => {
            neverShow = e.target.checked;
            if (neverShow) lsSet(LS_DISABLED, '1'); else lsSet(LS_DISABLED, '0');
        });
        overlay.querySelector('#auralyne-wn-skip').addEventListener('click', close);
        overlay.querySelector('#auralyne-wn-next').addEventListener('click', () => {
            if (page < pages.length - 1) { page++; render(); }
            else close();
        });
        overlay.addEventListener('click', (e) => { if (e.target === overlay) close(); });
    };

    const close = () => {
        lsSet(LS_LAST, version);
        overlay.remove();
    };

    render();
}

// TelemetryConsent - first-launch / upgrade consent dialog for anonymous
// usage telemetry.
//
// Shown once whenever the backend reports no recorded decision
// (`decided === false`). That covers BOTH fresh installs and upgrades
// from versions that predate telemetry — silence is never treated as
// consent. The dialog offers three explicit actions:
//
//   Accept all  — grants every known category.
//   Customize   — reveals per-category checkboxes (all CHECKED by
//                 default); the user unchecks what they don't want and
//                 "Save choices" persists exactly what is checked.
//   Decline     — records an explicit all-false decision so the dialog
//                 never reappears and nothing is ever sent.
//
// The user can change or revoke every choice later in
// Settings → Privacy.

import { tauriClient } from '../../backend/TauriClient.js';
import { t } from '../../i18n/index.js';

// Display metadata for the four categories the Worker accepts. `key`
// must match the backend whitelist exactly. Exported so the Privacy
// settings section renders the same list.
export const TELEMETRY_CATEGORIES = [
    {
        key: 'gpu_vendor',
        title: 'GPU vendor',
        desc: 'Which graphics hardware runs Auralyne (NVIDIA, AMD, Intel, Apple).',
    },
    {
        key: 'operating_system',
        title: 'Operating system',
        desc: 'Windows, Linux or macOS — never the version or edition.',
    },
    {
        key: 'backend',
        title: 'Inference backend',
        desc: 'Whether tokens come from local llama.cpp or a cloud API provider.',
    },
    {
        key: 'model_family',
        title: 'Model family',
        desc: 'Broad model family only (Qwen, Llama, Gemma…) — never the exact model name.',
    },
    {
        key: 'gpu_vram_bucket',
        title: 'GPU memory range',
        desc: 'A coarse bucket of your graphics memory (e.g. 16-24 GB) — never the exact amount.',
    },
    {
        key: 'system_ram_bucket',
        title: 'Memory range',
        desc: 'A coarse bucket of your total system memory (e.g. 32-64 GB) — never the exact amount.',
    },
    {
        key: 'app_version',
        title: 'App version',
        desc: 'The major.minor version of Auralyne you run, so we can track releases.',
    },
    {
        key: 'usage_time',
        title: 'Daily usage time',
        desc: 'A coarse bucket of how long the app was in focus each day (e.g. 30-60 min) — never exact timings.',
    },
    {
        key: 'error_category',
        title: 'Error reports',
        desc: 'Anonymous counts of error types (e.g. model load, spawn failure) — never messages or details.',
    },
    {
        key: 'activation',
        title: 'Install count',
        desc: 'A one-time anonymous ping sent with your first telemetry submission to count installs — never sent again and carries no identifier.',
    },
];

function esc(s) {
    return String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

class TelemetryConsent {
    constructor() {
        this.overlay = null;
        this._shown = false;
    }

    /**
     * Check stored consent; show the dialog only when the user has
     * never decided. Safe to call on every launch — it no-ops once a
     * decision exists.
     */
    async init() {
        if (this._shown) return;
        try {
            const state = await tauriClient.getTelemetryConsent();
            if (!state || state.decided) return;
            this._shown = true;
            this.show(state);
        } catch (e) {
            // Backend unreachable (e.g. mocked web env): stay silent,
            // never block the app over telemetry.
            console.warn('[Telemetry] consent check failed:', e);
        }
    }

    show(state) {
        const categories = state?.categories || {};
        const overlay = document.createElement('div');
        overlay.className = 'settings-modal-overlay telemetry-consent-overlay';
        overlay.innerHTML = `
            <div class="settings-modal telemetry-consent-modal" role="dialog" aria-modal="true" aria-labelledby="telemetry-consent-title">
                <h3 class="settings-modal-title" id="telemetry-consent-title">${esc(t('Help improve Auralyne'))}</h3>
                <div class="settings-modal-message telemetry-consent-text">
                    <p>${esc(t('Auralyne can send anonymous usage statistics to help us understand which hardware and software configurations people run. Participation is optional — customize the categories below or decline entirely.'))}</p>
                    <p>${esc(t('Only a few predefined categories are ever transmitted — for example your GPU vendor or operating system. Your conversations, prompts, files, API keys and local paths are never sent, and everything is aggregated on Cloudflare before anything is published.'))}</p>
                    <p>${esc(t('You can change or withdraw your choice at any time in Settings → Privacy.'))}</p>
                </div>
                <div class="telemetry-consent-cats" hidden>
                    ${TELEMETRY_CATEGORIES.map(c => `
                        <label class="telemetry-consent-cat">
                            <input type="checkbox" class="telemetry-consent-check" data-cat="${c.key}" ${categories[c.key] !== false ? 'checked' : ''} />
                            <span class="telemetry-consent-cat-text">
                                <span class="telemetry-consent-cat-title">${esc(t(c.title))}</span>
                                <span class="telemetry-consent-cat-desc">${esc(t(c.desc))}</span>
                            </span>
                        </label>`).join('')}
                </div>
                <div class="settings-modal-actions telemetry-consent-actions">
                    <button type="button" class="settings-btn settings-btn-ghost" data-act="decline">${esc(t('Decline'))}</button>
                    <button type="button" class="settings-btn settings-btn-secondary" data-act="customize">${esc(t('Customize'))}</button>
                    <button type="button" class="settings-btn settings-btn-secondary" data-act="save" hidden>${esc(t('Save choices'))}</button>
                    <button type="button" class="settings-btn settings-btn-primary" data-act="accept">${esc(t('Accept all'))}</button>
                </div>
                <div class="telemetry-consent-foot">
                    <p>${esc(t('Everything is anonymized before it leaves your machine: only coarse buckets and allowlisted values are sent — never conversations, prompts, files, paths, names or identifiers. Data is aggregated on Cloudflare and only published once at least 5 contributions exist per value.'))}</p>
                    <button type="button" class="telemetry-consent-link" data-act="policy">${esc(t('Read the full telemetry policy'))}</button>
                </div>
            </div>`;
        document.body.appendChild(overlay);
        this.overlay = overlay;

        const catsBox = overlay.querySelector('.telemetry-consent-cats');
        const customizeBtn = overlay.querySelector('[data-act="customize"]');
        const saveBtn = overlay.querySelector('[data-act="save"]');

        customizeBtn.addEventListener('click', (e) => {
            // stopPropagation: this button lives inside the overlay's
            // delegated click handler — without it the bubbled event
            // would be re-read as an action and persist prematurely.
            e.stopPropagation();
            const open = catsBox.hidden;
            catsBox.hidden = !open;
            saveBtn.hidden = !open;
        });

        overlay.addEventListener('click', async (e) => {
            const btn = e.target.closest('button[data-act]');
            if (!btn) return;
            const act = btn.dataset.act;
            if (act === 'customize') return; // handled above
            if (act === 'policy') {
                // External doc — keep the dialog open.
                tauriClient.openExternalUrl('https://auralyne.github.io/telemetry.html').catch(() => {});
                return;
            }
            btn.disabled = true;
            try {
                let cats;
                if (act === 'accept') {
                    cats = Object.fromEntries(TELEMETRY_CATEGORIES.map(c => [c.key, true]));
                } else if (act === 'save') {
                    cats = {};
                    overlay.querySelectorAll('.telemetry-consent-check').forEach(cb => {
                        cats[cb.dataset.cat] = cb.checked;
                    });
                } else {
                    // decline: explicit all-false decision
                    cats = Object.fromEntries(TELEMETRY_CATEGORIES.map(c => [c.key, false]));
                }
                await tauriClient.setTelemetryConsent(cats);
            } catch (err) {
                console.error('[Telemetry] failed to save consent:', err);
            } finally {
                this.close();
            }
        });
    }

    close() {
        this.overlay?.remove();
        this.overlay = null;
        this._shown = false;
    }
}

export const telemetryConsent = new TelemetryConsent();

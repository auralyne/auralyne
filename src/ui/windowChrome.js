// Window chrome + OS theme sync for the borderless window.
//
// decorations:false removes the native title bar, so the three window
// buttons are custom DOM. Dragging is handled by data-tauri-drag-region
// attributes scattered on non-interactive surfaces (chat header, welcome
// heading, onboarding heading).
import { tauriClient } from '../backend/TauriClient.js';

function doAction(action) {
    // All three actions go through custom Rust commands — the same path
    // toggle_maximize already uses successfully. The JS window plugin
    // surface proved unreliable in this build (minimize/close did
    // nothing while maximize worked).
    const cmd =
        action === 'min' ? 'window_minimize' :
        action === 'close' ? 'window_close' :
        'toggle_maximize';
    tauriClient.invoke(cmd)
        .catch(err => console.warn('[windowChrome]', action, 'failed:', err));
}

export function initWindowChrome() {
    // Delegated binding on document: works regardless of when the buttons
    // were painted, and survives any re-render that replaces their nodes.
    document.addEventListener('click', (e) => {
        const btn = e.target.closest?.('#win-min, #win-max, #win-close');
        if (!btn) return;
        e.preventDefault();
        e.stopPropagation();
        const action = btn.id === 'win-min' ? 'min' : btn.id === 'win-max' ? 'max' : 'close';
        try { doAction(action); }
        catch (err) { console.warn('[windowChrome]', action, 'threw:', err); }
    }, true);
}

// Correct an auto-detected theme against the real Windows mode.
// WebView2's prefers-color-scheme does not always track the OS app-mode
// toggle, and a wrong first-run guess used to be stored forever. Only
// themes that were NOT picked by hand in Settings are reconciled here —
// 'auralyne_theme_src' === 'user' opts out permanently.
export async function syncThemeWithOs() {
    try {
        if (!window.__TAURI__) return;
        if (localStorage.getItem('auralyne_theme_src') === 'user') return;
        const os = await tauriClient.invoke('os_theme');
        if (os !== 'light' && os !== 'dark') return;
        const stored = localStorage.getItem('auralyne_theme') || '';
        const rawVariant = stored.includes('-')
            ? stored.split('-').slice(1).join('-')
            : (localStorage.getItem('auralyne_theme_variant') || 'nature');
        // Binary themes only: legacy 'plain' variants must not resurface —
        // data-theme="*-plain" hides .wildlife-layer (no animals at all).
        const variant = rawVariant === 'plain' ? 'nature' : rawVariant;
        const want = (os === 'light' ? 'light' : 'dark') + '-' + variant;
        if (!want.endsWith('-nature') && !want.endsWith('-plain')) return;
        localStorage.setItem('auralyne_theme', want);
        localStorage.setItem('auralyne_theme_variant', variant);
        if (document.documentElement.dataset.theme !== want) {
            document.documentElement.dataset.theme = want;
        }
    } catch (e) { /* keep the matchMedia guess */ }
}

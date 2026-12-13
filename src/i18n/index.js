// i18n core — gettext-style: the English source string IS the key.
// t('New Chat') looks the string up in the active locale dictionary;
// missing entries fall back to the key itself (English), so partial
// coverage degrades gracefully instead of showing raw keys.
//
// Locales live in ./locales/<lang>.js and only need to contain the
// strings that differ from English.
import en from './locales/en.js';
import fr from './locales/fr.js';
import es from './locales/es.js';
import de from './locales/de.js';
import hi from './locales/hi.js';
import zh from './locales/zh.js';
import ja from './locales/ja.js';

export const LANGS = ['en', 'fr', 'es', 'de', 'hi', 'zh', 'ja'];
export const LANG_NAMES = {
    en: 'English',
    fr: 'Français',
    es: 'Español',
    de: 'Deutsch',
    hi: 'हिन्दी',
    zh: '中文',
    ja: '日本語',
};

const DICTS = { en, fr, es, de, hi, zh, ja };
const LS_KEY = 'auralyne_lang';

let current = 'en';
let ready = false;
// Original attribute values for data-i18n-attrs (dataset rejects '-').
const attrOrig = new WeakMap();

function normalize(tag) {
    if (!tag || typeof tag !== 'string') return null;
    const base = tag.toLowerCase().split(/[-_]/)[0];
    return LANGS.includes(base) ? base : null;
}

// Best-effort OS language: the Rust `os_lang` command reads the Windows
// display language from the registry (WebView2's navigator.language does
// not always track it); navigator.language is the fallback everywhere.
async function detectOsLang() {
    try {
        if (window.__TAURI__) {
            const os = await window.__TAURI__.invoke('os_lang');
            const n = normalize(os);
            if (n) return n;
        }
    } catch (e) { /* fall through */ }
    return normalize(navigator.language) || 'en';
}

export async function initI18n() {
    if (ready) return current;
    const saved = normalize(localStorage.getItem(LS_KEY));
    current = saved || (await detectOsLang()) || 'en';
    applyDocumentLang();
    ready = true;
    return current;
}

export function getLang() { return current; }

export function setLang(lang) {
    const next = normalize(lang) || 'en';
    if (next === current && ready) return;
    current = next;
    try { localStorage.setItem(LS_KEY, next); } catch (e) { /* noop */ }
    applyDocumentLang();
    // Panels re-render on next open; static DOM is refreshed by callers
    // via applyStaticI18n() or the 'auralyne:lang-changed' event.
    try { window.dispatchEvent(new CustomEvent('auralyne:lang-changed', { detail: { lang: next } })); } catch (e) { /* noop */ }
}

function applyDocumentLang() {
    try {
        document.documentElement.lang = current;
        // All supported locales are LTR.
        document.documentElement.dir = 'ltr';
    } catch (e) { /* noop */ }
}

// t('Hello {name}', { name: 'A' }) -> 'Bonjour A'
export function t(key, vars) {
    if (key == null) return '';
    const src = String(key);
    let out = src;
    const dict = DICTS[current];
    if (dict && dict[src] != null) out = dict[src];
    if (vars) {
        for (const [k, v] of Object.entries(vars)) {
            out = out.split('{' + k + '}').join(String(v ?? ''));
        }
    }
    return out;
}

// Translate every [data-i18n] / [data-i18n-ph] / [data-i18n-title]
// element under root. The original English text is captured once so the
// function is idempotent across language switches.
export function applyStaticI18n(root = document) {
    if (!root || !root.querySelectorAll) return;
    root.querySelectorAll('[data-i18n]').forEach(el => {
        if (!el.dataset.i18nOrig) el.dataset.i18nOrig = el.textContent;
        el.textContent = t(el.dataset.i18nOrig.trim());
    });
    root.querySelectorAll('[data-i18n-ph]').forEach(el => {
        if (!el.dataset.i18nPhOrig) el.dataset.i18nPhOrig = el.getAttribute('placeholder') || '';
        el.setAttribute('placeholder', t(el.dataset.i18nPhOrig));
    });
    root.querySelectorAll('[data-i18n-title]').forEach(el => {
        if (!el.dataset.i18nTitleOrig) el.dataset.i18nTitleOrig = el.getAttribute('title') || '';
        el.setAttribute('title', t(el.dataset.i18nTitleOrig));
    });
    // Generic attribute translation: data-i18n-attrs="attr1,attr2"
    // translates each listed attribute using its own current value as key.
    // (dataset keys cannot contain '-', so originals live in a WeakMap.)
    root.querySelectorAll('[data-i18n-attrs]').forEach(el => {
        if (!attrOrig.has(el)) attrOrig.set(el, {});
        const store = attrOrig.get(el);
        const attrs = (el.dataset.i18nAttrs || '').split(',').map(s => s.trim()).filter(Boolean);
        for (const attr of attrs) {
            if (!(attr in store)) store[attr] = el.getAttribute(attr) || '';
            el.setAttribute(attr, t(store[attr]));
        }
    });
}

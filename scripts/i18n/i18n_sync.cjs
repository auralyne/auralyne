// i18n dictionary sync: extract every t('...') key used in src/, translate
// the missing ones via MyMemory, and rewrite locales/<lang>.js preserving
// existing hand-written entries.
const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..', '..', 'src');
const LOC_DIR = path.join(ROOT, 'i18n', 'locales');
const LANGS = ['fr', 'es', 'de', 'hi', 'zh', 'ja'];

// Keys that are built dynamically or live outside t() literals.
const MANUAL_KEYS = [
    'Discover', 'Downloads', 'Favorites',
    'Ask', 'Code', 'Standard', 'Bypass',
    'Good morning.', 'Good afternoon.', 'Good evening.',
    'Good morning {name}.', 'Good afternoon {name}.', 'Good evening {name}.',
    'Minimize', 'Maximize', 'Close',
    'Autonomy level:', 'available in Code mode',
    'Core', 'Main', 'Sub-skill',
    'I have an idea I want to explore: ',
    'I want to build something: ',
    'Help me understand: ',
    'I want to analyze this file: ',
    'I want to build something with this file: ',
    '{n} project(s) attached', '{n} file(s) attached',
    '{n} chats', '{n} files',
    'downloaded',
    // Dynamic t(var) values — library categories
    'Coding', 'General Purpose', 'Reasoning', 'Vision', 'Multimodal',
    'Image Generation', 'Video Generation', 'Audio', 'Embedding',
    'Small Models', 'MoE Models', 'Uncensored',
    'Models specialized in programming', 'All-purpose assistants',
    'Reasoning and logic', 'Image understanding', 'Text, image and audio',
    'Image generation', 'Video generation',
    'Audio transcription and generation', 'Vector representations',
    'Lightweight, fast models', 'Mixture of Experts architectures',
    'Models with fewer restrictions',
    // Recommendations tags + misc dynamic labels
    'Generalist', 'Fast', 'Tool', 'Pack', 'MCP',
    'model', 'models', 'installed', 'tools', 'tokens',
    'Info', 'Success', 'Warning', 'Error', 'Update', 'News',
    'Confirmation', 'Progress',
    'Excellent', 'Compatible', 'Limited', 'Discouraged', 'Incompatible', 'Unknown',
    'Official', 'Local', 'optimal', 'compatible', 'limited',
    'recommended', 'scenario', 'shared', 'download',
    'trash', 'expired', 'pending', 'unread', 'partially read', 'read',
    'Analyzing...', 'Ready', 'Analysis error', 'Not supported',
    'Models unavailable.', 'Retry', 'Stop generation',
    'The current model does not support image analysis.',
    'Select a multimodal model (e.g. Qwen2.5-VL) to attach images.',
    'The file "{name}" is not supported.',
    'Supported formats: PDF, TXT, MD, DOCX, JSON, TS, RS, PY...',
    'Pasted document',
    // OAuth stage labels + catalog status (object-literal values)
    'Opening browser…', 'Waiting for authorization…', 'Finishing…',
    'Authorizing…', 'Connected',
    'catalog up to date', 'local cache', 'bundled catalog', 'empty',
];

function walk(dir, out = []) {
    for (const f of fs.readdirSync(dir)) {
        const p = path.join(dir, f);
        const st = fs.statSync(p);
        if (st.isDirectory()) walk(p, out);
        else if (/\.(js|ts)$/.test(f)) out.push(p);
    }
    return out;
}

function unescapeJs(raw) {
    return raw
        .replace(/\\'/g, "'")
        .replace(/\\"/g, '"')
        .replace(/\\n/g, '\n')
        .replace(/\\t/g, '\t');
}

function extractKeys() {
    const keys = new Set(MANUAL_KEYS);
    const re = /\bt\(\s*'((?:[^'\\]|\\.)*)'|\bt\(\s*"((?:[^"\\]|\\.)*)"/g;
    for (const file of walk(ROOT)) {
        // Skip the i18n module itself and locale files.
        if (file.includes(`${path.sep}i18n${path.sep}`)) continue;
        const s = fs.readFileSync(file, 'utf8');
        let m;
        while ((m = re.exec(s))) {
            const raw = m[1] ?? m[2];
            keys.add(unescapeJs(raw));
        }
        // Descriptor objects (SettingsPanel field/section metadata) are
        // translated at render time via t(label)/t(hint)/t(title) — collect
        // those literal values as keys too.
        if (file.endsWith('SettingsPanel.js') || file.endsWith('errors.js')) {
            const re2 = /(?:label|hint|title|desc|message): '((?:[^'\\]|\\.)*)'/g;
            while ((m = re2.exec(s))) keys.add(unescapeJs(m[1]));
        }
    }
    return [...keys].filter(k => k && k.trim().length > 0 && k.length < 400);
}

// --- Google Translate (gtx endpoint) ---
const sleep = ms => new Promise(r => setTimeout(r, ms));
const GT_LANG = { fr: 'fr', es: 'es', de: 'de', hi: 'hi', zh: 'zh-CN', ja: 'ja' };

// Protect {placeholder} tokens so MT doesn't mangle them.
function protectVars(text) {
    const vars = [];
    const masked = text.replace(/\{[^{}]+\}/g, m => {
        vars.push(m);
        return 'ZXQ' + (vars.length - 1) + 'QXZ';
    });
    return { masked, vars };
}
function restoreVars(text, vars) {
    return text.replace(/ZXQ(\d+)QXZ/g, (_, i) => vars[+i] ?? _);
}

async function translate(text, tl, attempt = 0) {
    const { masked, vars } = protectVars(text);
    const url = 'https://translate.googleapis.com/translate_a/single' +
        '?client=gtx&sl=en&tl=' + GT_LANG[tl] + '&dt=t&dj=1&q=' +
        encodeURIComponent(masked);
    const res = await fetch(url, {
        headers: {
            'User-Agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36',
            'Referer': 'https://translate.google.com/',
        },
    });
    if (res.status === 429 || res.status === 500) {
        if (attempt < 4) {
            await sleep(2000 * (attempt + 1));
            return translate(text, tl, attempt + 1);
        }
        throw new Error('HTTP ' + res.status);
    }
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const j = await res.json();
    const out = (j.sentences || []).map(s => s.trans || '').join('');
    if (!out) throw new Error('empty translation');
    return restoreVars(out, vars);
}

async function translateBatch(texts, tl) {
    const out = new Array(texts.length);
    const CONC = 2;
    let idx = 0;
    async function worker() {
        while (idx < texts.length) {
            const i = idx++;
            try {
                out[i] = await translate(texts[i], tl);
            } catch (e) {
                console.log(`  [${tl}] FAIL "${texts[i].slice(0, 40)}": ${e.message}`);
                out[i] = null;
            }
            await sleep(80);
        }
    }
    await Promise.all(Array.from({ length: CONC }, worker));
    return out;
}

async function main() {
    const keys = extractKeys();
    console.log(`Extracted ${keys.length} keys`);

    for (const lang of LANGS) {
        const file = path.join(LOC_DIR, lang + '.js');
        let dict = {};
        if (fs.existsSync(file)) {
            const mod = await import('file:///' + file.replace(/\\/g, '/'));
            dict = mod.default || {};
        }
        const missing = keys.filter(k => dict[k] == null || dict[k] === '');
        console.log(`[${lang}] ${Object.keys(dict).length} existing, ${missing.length} to translate`);
        if (!missing.length) continue;
        const translated = await translateBatch(missing, lang);
        let ok = 0;
        missing.forEach((k, i) => {
            if (translated[i]) { dict[k] = translated[i]; ok++; }
        });
        console.log(`[${lang}] translated ${ok}/${missing.length}`);
        // Write as JSON-ish ESM — safe for CJK through any pipeline.
        const body = 'export default ' + JSON.stringify(dict, null, 4) + ';\n';
        fs.writeFileSync(file, body, 'utf8');
    }
    console.log('Done.');
}

main().catch(e => { console.error(e); process.exit(1); });

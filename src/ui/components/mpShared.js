// Shared constants and helpers for MarketplacePanel (split modules).

import { modelService } from '../../services/model/ModelService.js';
import tauriClient from '../../backend/TauriClient.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import {
    marketplaceService, formatBytes, formatSpeed, formatEta,
    compatBadge, bestCompat, modelCategories, SOURCE_LABELS,
} from '../../services/marketplace/MarketplaceService.js';
import {
    topRecommended as computeTopRecommended,
    recommendedPool as computeRecommendedPool,
    baseModelKey as computeBaseModelKey,
} from '../../services/marketplace/recommendations.js';
import { notifications } from './notifications/index.js';
import { t, getLang } from '../../i18n/index.js';
import { describeError } from '../../utils/errors.js';
import logoGithub from '../../assets/marketplace/icons/github.svg';
import logoArduino from '../../assets/marketplace/icons/arduino.svg';
import logoSqlite from '../../assets/marketplace/icons/sqlite.svg';
import logoSmartHome from '../../assets/marketplace/icons/smart-home.svg';
import logoBlender from '../../assets/marketplace/icons/blender.svg';
import logoDocker from '../../assets/marketplace/icons/docker.svg';
import logoPostgres from '../../assets/marketplace/icons/postgres.svg';
import logoYoutube from '../../assets/marketplace/icons/youtube.svg';
import logoObsidian from '../../assets/marketplace/icons/obsidian.svg';
import logoNotion from '../../assets/marketplace/icons/notion.svg';
import logoDiscord from '../../assets/marketplace/icons/discord.svg';
import logoHuggingface from '../../assets/marketplace/icons/huggingface.svg';
import logoOnedrive from '../../assets/marketplace/icons/onedrive.svg';
import logoOutlook from '../../assets/marketplace/icons/outlook.svg';
import logoDropbox from '../../assets/marketplace/icons/dropbox.svg';
import logoCanva from '../../assets/marketplace/icons/canva.svg';
import logoFilesystem from '../../assets/marketplace/icons/filesystem.svg';
import logoHealth from '../../assets/marketplace/icons/health.png';

// MarketplacePanel — intelligent model marketplace.
// Multi-view shell: Discover / Explore / Categories / Hugging Face /
// My Models / Downloads / Favorites + model detail + comparator.
// All domain logic lives in Rust (marketplace module) and
// MarketplaceService; this file is presentation + orchestration only.


export function content_contains(el) {
    const c = document.getElementById('marketplace-content');
    return c ? c.contains(el) : false;
}

export const esc = (s) => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
// Raw backend/exception text -> actionable message (+ hint when known).
export const errText = (e) => {
    const d = describeError(e);
    return d.hint ? `${d.description} — ${d.hint}` : d.description;
};

// Search tolerant to spacing/punctuation: "qwen 4" must match
// "Qwen4-35B-A3B". Normalizes both haystack and query by stripping
// everything but letters/digits, then substring-matches.
export const mpNorm = (s) => String(s ?? '').toLowerCase().replace(/[^a-z0-9]+/g, '');
// Loopback MCP endpoints (Figma desktop Dev Mode, local bridges) are
// plain local HTTP services — OAuth discovery does not apply to them.
export const isLoopbackMcpUrl = (u) => {
    try {
        const h = new URL(String(u || '')).hostname.toLowerCase();
        return h === 'localhost' || h.endsWith('.localhost') || h === '::1' || h.startsWith('127.');
    } catch { return false; }
};
export const mpMatch = (fields, q) => {
    const nq = mpNorm(q);
    if (!nq) return true;
    const raw = String(q).toLowerCase();
    return fields.some(f => {
        const s = String(f ?? '');
        return s.toLowerCase().includes(raw) || mpNorm(s).includes(nq);
    });
};

// Inline SVG icon set (stroke style, 24x24 viewBox).
export const ICONS = {
    sparkles: '<path d="M12 4l1.7 4.6 4.6 1.7-4.6 1.7L12 16.6l-1.7-4.6-4.6-1.7 4.6-1.7z"/><path d="M18.5 15.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>',
    grid: '<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>',
    globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3c2.8 3.2 2.8 14.8 0 18"/><path d="M12 3c-2.8 3.2-2.8 14.8 0 18"/>',
    box: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5"/><path d="M12 12v9"/>',
    download: '<path d="M12 4v10m0 0l-4-4m4 4l4-4"/><path d="M5 15v3a1.5 1.5 0 001.5 1.5h11A1.5 1.5 0 0019 18v-3"/>',
    star: '<path d="M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z"/>',
    code: '<path d="M8.5 7L4 12l4.5 5"/><path d="M15.5 7L20 12l-4.5 5"/>',
    nodes: '<circle cx="6" cy="6" r="2.4"/><circle cx="18" cy="8" r="2.4"/><circle cx="12" cy="18" r="2.4"/><path d="M8 7.2l7.5.6M7 8l3.5 7.5M16.8 10l-3.2 6"/>',
    eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>',
    layers: '<path d="M12 3l9 5-9 5-9-5z"/><path d="M3 13l9 5 9-5"/><path d="M3 17.5l9 5 9-5" opacity="0.5"/>',
    image: '<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.5"/><path d="M4 17l5-4 4 3 3-2.5 4 3.5"/>',
    video: '<rect x="3" y="6" width="13" height="12" rx="2"/><path d="M16 10.5l5-3v9l-5-3"/>',
    audio: '<path d="M4 10v4"/><path d="M8 7v10"/><path d="M12 4v16"/><path d="M16 8v8"/><path d="M20 11v2"/>',
    link: '<path d="M10 14a4 4 0 006 0l3-3a4 4 0 00-6-6l-1.5 1.5"/><path d="M14 10a4 4 0 00-6 0l-3 3a4 4 0 006 6l1.5-1.5"/>',
    zap: '<path d="M13 3L5 13.5h5L11 21l8-10.5h-5z"/>',
    share: '<circle cx="6" cy="6" r="2.4"/><circle cx="18" cy="8" r="2.4"/><circle cx="12" cy="18" r="2.4"/><path d="M8 7l8 .5M7 8.5l4 7.5M16.5 10.5l-3.5 5.5"/>',
    unlock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 017-2.2"/>',
    plus: '<path d="M12 5v14"/><path d="M5 12h14"/>',
    extension: '<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/><path d="M13 7.5h4.5a2 2 0 012 2V13"/><path d="M7.5 13v4.5a2 2 0 002 2H13"/>',
    folder: '<path d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z"/>',
    git: '<circle cx="6" cy="6" r="2.4"/><circle cx="6" cy="18" r="2.4"/><circle cx="18" cy="8" r="2.4"/><path d="M6 8.5v7"/><path d="M18 10.5c0 4-5.5 3-9 5"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>',
    database: '<ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6"/><path d="M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>',
    alert: '<path d="M12 4l9.5 16h-19z"/><path d="M12 10v4"/><path d="M12 17.5v.5"/>',
    check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
    x: '<path d="M6 6l12 12"/><path d="M18 6L6 18"/>',
    settings: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
    swap: '<path d="M7 4L3 8l4 4"/><path d="M3 8h18"/><path d="M17 20l4-4-4-4"/><path d="M21 16H3"/>',
    arrowRight: '<path d="M5 12h14"/><path d="M13 6l6 6-6 6"/>',
    arrowUpRight: '<path d="M7 17L17 7"/><path d="M9 7h8v8"/>',
    wrench: '<path d="M14.5 6.5a4 4 0 00-5.6 5L4 16.4V20h3.6l4.9-4.9a4 4 0 005-5.6l-2.8 2.8-2.4-.6-.6-2.4z"/>',
    book: '<path d="M5 4h11a3 3 0 013 3v13H8a3 3 0 01-3-3z"/><path d="M5 17a3 3 0 013-3h11"/>',
    package: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5"/><path d="M12 12v9"/>',
    dot: '<circle cx="12" cy="12" r="4" fill="currentColor" stroke="none"/>',
    key: '<circle cx="8" cy="15" r="4"/><path d="M10.5 12.5L20 3"/><path d="M16 7l3 3"/><path d="M13.5 9.5l2.5 2.5"/>',
    // Category icons for extension listings (Lucide-style, 24x24 stroke).
    accessibility: '<circle cx="16" cy="4" r="1.2"/><path d="m18 19 1-7-6 1"/><path d="m5 8 3-3 5.5 3-2.4 3.6"/><path d="M4.2 14.5a5 5 0 0 0 6.9 6"/><path d="M13.8 17.5a5 5 0 0 0-6.9-6"/>',
    brain: '<path d="M12 5a3 3 0 1 0-6 .2 4 4 0 0 0-2.5 5.8 4 4 0 0 0 .6 6.6A4 4 0 1 0 12 18Z"/><path d="M12 5a3 3 0 1 1 6 .2 4 4 0 0 1 2.5 5.8 4 4 0 0 1-.6 6.6A4 4 0 1 1 12 18Z"/><path d="M15 13a4.5 4.5 0 0 1-3-4 4.5 4.5 0 0 1-3 4"/>',
    penLine: '<path d="M12 20h9"/><path d="M16.4 3.6a2.1 2.1 0 0 1 3 3L8 18l-4 1 1-4Z"/>',
    chart: '<path d="M3 3v18h18"/><path d="M8 17v-6"/><path d="M13 17V9"/><path d="M18 17v-9"/>',
    workflow: '<rect x="3" y="3" width="8" height="8" rx="2"/><path d="M7 11v4a2 2 0 0 0 2 2h4"/><rect x="13" y="13" width="8" height="8" rx="2"/>',
    shield: '<path d="M20 13c0 5-3.5 7.5-7.7 9a1 1 0 0 1-.6 0C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.2-2.7a1.2 1.2 0 0 1 1.6 0C14.5 3.8 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/>',
    palette: '<path d="M12 22a10 10 0 1 1 10-10c0 2.4-1.6 4-3.2 4h-2.3a2.5 2.5 0 0 0-1.8 4.2c.5.5.2 1.8-2.7 1.8Z"/><circle cx="7.5" cy="10.5" r="1"/><circle cx="12" cy="7.5" r="1"/><circle cx="16.5" cy="10.5" r="1"/>',
    messages: '<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>',
    bot: '<rect x="4" y="8" width="16" height="12" rx="2"/><path d="M12 8V4"/><path d="M8 4h8"/><path d="M2 13h2"/><path d="M20 13h2"/><path d="M9 13v2"/><path d="M15 13v2"/>',
    lightbulb: '<path d="M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5"/><path d="M9 18h6"/><path d="M10 22h4"/>',
    panels: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18"/><path d="M9 21V9"/>',
    refresh: '<path d="M21 12a9 9 0 1 1-2.6-6.4"/><path d="M21 3v6h-6"/>',
};

export const icon = (name, cls = '') =>
    `<svg class="mp-ico ${cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] || ICONS.dot}</svg>`;

export const NAV_ICONS = {
    discover: 'sparkles', explore: 'search', categories: 'grid',
    huggingface: 'globe', 'my-models': 'box', downloads: 'download', favorites: 'star',
};

// Library categories (Add Model / home grid). Predicates run over catalog models.
export const libTags = (m) => (m.categories || []).concat(m.tags || []).map(t => String(t).toLowerCase());
export const libHas = (m, ...ks) => libTags(m).some(t => ks.some(k => t.includes(k)));
export const libModalities = (m) => (m.extra?.modalities || []).map(x => String(x).toLowerCase());
export const libMinQuantBytes = (m) => (m.quantizations || []).reduce((mn, q) => Math.min(mn, q.total_bytes || Infinity), Infinity);

// Genuine generation-model classifier for the library categories.
// HF/catalog tags are noisy: VLMs carry "image-text-to-text" /
// "video-text-to-text" (understanding, not generation) and music or
// chat models are sometimes mis-tagged "image-generation". Require a
// generation-specific signal and reject known non-generative families.
const LIB_DENY = [
    'embed', 'rerank', 'tts', 'whisper', 'transcri', 'music', 'lyric',
    'audio-classif', 'text-classif', 'moderation', 'guard', 'detector',
    'reward', 'text-generation',
];
const LIB_VIDEO = [
    'sora', 'veo', 'text-to-video', 'image-to-video', 'video-to-video',
    'video-generation', 'video model', 'video generation', 'wan2', 'wan-',
    'cogvideo', 'mochi', 'ltxv', 'ltx-video', 'hunyuan-video',
    'hunyuanvideo', 'skyreels', 'animatediff', 'stable-video',
    'stable_video', 'open-sora', 'opensora', 'gen-3', 'gen3', 'runway',
    'pika', 'seedance', 'hailuo', 'minimax-video', 'kling', 's2v',
    'speech-to-video', 't2v', 'i2v', 'vace',
];
const LIB_IMAGE = [
    'dall-e', 'dalle', 'gpt-image', 'chatgpt-image', 'imagen',
    'text-to-image', 'image-to-image', 'image_edit', 'image-edit',
    'flux', 'stable-diffusion', 'stable_diffusion', 'sdxl', 'sd-xl',
    'qwen-image', 'z-image', 'kandinsky', 'pixart', 'hunyuan-dit',
    'lumina', 'playground', 'dreamshaper', 'kolors', 'hidream',
    'deepfloyd', 'cogview', 'seedream', 'seededit', 'sana', 'ssd-1b',
    'ssd1b', 'emova', 'nano-banana', 'recraft', 'ideogram', 'sd-turbo',
    'sdxl-turbo', 'lcm-lora', 'playground-v', 'anything-v',
    'realistic-vision', 'epicrealism', 'deliberate', 'analog-diffusion',
];
// Tokens must not be glued to other word chars — bare substring matching
// let "kling" hit "inkling" and "sana" hit unrelated names.
const libTok = (h, tok) => {
    let i = h.indexOf(tok);
    while (i !== -1) {
        const before = i === 0 ? '' : h[i - 1];
        const after = h[i + tok.length] || '';
        if (!/[a-z0-9]/.test(before) && !/[a-z0-9]/.test(after)) return true;
        i = h.indexOf(tok, i + 1);
    }
    return false;
};
const libAnyTok = (h, toks) => toks.some(t => libTok(h, t));
const libHay = (m) => [m.name, m.publisher, m.description, m.architecture,
    ...(m.categories || []), ...(m.tags || [])].join(' ').toLowerCase();
const libDenied = (h) => LIB_DENY.some(d => h.includes(d));
export const libIsVideoGen = (m) => {
    const h = libHay(m);
    return !libDenied(h) && libAnyTok(h, LIB_VIDEO);
};
// Concrete generative-tech signals — a bare "image-generation" category
// tag is assigned by HF to chat/music models too, so it only counts as a
// weak signal combined with an image-ish name.
const LIB_IMAGE_TECH = [
    'text-to-image', 'image-to-image', 't2i', 'i2i', 'comfyui',
    'diffusers', 'safetensors', 'onnx', 'stable-diffusion',
    'stable_diffusion', 'diffusion-single-file',
];
export const libIsImageGen = (m) => {
    const h = libHay(m);
    if (libDenied(h) || libIsVideoGen(m)) return false;
    if (libAnyTok(h, LIB_IMAGE)) return true;
    const name = String(m.name || '').toLowerCase();
    const weakCat = libTok(h, 'image-generation') || libTok(h, 'image generation');
    return weakCat && /image|flux|diffusion|dit|turbo/.test(name)
        && libAnyTok(h, LIB_IMAGE_TECH);
};

// Publishers we consider trustworthy in the library: official model labs,
// the llama.cpp/audio.cpp orgs, and the best-known GGUF quantizers plus
// vetted media-model publishers (checked against their HF/GitHub presence).
// Unknown publishers are NOT hidden — they just rank below trusted ones on
// the relevance sort.
const LIB_TRUSTED_PUBLISHERS = new Set([
    // official labs / organizations
    'qwen', 'google', 'nvidia', 'ggml-org', 'openbmb', 'tencent',
    'ibm-granite', 'liquidai', 'microsoft', 'meta-llama', 'mistralai',
    'allenai', 'databricks', 'snowflake', 'jetbrains', 'krafton',
    'jinaai', 'nomic-ai', 'mixedbread-ai', 'funaudiollm', 'pfnet',
    'llm-jp', 'localai-io', 'second-state', 'gpustack', 'aleph-alpha',
    'hcompany', 'zyphra', 'ifm', 'audio-cpp', 'kandinskylab',
    'sulphurai', 'diffuspace', 'atomicchat', 'grootteam', 'radixark',
    'ente-ai',
    // known quantizers / vetted community publishers
    'unsloth', 'unslothai', 'bartowski', 'quantstack', 'city96',
    'deepbeepmeep', 'videorebirthai', 'phil2sat', 'mradermacher',
    'maziyarpanahi', 'serveurperso', 'antirez', 'handy-computer',
    'ornith-ai', 'empero-ai', 'compendiumlabs',
]);
export const libTrustedPublisher = (m) =>
    LIB_TRUSTED_PUBLISHERS.has(String(m.publisher || '').trim().toLowerCase());

export const LIBRARY_CATEGORIES = [
    { id: 'coding',      label: 'Coding',            icon: 'code', desc: 'Models specialized in programming',
      pred: m => libHas(m, 'coding', 'code') },
    { id: 'general',     label: 'General Purpose',   icon: 'sparkles', desc: 'All-purpose assistants',
      pred: m => libHas(m, 'generalist', 'general', 'chat', 'assistant') },
    { id: 'reasoning',   label: 'Reasoning',         icon: 'nodes', desc: 'Reasoning and logic',
      pred: m => libHas(m, 'reasoning', 'reason', 'think') },
    { id: 'vision',      label: 'Vision',            icon: 'eye', desc: 'Image understanding',
      pred: m => !!m.vision || libHas(m, 'vision') },
    { id: 'multimodal',  label: 'Multimodal',        icon: 'layers', desc: 'Text, image and audio',
      pred: m => libHas(m, 'multimodal', 'omni') || libModalities(m).includes('audio') },
    { id: 'image-gen',   label: 'Image Generation',  icon: 'image', desc: 'Image generation',
      pred: m => libIsImageGen(m) },
    { id: 'video-gen',   label: 'Video Generation',  icon: 'video', desc: 'Video generation',
      pred: m => libIsVideoGen(m) },
    { id: 'audio',       label: 'Audio',             icon: 'audio', desc: 'Audio transcription and generation',
      pred: m => libHas(m, 'audio', 'tts', 'stt', 'speech', 'whisper', 'transcri') },
    { id: 'embedding',   label: 'Embedding',         icon: 'link', desc: 'Vector representations',
      pred: m => libHas(m, 'embed') },
    { id: 'small',       label: 'Small Models',      icon: 'zap', desc: 'Lightweight, fast models',
      pred: m => libHas(m, 'lightweight', 'small', 'edge') || libMinQuantBytes(m) < 4e9 },
    { id: 'moe',         label: 'MoE Models',        icon: 'share', desc: 'Mixture of Experts architectures',
      pred: m => !!m.extra?.is_moe || /moe/i.test(m.architecture || '') || libHas(m, 'moe') },
    { id: 'uncensored',  label: 'Uncensored',        icon: 'unlock', desc: 'Models with fewer restrictions',
      pred: m => libHas(m, 'uncensored', 'abliterated', 'unrestrict', 'dolphin') },
];


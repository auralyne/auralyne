// Shared constants and helpers for SettingsPanel (split modules).

import { settingsService } from '../../services/settings/SettingsService.js';
import { modelService } from '../../services/model/ModelService.js';
import { providerService } from '../../services/provider/ProviderService.js';
import { gpuService, defaultGpuPlacement } from '../../services/gpu/GpuService.js';
import { formatModelDisplayName } from '../../utils/modelName.js';
import { mountAppBackground } from './AppBackground.js';
import { tauriClient } from '../../backend/TauriClient.js';
import { t, setLang, getLang, LANGS, LANG_NAMES } from '../../i18n/index.js';
import { setWildlifeSpecies, currentSpecies, WILDLIFE_SPECIES, speciesPreviewDataURL } from '../../decor/PixelWildlife.js';

// SettingsPanel - Settings page component
// Sections: recent model stats, inference profiles, assistant behavior,
// per-model inference configuration.

export const VIEW_MAIN = 'main';
export const VIEW_ALL_MODELS = 'all-models';
export const VIEW_MODEL_CONFIG = 'model-config';
export const VIEW_GPU_CONFIG = 'gpu-config';
export const VIEW_PROVIDER_FORM = 'provider-form';

// Auto theme: light between 07:00 and 20:00 local time, dark otherwise.
// The nature/plain decor variant is remembered separately so switching
// to Auto keeps the user's decor preference.
export const AUTO_DAY_START_HOUR = 7;
export const AUTO_NIGHT_START_HOUR = 20;

export function resolveAutoTheme() {
    // Binary themes only: a legacy 'plain' variant (selectable before the
    // Dark/Light swipe) must never resurface — data-theme="*-plain" hides
    // .wildlife-layer entirely, so upgrading users would lose the animals.
    const stored = localStorage.getItem('auralyne_theme_variant');
    const variant = stored === 'plain' ? 'nature' : (stored || 'nature');
    const h = new Date().getHours();
    const base = (h >= AUTO_DAY_START_HOUR && h < AUTO_NIGHT_START_HOUR) ? 'light' : 'dark';
    return `${base}-${variant}`;
}

// Soft diagonal sage gradient that sweeps the screen on theme change,
// masking the instant CSS-variable swap. Reused singleton, restarted
// per call; skipped entirely under prefers-reduced-motion.
export function playThemeWipe() {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    let el = document.getElementById('theme-wipe');
    if (!el) {
        el = document.createElement('div');
        el.id = 'theme-wipe';
        el.className = 'theme-wipe';
        el.setAttribute('aria-hidden', 'true');
        document.body.appendChild(el);
    }
    el.classList.remove('play');
    void el.offsetWidth; // restart the animation
    el.classList.add('play');
}


// While Auto is selected, flip data-theme at the day/night boundaries.
// Cheap no-op the rest of the time (one localStorage read per minute).
setInterval(() => {
    if ((localStorage.getItem('auralyne_theme') || '') !== 'auto') return;
    const resolved = resolveAutoTheme();
    if (document.documentElement.dataset.theme !== resolved) {
        document.documentElement.dataset.theme = resolved;
        playThemeWipe();
    }
}, 60 * 1000);

// Per-model inference parameters. `slider: false` renders a numeric field only
// (huge or special-value ranges where a slider is meaningless).
// `restart: true` marks parameters that require a llama-server reload.
export const MODEL_PARAM_FIELDS = {
    temperature:      { label: 'Temp',           min: 0,    max: 2,      step: 0.01,  hint: 'Output randomness. 0 = fully deterministic (same prompt, same answer), 2 = maximum creativity. Recommended: 0.6–0.9 for chat, 0.2–0.5 for code and factual answers.' },
    top_p:            { label: 'Top P',          min: 0,    max: 1,      step: 0.01,  hint: 'Nucleus sampling: only the smallest set of tokens covering this cumulative probability is considered. Lower = more focused, higher = more diverse. Typical: 0.9–0.95.' },
    top_k:            { label: 'Top K',          min: 1,    max: 500,    step: 1,     hint: 'Considers only the K most probable tokens at each step. 0 or very high = effectively disabled. Typical: 20–80. Works together with Top P and Min P.' },
    min_p:            { label: 'Min P',          min: 0,    max: 1,      step: 0.01,  hint: 'Drops tokens whose probability is below this fraction of the top token\'s probability. Filters nonsense without being as aggressive as Top K. Typical: 0.02–0.1.' },
    repeat_penalty:   { label: 'Repeat penalty', min: 0.5,  max: 2,      step: 0.01,  hint: 'Penalizes tokens already generated, reducing repetitions. 1.0 = no penalty, >1 = less repetition (can hurt code), <1 = encourages repetition. Typical: 1.05–1.15.' },
    repeat_last_n:    { label: 'Repeat last N',  min: 0,    max: 4096,   step: 1,     hint: 'How many recent tokens the repetition penalty looks back at. 0 disables the penalty entirely. Higher = penalty applies further back in the text.' },
    presence_penalty: { label: 'Presence penalty', min: -2,  max: 2,      step: 0.01,  hint: 'Penalizes tokens that already appear anywhere in the text, encouraging new topics and vocabulary. Positive = more novelty, negative = more repetition. Typical: 0–0.5.' },
    max_tokens:       { label: 'Max tokens',     min: -1,   max: 200000, step: 1,     slider: false, hint: 'Maximum number of tokens the model may generate per response. -1 = unlimited (stops at natural end or context limit). Raise it for long documents, lower it for quick answers.' },
    seed:             { label: 'Seed',           min: -1,   max: 2147483647, step: 1, slider: false, hint: 'Random seed for reproducible generations. Same seed + same prompt = same output. -1 = new random seed every generation (recommended for chat).' },
    context_size:     { label: 'Context size',   min: 512,  max: 262144, step: 1024, restart: true, hint: 'Total token window shared by the prompt, conversation history and the response. Larger = longer memories but slower prefill and more VRAM. Match it to your GPU memory.' },
    gpu_layers:       { label: 'GPU layers',     min: -1,   max: 200,    step: 1,     slider: false, restart: true, hint: 'Number of model layers offloaded to the GPU. -1 = llama.cpp decides automatically. Increase if you have spare VRAM; decrease if the model does not fit.' },
    threads:          { label: 'Threads',        min: -1,   max: 64,     step: 1,     restart: true, hint: 'CPU threads used during generation. -1 = automatic (all physical cores). Only matters for the CPU-offloaded part of the model.' },
    threads_batch:    { label: 'Batch threads',  min: -1,   max: 64,     step: 1,     restart: true, hint: 'CPU threads dedicated to prompt/batch processing. -1 = automatic. Raising it speeds up long prompts on CPU-heavy setups.' },
    batch_size:       { label: 'Batch size',     min: 64,    max: 8192,   step: 64,    restart: true, hint: 'Tokens processed per batch during prompt ingestion. Larger = faster prefill but more memory. Must be >= Micro batch.' },
    micro_batch_size: { label: 'Micro batch',    min: 64,    max: 2048,   step: 64,    restart: true, hint: 'Sub-batch (ubatch) size for prompt processing. Smaller = less VRAM spike, slightly slower. Must be <= Batch size.' },
    // --- Advanced sampling (per-request, no restart) ---
    frequency_penalty: { label: 'Frequency penalty', min: -2, max: 2, step: 0.01, hint: 'Penalizes tokens proportionally to how often they already appear. Positive values reduce repetitive wording more aggressively than presence penalty.' },
    typical_p:        { label: 'Typical P',       min: 0,    max: 1,      step: 0.01,  hint: 'Keeps tokens whose probability is coherent with the overall distribution. Lower = more focused on typical tokens, higher = more diverse.' },
    top_n_sigma:      { label: 'Top N Sigma',     min: 0,    max: 1,      step: 0.01,  hint: 'Filters tokens whose logit deviates too far (in standard deviations) from the best one. 1.0 is the usual setting.' },
    xtc_probability:  { label: 'XTC probability', min: 0,    max: 1,      step: 0.01,  hint: 'Probability of applying XTC filtering, which removes overly dominant token choices before sampling. 0 = disabled.' },
    xtc_threshold:    { label: 'XTC threshold',   min: 0,    max: 1,      step: 0.01,  hint: 'Probability threshold above which XTC considers a choice too dominant. Only used when XTC probability > 0.' },
    dynatemp_range:   { label: 'Dynamic temp. range', min: 0, max: 1,    step: 0.01,  hint: 'Adapts temperature based on model uncertainty: higher values let temperature vary more between tokens. 0 = fixed temperature.' },
    dynatemp_exponent: { label: 'Dynamic temp. exponent', min: 0, max: 2, step: 0.01, hint: 'Controls how aggressively dynamic temperature responds to uncertainty. 1.0 is neutral.' },
    mirostat_tau:     { label: 'Mirostat tau',    min: 0,    max: 10,     step: 0.1,   hint: 'Target entropy for Mirostat sampling — how surprising the output should be on average.' },
    mirostat_eta:     { label: 'Mirostat eta',    min: 0,    max: 1,      step: 0.01,  hint: 'Learning rate of the Mirostat controller: how fast it adapts to hit the target entropy.' },
    dry_multiplier:   { label: 'DRY multiplier',  min: 0,    max: 2,      step: 0.01,  hint: 'Strength of the DRY anti-repetition penalty on repeated n-grams. 0 disables DRY. Raise if the model loops on long answers.' },
    dry_base:         { label: 'DRY base',        min: 1,    max: 3,      step: 0.01,  hint: 'Base of the exponential DRY penalty: higher values make the penalty grow faster with repetition.' },
    dry_allowed_length: { label: 'DRY allowed length', min: 0, max: 100, step: 1,    hint: 'Repeats shorter than this many tokens are tolerated before DRY penalizes them.' },
    dry_penalty_last_n: { label: 'DRY lookback',  min: 0,    max: 8192,   step: 64,    hint: 'How many recent tokens DRY scans for repetitions. Larger = catches longer-range loops, slower.' },
};

export const KV_CACHE_TYPES = ['f16', 'bf16', 'q8_0', 'q5_0', 'q4_0', 'q4_1'];

export const MODEL_CONFIG_SECTIONS = [
    {
        anchor: 'sampling',
        title: 'Sampling',
        desc: 'Controls output randomness and which tokens the model may pick.',
        restart: false,
        fields: ['temperature', 'top_p', 'top_k', 'min_p'],
    },
    {
        anchor: 'repetition',
        title: 'Repetition',
        desc: 'Discourages repetitions and encourages varied wording.',
        restart: false,
        fields: ['repeat_penalty', 'repeat_last_n', 'presence_penalty'],
    },
    {
        anchor: 'output',
        title: 'Output',
        desc: 'Limits reply length and defines custom stop conditions.',
        restart: false,
        fields: ['max_tokens', 'seed'],
        texts: [
            { key: 'stop_sequences', label: 'Stop sequences', hint: 'Text sequences that end the model\'s reply early. JSON array (e.g. ["###", "<|end|>"]) or comma-separated values. Leave empty for none.' },
        ],
    },
    {
        anchor: 'context',
        title: 'Context',
        desc: 'Total token window shared by the prompt, history and the reply.',
        restart: true,
        fields: ['context_size'],
        toggle: { key: 'fit_disabled', label: 'Auto-fit engine', invert: true, hint: 'Automatically picks the largest context and GPU layer split that fit your VRAM and RAM. Disable to force exactly what the fields above say.' },
    },
    {
        anchor: 'cache',
        title: 'Cache',
        desc: 'Quantization of the attention key/value caches — lower saves VRAM.',
        restart: true,
        selects: [
            { key: 'cache_type_k', label: 'K cache type', hint: 'Quantization of the key cache. q8_0 is a good speed/quality balance; f16 is lossless but uses more VRAM; q4_0 saves the most memory at a small quality cost.' },
            { key: 'cache_type_v', label: 'V cache type', hint: 'Quantization of the value cache. Same trade-offs as K cache. Keep both equal unless you need to fine-tune memory usage. Note: a quantized V cache requires Flash attention (auto-enabled).' },
        ],
    },
    {
        anchor: 'hardware',
        title: 'Hardware',
        desc: 'GPU offload, CPU threads and prompt batch sizes.',
        restart: true,
        fields: ['gpu_layers', 'threads', 'threads_batch', 'batch_size', 'micro_batch_size'],
        toggle: { key: 'flash_attention', label: 'Flash attention', hint: 'Faster attention computation on compatible GPUs/CPUs. Usually keep enabled; disable only if you see artifacts or instability.' },
    },
    {
        anchor: 'advanced',
        title: 'Advanced sampling',
        desc: 'Extra llama.cpp samplers — applied per request, no restart. Leave at defaults unless you know what they do.',
        restart: false,
        collapsible: true,
        fields: [
            'frequency_penalty', 'typical_p', 'top_n_sigma',
            'xtc_probability', 'xtc_threshold',
            'dynatemp_range', 'dynatemp_exponent',
            'dry_multiplier', 'dry_base', 'dry_allowed_length', 'dry_penalty_last_n',
            'mirostat_tau', 'mirostat_eta',
        ],
        selects: [
            { key: 'mirostat', label: 'Mirostat', int: true, options: [
                { value: 0, label: 'Disabled' },
                { value: 1, label: 'Mirostat' },
                { value: 2, label: 'Mirostat 2.0' },
            ], hint: 'Adaptive sampling that targets a fixed entropy instead of a fixed temperature. Mutually exclusive with most other samplers — enable one thing at a time.' },
        ],
        texts: [
            { key: 'dry_sequence_breakers', label: 'DRY sequence breakers', hint: 'Strings that reset DRY repetition tracking when they appear (e.g. newlines, quotes, code fences). One per line or comma-separated. Leave empty for none.' },
        ],
        toggles: [
            { key: 'ignore_eos', label: 'Ignore EOS', hint: 'Never stop at the end-of-sequence token — the model generates until max tokens or a stop sequence. Use with extreme care.' },
        ],
    },
];

export const FLOAT_PARAM_KEYS = new Set(['temperature', 'top_p', 'min_p', 'repeat_penalty', 'presence_penalty']);

export const DEFAULT_MODEL_SETTINGS = {
    temperature: 0.8,
    top_p: 0.95,
    top_k: 40,
    min_p: 0.05,
    presence_penalty: 0.0,
    repeat_penalty: 1.0,
    repeat_last_n: 64,
    max_tokens: -1,
    seed: -1,
    context_size: 0,
    batch_size: 2048,
    micro_batch_size: 512,
    gpu_layers: -1,
    flash_attention: false,
    threads: -1,
    threads_batch: -1,
    cache_type_k: 'q8_0',
    cache_type_v: 'q8_0',
    backend: 'auto',
    stop_sequences: '',
    fit_disabled: false,
    frequency_penalty: 0.0,
    typical_p: 1.0,
    top_n_sigma: 1.0,
    xtc_probability: 0.0,
    xtc_threshold: 0.1,
    dynatemp_range: 0.0,
    dynatemp_exponent: 1.0,
    mirostat: 0,
    mirostat_tau: 5.0,
    mirostat_eta: 0.1,
    dry_multiplier: 0.8,
    dry_base: 1.75,
    dry_allowed_length: 2,
    dry_penalty_last_n: 4096,
    dry_sequence_breakers: '',
    ignore_eos: false,
};


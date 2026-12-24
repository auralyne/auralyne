// Error humanizer — turns raw exceptions / Tauri invoke rejections into
// actionable localized messages. Used by the notification system so EVERY
// error surface benefits, not just the call sites that bother to format.
//
// Contract: describeError(input) -> { title?, description, hint?, raw }
// `raw` always keeps the original message for the console/details.

import { t } from '../i18n/index.js';

const RULES = [
    // --- Connectivity / backend ---
    {
        re: /(failed to fetch|networkerror|network request failed|econnrefused|connection refused|socket|enotfound|eai_again|err_connection)/i,
        title: 'Connection failed',
        desc: 'Auralyne cannot reach the local service. The backend (llama-server or API) is probably stopped.',
        hint: 'Check that the local server is running, then retry. Restart the app if the problem persists.',
    },
    {
        re: /(server.{0,20}(not running|down|unreachable|stopped)|backend.{0,20}(down|stopped|not running)|llama.{0,20}(not running|down|unavailable)|health.{0,10}(fail|error))/i,
        title: 'Local service unavailable',
        desc: 'The local engine is not responding. The model may not be loaded or the server has stopped.',
        hint: 'Open settings to reload the model, or restart Auralyne.',
    },
    // --- Model ---
    {
        re: /(no model|model.{0,20}(not loaded|missing|unavailable|not found)|model_path|gguf.{0,20}(missing|not found|invalid))/i,
        title: 'Model unavailable',
        desc: 'No usable model is loaded or the model file cannot be found.',
        hint: 'Download or select a model in the Marketplace.',
    },
    {
        re: /(out of memory|oom|cuda.{0,15}(error|memory)|vram|insufficient memory|allocation failed)/i,
        title: 'Insufficient memory',
        desc: 'The model or context exceeds the available memory (RAM/VRAM).',
        hint: 'Reduce the context, choose a lighter quantization, or close other applications.',
    },
    {
        re: /(timeout|timed out|deadline exceeded)/i,
        title: 'Timed out',
        desc: 'The operation took too long and was interrupted.',
        hint: 'The model may still be loading — retry in a few seconds.',
    },
    // --- Auth / permissions ---
    {
        re: /(401|403|unauthorized|forbidden|invalid.{0,10}(token|api.?key|credential)|authentication)/i,
        title: 'Authentication required',
        desc: 'The service refused the request: missing, expired or invalid credentials.',
        hint: 'Reconnect the connector (key icon in Marketplace → MCP) or check the API key.',
    },
    {
        re: /(permission|denied|not allowed|approval|refus)/i,
        title: 'Action not authorized',
        desc: 'This operation requires an authorization that was denied or not granted.',
        hint: 'Approve the request if shown, or adjust the permission mode.',
    },
    // --- API providers ---
    {
        re: /(provider returned error|modèle ou endpoint|clé api invalide|crédits épuisés|timeout côté provider|erreur interne du provider|erreur provider|endpoint.{0,20}(introuvable|invalide))/i,
        title: 'Provider error',
        desc: 'The AI provider rejected the request or its upstream model is unavailable.',
        hint: 'The selected model may be down or renamed — try another model, or check Settings → AI providers.',
    },
    // --- Files ---
    {
        re: /(enoent|no such file|file not found|chemin.{0,20}invalide|(fichier|dossier|file|folder|path|répertoire|repertoire).{0,30}introuvable|introuvable.{0,30}(fichier|dossier|file|folder|path|répertoire|repertoire))/i,
        title: 'File not found',
        desc: 'The requested file or folder does not exist at the given location.',
        hint: 'Check the path — it may have been moved, renamed or deleted.',
    },
    {
        re: /(eacces|permission denied|access is denied|readonly|read-only)/i,
        title: 'Access denied',
        desc: 'Windows refuses access to this file or folder (insufficient rights or locked file).',
        hint: 'Check the folder permissions or close the program using the file.',
    },
    // --- MCP ---
    {
        re: /(mcp|connector).{0,40}(fail|error|timeout|disconnect|spawn)/i,
        title: 'MCP connector failed',
        desc: 'An MCP connector could not start or lost its connection.',
        hint: 'Marketplace → MCP: check the connector config, reconnect it or re-authorize (OAuth).',
    },
    {
        re: /(oauth|authorization.{0,15}(fail|denied|expired))/i,
        title: 'OAuth authorization failed',
        desc: 'Connecting to the service failed during the authorization flow.',
        hint: 'Retry via the connector’s “Authorize” button — the consent window may have been closed.',
    },
    // --- Context / generation ---
    {
        re: /(context.{0,15}(too long|exceed|overflow)|context.{0,10}length|maximum context|n_ctx)/i,
        title: 'Context too long',
        desc: "The conversation exceeds the model's context window.",
        hint: 'Summarize the conversation, delete old messages or increase n_ctx in settings.',
    },
    {
        re: /(rate.?limit|too many requests|429)/i,
        title: 'Rate limited',
        desc: 'The service has temporarily limited the number of requests.',
        hint: 'Wait a few moments then retry.',
    },
    {
        re: /(cancel|abort|interrupt)/i,
        title: 'Operation canceled',
        desc: 'The operation was interrupted before completing.',
        hint: 'You can restart the generation or the action.',
    },
];

/** First matching rule for a raw error string, or null. */
export function matchError(text) {
    const raw = text == null ? '' : String(text);
    for (const rule of RULES) {
        if (rule.re.test(raw)) return rule;
    }
    return null;
}

/**
 * Enrich a raw error into { title, description, hint, raw }.
 * `context` is an optional call-site label (e.g. 'Message failed') used
 * as the title fallback so generic errors still say WHERE they happened.
 */
export function describeError(input, context) {
    const raw = input == null ? '' : (input.message || String(input));
    const rule = matchError(raw);
    if (rule) {
        return {
            title: context ? t(context) : t('An error occurred'),
            description: t(rule.desc),
            hint: rule.hint ? t(rule.hint) : rule.hint,
            raw,
        };
    }
    // Fallback: keep the raw text but frame it — a bare "error" tells
    // the user nothing; the raw string at least names the failing call.
    const cleaned = raw.replace(/\s+/g, ' ').trim().slice(0, 300);
    return {
        title: context ? t(context) : t('An error occurred'),
        description: cleaned || t('Unknown error — no information was returned by the backend.'),
        hint: undefined,
        raw,
    };
}

/** Notification-friendly shorthand: merges hint into description. */
export function errorNotification(input, context, extra = {}) {
    const d = describeError(input, context);
    return {
        ...extra,
        title: d.title,
        description: d.hint ? `${d.description} — ${d.hint}` : d.description,
    };
}

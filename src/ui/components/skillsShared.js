// Shared constants and helpers for SkillsPanel (split modules).

import tauriClient from '../../backend/TauriClient.js';
import { mountAppBackground } from './AppBackground.js';
import { notifications } from './notifications/index.js';
import { describeError } from '../../utils/errors.js';
import { t } from '../../i18n/index.js';

// SkillsPanel — skills management platform.
// Full-page overlay (same pattern as MarketplacePanel): stats, searchable
// grid, filters, skill detail, import wizard (ZIP / folder / SKILL.md),
// SKILL.md editor and resource file manager.
// All domain logic lives in Rust (skills module); this file is presentation
// + orchestration only.


export const esc = (s) => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
export const errText = (e) => {
    const d = describeError(e);
    return d.hint ? `${d.description} — ${d.hint}` : d.description;
};

export const KIND_LABELS = { core: 'Core', main: 'Main', sub: 'Sub-skill' };
export const KIND_ORDER = { core: 0, main: 1, sub: 2 };

export function fmtBytes(bytes) {
    if (!bytes) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB'];
    const i = Math.min(sizes.length - 1, Math.floor(Math.log(bytes) / Math.log(k)));
    return `${(bytes / Math.pow(k, i)).toFixed(i ? 1 : 0)} ${sizes[i]}`;
}

export function fmtDate(iso) {
    if (!iso) return '—';
    const d = new Date(iso);
    return isNaN(d) ? '—' : d.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

// Deterministic pastel hue per skill id for the letter avatar.
export function avatarHue(id) {
    let h = 0;
    for (const c of String(id)) h = (h * 31 + c.charCodeAt(0)) % 360;
    return h;
}

export const SKILL_MD_TEMPLATE = `---
name: my-skill
description: What this skill does — shown to the AI for discovery.
version: 1.0.0
author: You
tags: [tag1, tag2]
---

# My Skill

Write the instructions the AI should follow when this skill is active.
Use clear sections: objectives, methodology, best practices, examples.
`;


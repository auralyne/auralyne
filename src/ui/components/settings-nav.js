// SettingsPanel — category sidebar navigation + settings search.
// Methods are mixed into SettingsPanel.prototype (see utils/mixins.js).

import * as _sh from './settingsShared.js';
const { MODEL_PARAM_FIELDS, VIEW_MODEL_CONFIG } = _sh;

import { t } from '../../i18n/index.js';
import { formatModelDisplayName } from '../../utils/modelName.js';

const MAIN_CATEGORIES = [
    ['general', 'General'],
    ['aimodels', 'AI & Models'],
    ['generation', 'Generation'],
    ['performance', 'Performance'],
    ['tools', 'Tools & Automation'],
    ['data', 'Data & Privacy'],
    ['advanced', 'Advanced'],
];

const MODEL_NAV = [
    ['sampling', 'Sampling'],
    ['repetition', 'Repetition'],
    ['output', 'Output'],
    ['context', 'Context'],
    ['cache', 'Cache'],
    ['hardware', 'Hardware'],
    ['advanced', 'Advanced sampling'],
];

export class SettingsNavMethods {
    settingsNavCollapsed() {
        return localStorage.getItem('auralyne_settings_nav') === 'collapsed';
    }

    // Sticky sub-navigation rendered inside the scrollable settings content.
    // mode 'main'   -> the 7 global categories (data-cat anchors)
    // mode 'model'  -> per-model config sections (#mcfg-<anchor>)
    renderSettingsCatNav(mode = 'main') {
        const collapsed = mode === 'main' && this.settingsNavCollapsed();
        const items = mode === 'main'
            ? MAIN_CATEGORIES.map(([key, label]) => `
                <button type="button" class="settings-nav-item" data-nav-cat="${key}">
                    <span class="settings-nav-item-label">${t(label)}</span>
                </button>`).join('')
            : MODEL_NAV.map(([key, label]) => `
                <button type="button" class="settings-nav-item" data-nav-target="mcfg-${key}">
                    <span class="settings-nav-item-label">${t(label)}</span>
                </button>`).join('');
        return `
            <aside class="settings-catnav ${collapsed ? 'is-collapsed' : ''}" id="settings-catnav">
                <div class="settings-search-wrap">
                    <input type="text" class="settings-search-input" id="settings-search"
                        placeholder="${t('Search settings…')}" autocomplete="off" spellcheck="false" />
                    <div class="settings-search-results hidden" id="settings-search-results"></div>
                </div>
                <nav class="settings-catnav-list">${items}</nav>
                ${mode === 'main' ? `
                <button type="button" class="settings-nav-collapse" id="settings-nav-collapse"
                    title="${t('Collapse navigation')}">${collapsed ? '»' : '«'}</button>` : ''}
            </aside>`;
    }

    // Wire nav clicks, scroll-spy and the search box. Called after every
    // render() on views that contain a catnav.
    bindSettingsNav() {
        const nav = document.getElementById('settings-catnav');
        if (!nav) return;
        this._navMode = nav.querySelector('[data-nav-cat]') ? 'main' : 'model';

        nav.querySelectorAll('[data-nav-cat]').forEach(btn => {
            btn.addEventListener('click', () => {
                const el = document.querySelector(`.settings-section[data-cat="${btn.dataset.navCat}"]`);
                if (el) el.scrollIntoView({ behavior: 'smooth', block: 'start' });
            });
        });
        nav.querySelectorAll('[data-nav-target]').forEach(btn => {
            btn.addEventListener('click', () => {
                const el = document.getElementById(btn.dataset.navTarget);
                if (el) {
                    if (el.tagName === 'DETAILS') el.open = true;
                    el.scrollIntoView({ behavior: 'smooth', block: 'start' });
                }
            });
        });

        const collapse = document.getElementById('settings-nav-collapse');
        if (collapse) {
            collapse.addEventListener('click', () => {
                const nowCollapsed = !nav.classList.contains('is-collapsed');
                nav.classList.toggle('is-collapsed', nowCollapsed);
                localStorage.setItem('auralyne_settings_nav', nowCollapsed ? 'collapsed' : 'expanded');
                collapse.textContent = nowCollapsed ? '»' : '«';
                collapse.title = t(nowCollapsed ? 'Expand navigation' : 'Collapse navigation');
            });
        }

        const search = document.getElementById('settings-search');
        const results = document.getElementById('settings-search-results');
        if (search && results) {
            let debounce = null;
            search.addEventListener('input', () => {
                clearTimeout(debounce);
                debounce = setTimeout(() => this.renderSettingsSearch(search.value.trim()), 120);
            });
            search.addEventListener('keydown', (e) => {
                if (e.key === 'Escape') { search.value = ''; this.renderSettingsSearch(''); search.blur(); }
            });
        }

        this.bindSettingsScrollSpy();
    }

    // ---------- Scroll-spy ----------

    settingsNavTargets() {
        // Ordered anchor elements the nav can point at.
        if (this._navMode === 'model') {
            return MODEL_NAV.map(([key]) => ({
                key,
                el: document.getElementById(`mcfg-${key}`),
            })).filter(x => x.el);
        }
        return MAIN_CATEGORIES.map(([key]) => ({
            key,
            el: document.querySelector(`.settings-section[data-cat="${key}"]`),
        })).filter(x => x.el);
    }

    bindSettingsScrollSpy() {
        if (this._navSpyBound) return;
        this._navSpyBound = true;
        const content = document.getElementById('settings-page-content');
        if (!content) return;
        content.addEventListener('scroll', () => {
            const nav = document.getElementById('settings-catnav');
            if (!nav || nav.closest('.settings-page')?.classList.contains('hidden')) return;
            const targets = this.settingsNavTargets();
            if (!targets.length) return;
            // Active = last target whose top has passed the upper third.
            const threshold = content.scrollTop + content.clientHeight * 0.25;
            let active = targets[0].key;
            for (const { key, el } of targets) {
                const top = el.getBoundingClientRect().top + content.scrollTop
                    - content.getBoundingClientRect().top;
                if (top <= threshold) active = key; else break;
            }
            nav.querySelectorAll('.settings-nav-item').forEach(item => {
                const k = item.dataset.navCat || item.dataset.navTarget?.replace('mcfg-', '');
                item.classList.toggle('active', k === active);
            });
        }, { passive: true });
    }

    // ---------- Search ----------

    // Index everything currently rendered: global params, sections,
    // provider rows, danger rows, inference profile cards — plus the
    // per-model parameter catalog so model settings are reachable from
    // the main view too.
    buildSettingsSearchIndex() {
        const out = [];
        const content = document.getElementById('settings-page-content');
        if (!content) return out;

        const sectionTitle = (el) =>
            el.closest('.settings-section, .settings-config-section, details')
                ?.querySelector('.settings-section-title, .settings-config-section-title')
                ?.textContent.trim() || '';

        content.querySelectorAll('.settings-param').forEach(el => {
            const label = el.querySelector('.settings-param-label')?.textContent.trim();
            if (!label) return;
            const hint = el.querySelector('.settings-info-tip')?.textContent.trim() || '';
            out.push({
                label,
                text: `${label} ${hint}`,
                source: sectionTitle(el) || t('Settings'),
                el,
            });
        });

        content.querySelectorAll('.settings-profile-card').forEach(card => {
            const name = card.querySelector('.settings-profile-card-name')?.textContent.trim();
            const desc = card.querySelector('.settings-profile-card-desc, .settings-profile-card-note')?.textContent.trim() || '';
            if (!name) return;
            out.push({
                label: name,
                text: `${name} ${desc}`,
                source: t('Inference profile'),
                el: card,
                click: true,
            });
        });

        content.querySelectorAll('.settings-danger-row').forEach(row => {
            const label = row.querySelector('.settings-param-label')?.textContent.trim();
            if (!label) return;
            out.push({ label, text: label, source: t('Danger zone'), el: row });
        });

        content.querySelectorAll('.provider-row').forEach(row => {
            const name = row.querySelector('.provider-row-name')?.textContent.trim();
            if (!name) return;
            out.push({ label: name, text: name, source: t('AI providers'), el: row });
        });

        // Cross-view: per-model params are searchable from the main view.
        // They deep-link into that model's config page.
        if (this._navMode !== 'model') {
            const modelName = this.configModel || this.gpuAllocation?.model_name
                || (this.installedModels || [])[0]?.name;
            if (modelName) {
                const src = `${t('Model')} · ${formatModelDisplayName(modelName)}`;
                for (const [key, f] of Object.entries(MODEL_PARAM_FIELDS)) {
                    out.push({
                        label: t(f.label),
                        text: `${t(f.label)} ${t(f.hint)}`,
                        source: src,
                        modelParam: key,
                        modelName,
                    });
                }
            }
        }
        return out;
    }

    renderSettingsSearch(query) {
        const results = document.getElementById('settings-search-results');
        if (!results) return;
        if (!query) { results.classList.add('hidden'); results.innerHTML = ''; return; }
        const q = query.toLowerCase();
        const hits = this.buildSettingsSearchIndex()
            .filter(r => r.text.toLowerCase().includes(q))
            .slice(0, 12);
        if (!hits.length) {
            results.innerHTML = `<div class="settings-search-empty">${t('No settings match "{q}"', { q: query })}</div>`;
            results.classList.remove('hidden');
            return;
        }
        results.innerHTML = hits.map((h, i) => `
            <button type="button" class="settings-search-hit" data-idx="${i}">
                <span class="settings-search-hit-label">${this.escapeHtml(h.label)}</span>
                <span class="settings-search-hit-src">${this.escapeHtml(h.source)}</span>
            </button>`).join('');
        results.classList.remove('hidden');
        results.querySelectorAll('.settings-search-hit').forEach(btn => {
            btn.addEventListener('click', () => {
                const hit = hits[parseInt(btn.dataset.idx, 10)];
                results.classList.add('hidden');
                document.getElementById('settings-search').value = '';
                this.activateSettingsSearchHit(hit);
            });
        });
    }

    activateSettingsSearchHit(hit) {
        if (hit.modelParam) {
            // Deep-link: open the model config page, then scroll to the field
            // once it has rendered.
            this._pendingFieldScroll = hit.modelParam;
            this.openModelConfig(hit.modelName);
            return;
        }
        const el = hit.el;
        if (!el) return;
        if (hit.click) { el.click(); return; }
        el.scrollIntoView({ behavior: 'smooth', block: 'center' });
        el.classList.remove('settings-flash');
        void el.offsetWidth; // restart the animation
        el.classList.add('settings-flash');
    }

    // Called at the end of render(): if a search result asked to land on a
    // model field, scroll to it once the config view exists.
    maybeScrollToPendingField() {
        if (!this._pendingFieldScroll || this.view !== VIEW_MODEL_CONFIG) return;
        const key = this._pendingFieldScroll;
        this._pendingFieldScroll = null;
        const el = document.querySelector(`[data-field="${key}"]`) || document.getElementById(`cfg-${key}`);
        if (el) {
            el.scrollIntoView({ behavior: 'smooth', block: 'center' });
            el.classList.remove('settings-flash');
            void el.offsetWidth;
            el.classList.add('settings-flash');
        }
    }
}

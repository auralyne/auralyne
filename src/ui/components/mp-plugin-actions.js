// MarketplacePanel — Plugin install/remove/connect actions.
// Methods are mixed into MarketplacePanel.prototype (see utils/mixins.js).

import * as _sh from './mpShared.js';
const { isLoopbackMcpUrl } = _sh;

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
import logoGdrive from '../../assets/marketplace/icons/gdrive.svg';
import logoSmartHome from '../../assets/marketplace/icons/smart-home.svg';
import logoBlender from '../../assets/marketplace/icons/blender.svg';
import logoDocker from '../../assets/marketplace/icons/docker.svg';
import logoPostgres from '../../assets/marketplace/icons/postgres.svg';
import logoYoutube from '../../assets/marketplace/icons/youtube.svg';
import logoObsidian from '../../assets/marketplace/icons/obsidian.svg';
import logoNotion from '../../assets/marketplace/icons/notion.svg';
import logoDiscord from '../../assets/marketplace/icons/discord.svg';
import logoCalendar from '../../assets/marketplace/icons/calendar.svg';
import logoHuggingface from '../../assets/marketplace/icons/huggingface.svg';
import logoOnedrive from '../../assets/marketplace/icons/onedrive.svg';
import logoGmail from '../../assets/marketplace/icons/gmail.svg';
import logoOutlook from '../../assets/marketplace/icons/outlook.svg';
import logoDropbox from '../../assets/marketplace/icons/dropbox.svg';
import logoCanva from '../../assets/marketplace/icons/canva.svg';
import logoFilesystem from '../../assets/marketplace/icons/filesystem.svg';
import logoHealth from '../../assets/marketplace/icons/health.png';

export class MpPluginActionsMethods {
    async deletePluginPack(id) {
        const doDelete = async () => {
            try {
                await tauriClient.pluginsPackDelete(id);
                this.plugins.packs = (this.plugins.packs || []).filter(x => x.id !== id);
                const ce = (this.plugins.catalog || []).find(c => c.id === id);
                if (ce) ce.installed = false;
                this.plugins.tools = null; this.plugins.skills = null;
                await this.loadPluginTools(false); await this.loadPluginSkills(false);
                this.refreshExtCard(id);
            } catch (e) {
                notifications.error({ title: t('Delete failed'), description: String(e?.message || e) });
            }
        };
        notifications.confirmation({
            title: t('Delete the pack?'),
            description: t('The pack "{id}" and the items it installed (skills, tools, MCP) will be removed.', { id }),
            actions: [
                { label: t('Delete'), onClick: doDelete, primary: true },
                { label: t('Cancel') },
            ],
        });
    }

    async installCatalogEntry(id) {
        const p = this.plugins;
        const before = new Set((p.connectors || []).map(c => c.id));
        const entry = this.mergedCatalog().find(c => c.id === id);
        const kind = entry?.kind;
        p.busy = true; this.render();
        notifications.info({
            title: t('Installing…'),
            description: kind === 'mcp'
                ? t('“{name}” — first launch may download the server (npx)…', { name: entry?.name || id })
                : t('“{name}”', { name: entry?.name || id }),
        });
        try {
            // Skills-catalog entries install through their own channel
            // (release-asset bundles, sha256-verified) — not the generic
            // plugins_catalog_install path.
            const msg = entry?._skillsCatalog
                ? (await tauriClient.skillsCatalogInstall(id, false)).join(', ')
                : await tauriClient.pluginsCatalogInstall(id);
            notifications.success({ title: t('Extension installed'), description: entry?.name || msg });
            // Flip the catalog flag locally instead of nulling the whole
            // catalog — refetching it made the grid empty out and refill
            // (the visible "page refresh" on every install/uninstall).
            if (entry) entry.installed = true;
            // Only refetch the list this install actually touched — a
            // full loadPlugins() re-fetched connectors/status/catalog and
            // made every card blink on each skill install.
            if (kind === 'skill') {
                p.skills = null;
                try { p.skillsCatalog = await tauriClient.skillsCatalogList(); } catch (e) { /* keep stale */ }
                await this.loadPluginSkills(true);
            } else if (kind === 'tool') {
                p.tools = null;
                await this.loadPluginTools(true);
            } else if (kind === 'pack') {
                p.packs = null; p.tools = null; p.skills = null;
                await this.loadPluginPacks(); await this.loadPluginTools(true); await this.loadPluginSkills(true);
            } else if (kind === 'extension') {
                // Native payload installed — kick off runtime provisioning
                // in the background so the first Launch is fast. Failures
                // surface again on Launch, nothing is lost.
                this.refreshExtCard(id);
                tauriClient.freefallCheckRuntime().catch(() => {});
            } else {
                p.connectors = null;
                await this.loadPlugins();
            }
            // Remote MCP connectors without stored credentials open the
            // OAuth flow immediately — the browser only ever launches from
            // this explicit install click (or the "Autoriser" button),
            // never automatically at startup.
            if (kind === 'mcp') {
                const conn = (p.connectors || []).find(c => !before.has(c.id))
                    || (p.connectors || []).find(c => c.id === id);
                if (conn) this.maybeAuthorizeAfterInstall(conn);
            }
            if (this.isOpen) this.render();
        } catch (e) {
            notifications.error({ title: t('Install failed'), description: String(e?.message || e) });
        }
        p.busy = false;
        if (this.isOpen) this.render();
    }

    // After a catalog install: remote connectors (url / http / sse) that
    // carry no explicit credential and no stored OAuth tokens get the
    // browser authorization flow right away.
    maybeAuthorizeAfterInstall(conn) {
        const cfg = conn.config || {};
        const transport = String(cfg.transport || cfg.type || '').toLowerCase();
        const remote = !!cfg.url
            || ['http', 'sse', 'streamable-http', 'streamable_http'].includes(transport);
        if (!remote) return;
        if (cfg.url && isLoopbackMcpUrl(cfg.url)) return;
        const hasExplicitAuth = !!(cfg.token || cfg.api_key || cfg.apiKey)
            || (cfg.headers && /authorization/i.test(JSON.stringify(cfg.headers)));
        if (hasExplicitAuth) return;
        tauriClient.mcpConnectorHasOAuth(conn.id).then(has => {
            if (has) return null;
            notifications.info({
                title: t('Authorization required'),
                description: t('Opening the browser to authorize “{name}”…', { name: conn.name || conn.id }),
            });
            return tauriClient.authorizeMcpOAuth(conn.id);
        }).then(() => {
            this.plugins.connectors = null;
            this.loadPlugins();
        }).catch(e => {
            notifications.show({
                type: 'error',
                title: t('OAuth authorization failed'),
                description: String(e?.message || e),
            });
        });
    }


    async removePlugin(id) {
        const doRemove = async () => {
            try {
                await tauriClient.removeMcpConnector(id);
                this.plugins.connectors = (this.plugins.connectors || []).filter(c => c.id !== id);
                const ce = (this.plugins.catalog || []).find(c => c.id === id);
                if (ce) ce.installed = false;
                this.refreshExtCard(id);
            } catch (e) {
                notifications.error({ title: t('Delete failed'), description: String(e?.message || e) });
            }
        };
        notifications.confirmation({
            title: t('Uninstall connector?'),
            description: t('The connector "{id}" will be removed — its tools will no longer be exposed to the model.', { id }),
            actions: [
                { label: t('Uninstall'), onClick: doRemove, primary: true },
                { label: t('Cancel') },
            ],
        });
    }

    // kind="extension" uninstall: stops any live session and removes the
    // payload + provisioned venv (backend owns the teardown).
    async deleteExtension(id) {
        const entry = this.mergedCatalog().find(c => c.id === id);
        const doDelete = async () => {
            try {
                await tauriClient.pluginsExtensionUninstall(id);
                if (entry) entry.installed = false;
                this.refreshExtCard(id);
                notifications.success({ title: t('Extension removed'), description: entry?.name || id });
            } catch (e) {
                notifications.error({ title: t('Delete failed'), description: String(e?.message || e) });
            }
        };
        notifications.confirmation({
            title: t('Uninstall extension?'),
            description: t('"{name}" and its downloaded runtime will be removed. Running sessions are stopped first.', { name: entry?.name || id }),
            actions: [
                { label: t('Uninstall'), onClick: doDelete, primary: true },
                { label: t('Cancel') },
            ],
        });
    }

    // "Launch" on an extension card: opens its agent overlay. Free Fall is
    // currently the only extension kind; the overlay handles provisioning,
    // consent and task input itself.
    async launchExtension(id) {
        if (id !== 'auralyne-freefall') return;
        try {
            await tauriClient.freefallStart(null);
        } catch (e) {
            notifications.error({ title: t('Launch failed'), description: String(e?.message || e) });
        }
    }

    async authorizePluginOAuth(id) {
        const name = (this.plugins.connectors || []).find(c => c.id === id)?.name || id;
        const doAuth = async () => {
            try {
                await tauriClient.authorizeMcpOAuth(id);
                notifications.info({ title: t('Connected'), description: t('{name} authorized via OAuth.', { name }) });
                this.plugins.connectors = null;
                await this.loadPlugins();
            } catch (e) {
                // show() bypasses error enrichment: OAuth failures carry
                // the provider's real response (invalid_grant, etc.) which
                // the generic rules would hide.
                notifications.show({
                    type: 'error',
                    title: t('OAuth authorization failed'),
                    description: String(e?.message || e),
                });
            }
        };
        // No confirmation: the user already asked to connect — open the
        // provider page straight away.
        doAuth();
    }

    // Rebuild just one card after install/uninstall — a full grid
    // re-render made the whole page visibly refresh on every action.
    refreshExtCard(id) {
        const card = document.querySelector(`.mp-ext-card[data-ext-id="${CSS.escape(id)}"]`);
        if (!card) return;
        const e = (this.plugins.catalog || []).find(c => c.id === id)
            || this.installedOnlyEntries().find(c => c.id === id);
        if (e) card.outerHTML = this.pluginCardHTML(e);
        else card.remove();
    }

    // Patch a single extension card in place after a toggle — flipping
    // the switch used to rebuild the whole grid (the visible "page
    // refresh" on every click).
    patchExtCard(id) {
        const card = document.querySelector(`.mp-ext-card[data-ext-id="${CSS.escape(id)}"]`);
        if (!card) return;
        const p = this.plugins;
        const inst = (p.connectors || []).find(c => c.id === id)
            || (p.tools || []).find(t => t.id === id)
            || (p.skills || []).find(s => s.id === id)
            || (p.packs || []).find(x => x.id === id);
        if (!inst) return;
        const enabled = inst.enabled !== false;
        const sw = card.querySelector('.mp-switch');
        if (sw) {
            sw.classList.toggle('on', enabled);
            sw.dataset.enabled = enabled ? '0' : '1';
        }
        const e = (p.catalog || []).find(c => c.id === id)
            || this.installedOnlyEntries().find(c => c.id === id);
        const tag = card.querySelector('.mp-ext-tags .mp-ext-status');
        if (tag && e) {
            const html = this.extStatusTag(e, inst);
            if (html) {
                const tmp = document.createElement('span');
                tmp.innerHTML = html;
                const node = tmp.firstElementChild;
                if (node) tag.replaceWith(node);
            } else tag.remove();
        }
    }

    async togglePlugin(id, enabled) {
        try {
            await tauriClient.setMcpConnectorEnabled(id, enabled);
            const c = (this.plugins.connectors || []).find(x => x.id === id);
            if (c) c.enabled = enabled;
            this.patchExtCard(id);
            // Refresh runtime status in the background, then patch the
            // status chip once — no full re-render on toggle.
            try {
                const list = await tauriClient.mcpConnectorsStatus();
                this.plugins.status = {};
                for (const s of list || []) this.plugins.status[s.connector_id] = s;
                this.patchExtCard(id);
            } catch (_) { /* status is best-effort */ }
        } catch (e) {
            notifications.error({ title: t('Action failed'), description: String(e?.message || e) });
        }
    }


    // "Connecter" on an installed MCP card — one backend command handles
    // every case: remote connectors run the OAuth browser flow, stdio
    // autoauth packages spawn their `auth` subcommand (which opens the
    // provider consent page immediately), credentialed connectors just
    // get (re)started.
    async connectPlugin(id) {
        const conn = (this.plugins.connectors || []).find(c => c.id === id);
        if (!conn) return;
        const cfg = conn.config || {};
        const remote = !!cfg.url
            || ['http', 'sse', 'streamable-http', 'streamable_http'].includes(String(cfg.transport || '').toLowerCase());
        const hasExplicitAuth = !!(cfg.token || cfg.api_key || cfg.apiKey)
            || (cfg.headers && /authorization/i.test(JSON.stringify(cfg.headers)));
        const name = conn.name || id;
        const loopback = !!cfg.url && isLoopbackMcpUrl(cfg.url);
        if (remote && !hasExplicitAuth && !loopback) {
            notifications.info({
                title: t('Authorization in progress'),
                description: t('The authorization page for « {name} » will open in your browser.', { name }),
            });
        } else if (!hasExplicitAuth && !remote) {
            notifications.info({
                title: t('Authorization in progress'),
                description: t('The authorization page for « {name} » opens in your browser — finish signing in then come back here.', { name }),
            });
        }
        try {
            await tauriClient.mcpConnectorConnect(id);
            this.plugins.connectors = null;
            this.plugins.status = null;
            await this.loadPlugins();
            this.patchExtCard(id);
            this.refreshExtCard(id);
            // "Connect" must reflect the real session state — a spawned
            // npx process is not proof the connector actually works.
            const st = this.plugins.status?.[id];
            if (st?.state === 'running' && !st?.needs_auth) {
                notifications.info({
                    title: t('Connected'),
                    description: t('« {name} » is authorized and active ({count} tools).', { name, count: st.tools?.length ?? 0 }),
                });
            } else if (st?.needs_auth || st?.state === 'auth_required') {
                notifications.info({
                    title: t('Authorization required'),
                    description: t('« {name} » needs you to sign in before it can serve tools.', { name }),
                });
            } else {
                notifications.show({
                    type: 'error',
                    title: t('Connection failed'),
                    description: st?.detail || t('« {name} » did not start a working session.', { name }),
                });
            }
        } catch (e) {
            notifications.show({
                type: 'error',
                title: t('Connection failed'),
                description: String(e?.message || e),
            });
        }
    }

}

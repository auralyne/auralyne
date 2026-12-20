// Global floating notification system - public API.
//
// Usage from any module:
//   import { notifications } from '../ui/components/notifications/index.js';
//   notifications.success({ title: 'Copied', description: '...' });
//   notifications.show({ type: 'update', title: '...', actions: [{ label: 'View', onClick: fn }] });
//   notifications.dismiss(id); notifications.dismissAll();
//
// The system is self-contained: store -> container -> cards, mounted on
// document.body so it survives navigation and panel switches.

import { NotificationStore } from './store.js';
import { NotificationContainer } from './NotificationContainer.js';
import { matchError } from '../../../utils/errors.js';
import { t } from '../../../i18n/index.js';

export const NOTIFICATION_TYPES = [
    'info', 'success', 'warning', 'error', 'update', 'news', 'confirmation',
];

class NotificationService {
    constructor() {
        this.store = new NotificationStore({ maxVisible: 3 });
        this.container = new NotificationContainer(this.store);
        this._initialized = false;
        this._backendBound = false;
    }

    /** Mount the container on document.body. Idempotent. */
    init() {
        if (this._initialized) return;
        this._initialized = true;
        this.container.init();
        this._bindBackendEvents();
    }

    /**
     * Bridge with the Rust notification_manager events
     * (notification_show / notification_update / notification_hide).
     * Backend notifications are single-slot progress/error toasts; they are
     * mapped onto this system so both producers share one UI.
     */
    _bindBackendEvents() {
        if (this._backendBound) return;
        this._backendBound = true;
        const tauri = window.__TAURI__;
        if (!tauri || !tauri.event) return;

        this._backendUnlisteners = [];
        tauri.event.listen('notification_show', (event) => {
            const n = event.payload || {};
            const type = String(n.notification_type || n.type || 'info').toLowerCase();
            const mapped = {
                info: 'info', success: 'success', warning: 'warning',
                error: 'error', progress: 'progress',
            }[type] || 'info';
            const actions = [];
            if (type === 'error') {
                actions.push({ label: t('Ignore'), action: 'Ignore' });
                actions.push({ label: t('Retry'), action: 'Retry', primary: true });
            }
            this.show({
                key: `backend-${n.id}`,
                type: mapped,
                title: n.title || t('Notification'),
                description: n.message || n.description || '',
                image: n.image || null,
                // Duration is chosen by the backend emitter, never the user.
                duration: typeof n.duration_ms === 'number' ? n.duration_ms : undefined,
                persistent: mapped === 'progress' || n.dismissible === false,
                priority: type === 'error' ? 'high' : 'normal',
                actions,
                _backendId: n.id,
            });
        }).then((fn) => this._backendUnlisteners.push(fn)).catch(() => {});

        tauri.event.listen('notification_update', (event) => {
            const n = event.payload || {};
            const existing = this.store.getById(`backend-${n.id}`) || this.store.visible.find((x) => x._backendId === n.id);
            if (existing && typeof n.progress === 'number') {
                existing.progress = n.progress;
                // Force a light re-render of the progress bar.
                const card = this.container.cards.get(existing.id);
                if (card && card._bar) {
                    card._bar.style.width = `${Math.round(n.progress * 100)}%`;
                }
            }
        }).then((fn) => this._backendUnlisteners.push(fn)).catch(() => {});

        tauri.event.listen('notification_hide', () => {
            // Backend hides its single current notification.
            const current = this.store.visible.find((n) => n._backendId);
            if (current) this.store.remove(current.id);
        }).then((fn) => this._backendUnlisteners.push(fn)).catch(() => {});

        // Forward string actions (Ignore/Retry) to the Rust side.
        this.container.onBackendAction = (id, action) => {
            const n = this.store.getById(id);
            if (!n || !n._backendId) return;
            tauri.invoke('handle_notification_action', {
                notificationId: n._backendId,
                action,
            }).catch((e) => console.error('[Notifications] backend action failed', e));
        };
    }

    _normalize(options = {}) {
        const type = NOTIFICATION_TYPES.includes(options.type) ? options.type : 'info';
        return {
            id: options.id || this.store.nextId(),
            key: options.key,
            type,
            title: options.title || '',
            description: options.description || options.message || '',
            image: options.image || null,
            duration: options.duration,
            persistent: !!options.persistent,
            priority: options.priority || 'normal',
            actions: Array.isArray(options.actions) ? options.actions.slice(0, 2) : [],
            onClose: options.onClose,
        };
    }

    show(options = {}) {
        this.init();
        const n = this._normalize(options);
        const id = this.store.addOrUpdate(n);
        return id;
    }

    success(options = {}) { return this.show({ ...options, type: 'success' }); }
    error(options = {}) {
        // Enrich raw backend/exception text into an actionable message.
        // Only fires when the description matches a known failure pattern —
        // hand-written descriptions pass through untouched.
        const opts = { ...options };
        const rule = matchError(opts.description || opts.message || '');
        if (rule && !opts._enriched) {
            opts._enriched = true;
            opts.description = rule.hint ? `${rule.desc} — ${rule.hint}` : rule.desc;
            if (!opts.title) opts.title = rule.title;
        }
        return this.show({ ...opts, type: 'error', priority: options.priority || 'high' });
    }
    warning(options = {}) { return this.show({ ...options, type: 'warning' }); }
    info(options = {})    { return this.show({ ...options, type: 'info' }); }
    update(options = {})  { return this.show({ ...options, type: 'update' }); }
    news(options = {})    { return this.show({ ...options, type: 'news' }); }
    confirmation(options = {}) { return this.show({ ...options, type: 'confirmation' }); }

    dismiss(id) {
        if (!id) return;
        const n = this.store.getById(id);
        if (!n) return;
        this.store.remove(id);
        // Visible cards fire onClose themselves inside card.close(); queued
        // notifications have no card, so fire it here (exactly once).
        const hasCard = this.container.cards.has(id);
        if (!hasCard && typeof n.onClose === 'function') {
            try { n.onClose(n); } catch (e) { console.error('[Notifications] onClose error', e); }
        }
    }

    dismissAll() {
        // Snapshot first: the store arrays are live and mutate on remove.
        // Persistent notifications are never silently dropped.
        const all = [...this.store.getVisible(), ...this.store.getQueue()];
        for (const n of all) {
            if (n.persistent) continue;
            this.dismiss(n.id);
        }
    }

    /** Test/introspection helpers. */
    _debug() {
        return {
            visible: this.store.getVisible().map((n) => ({ id: n.id, type: n.type, title: n.title })),
            queued: this.store.getQueue().length,
        };
    }
}

export const notifications = new NotificationService();
export default notifications;

// Expose for debugging/tests in the DevTools console.
if (typeof window !== 'undefined') {
    window.notifications = notifications;
}

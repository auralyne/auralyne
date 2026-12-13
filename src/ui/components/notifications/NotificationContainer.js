// NotificationContainer - global floating container mounted on document.body,
// outside every layout, so notifications survive page/panel switches, are
// never clipped by overflow, and never capture pointer events outside
// their own cards.

import { NotificationCard } from './NotificationCard.js';

export class NotificationContainer {
    constructor(store) {
        this.store = store;
        this.root = null;
        this.cards = new Map(); // id -> NotificationCard
        this._onVisibility = () => this._handleVisibility();
        this._unsubscribe = null;
        // Optional bridge for string actions forwarded by the backend.
        this.onBackendAction = null;
    }

    init() {
        if (this.root) return;
        this.root = document.createElement('div');
        this.root.id = 'auralyne-notifications';
        this.root.className = 'auralyne-notifications';
        this.root.setAttribute('aria-live', 'polite');
        document.body.appendChild(this.root);

        this._unsubscribe = this.store.subscribe(() => this.render());
        document.addEventListener('visibilitychange', this._onVisibility);
        this.render();
    }

    _handleVisibility() {
        const hidden = document.hidden;
        for (const card of this.cards.values()) {
            if (card.destroyed) continue;
            if (hidden) card.suspend(); else card.restore();
        }
    }

    render() {
        if (!this.root) return;
        const visible = this.store.getVisible();
        const visibleIds = new Set(visible.map((n) => n.id));

        // Close cards no longer visible; FLIP-animate the siblings that
        // shift up into the freed slot.
        for (const [id, card] of this.cards) {
            if (!visibleIds.has(id) && !card.destroyed && !card._closed) {
                card.close();
                card.el.addEventListener('animationend', () => this._cleanupCard(id), { once: true });
                setTimeout(() => this._cleanupCard(id), 400);
            }
        }

        // Positions before insertion, for FLIP of existing cards.
        const before = new Map();
        this.cards.forEach((card) => {
            if (!card.destroyed && card.el.isConnected) {
                before.set(card.n.id, card.el.getBoundingClientRect().top);
            }
        });

        // Create cards for new notifications.
        for (const n of visible) {
            if (this.cards.has(n.id)) continue;
            const card = new NotificationCard(n, {
                onDismiss: (id) => this.store.remove(id),
                onAction: (id, action, notification) => this._onAction(id, action, notification),
            });
            this.cards.set(n.id, card);
            this.root.appendChild(card.el);
            this._flip(card, before.get(n.id));
        }

        // Keep DOM order identical to store order (oldest first).
        for (const n of visible) {
            const card = this.cards.get(n.id);
            if (card && !card.destroyed && card.el.parentElement === this.root) {
                this.root.appendChild(card.el);
            }
        }
    }

    _flip(card, oldTop) {
        if (oldTop === undefined) return;
        requestAnimationFrame(() => {
            const delta = oldTop - card.el.getBoundingClientRect().top;
            if (Math.abs(delta) < 1) return;
            card.el.style.transition = 'none';
            card.el.style.transform = `translateY(${delta}px)`;
            requestAnimationFrame(() => {
                card.el.style.transition = '';
                card.el.style.transform = '';
            });
        });
    }

    _cleanupCard(id) {
        const card = this.cards.get(id);
        if (card) { card.destroy(); this.cards.delete(id); }
    }

    _onAction(id, action, notification) {
        if (typeof action === 'string' && this.onBackendAction) {
            try { this.onBackendAction(id, action, notification); } catch (e) {
                console.error('[Notifications] backend action error', e);
            }
        }
    }

    /** Remove everything (app shutdown / tests). */
    destroy() {
        document.removeEventListener('visibilitychange', this._onVisibility);
        if (this._unsubscribe) this._unsubscribe();
        for (const card of this.cards.values()) card.destroy();
        this.cards.clear();
        if (this.root) { this.root.remove(); this.root = null; }
    }
}

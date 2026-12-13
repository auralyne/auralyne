// NotificationStore - centralized state for the floating notification system.
// Holds the visible notifications (max N) and the pending queue.
// Framework-free: subscribers are notified on every mutation so the
// container can re-render without polling.

const PRIORITY_ORDER = { low: 0, normal: 1, high: 2, critical: 3 };

export class NotificationStore {
    constructor({ maxVisible = 3 } = {}) {
        this.maxVisible = maxVisible;
        this.visible = [];   // Notification[] currently rendered
        this.queue = [];     // Notification[] waiting for a slot
        this._listeners = new Set();
        this._seq = 0;
    }

    subscribe(fn) {
        this._listeners.add(fn);
        return () => this._listeners.delete(fn);
    }

    _emit() {
        for (const fn of this._listeners) {
            try { fn(); } catch (e) { console.error('[Notifications] listener error', e); }
        }
    }

    nextId() {
        this._seq += 1;
        return `ntf-${Date.now().toString(36)}-${this._seq}`;
    }

    /** Insert a notification: visible if a slot is free, else queued by priority. */
    add(notification) {
        const n = { priority: 'normal', ...notification };
        if (this.visible.length < this.maxVisible) {
            this.visible.push(n);
        } else {
            // Insert sorted by priority desc, then arrival order.
            const prio = PRIORITY_ORDER[n.priority] ?? 1;
            let idx = this.queue.length;
            while (idx > 0) {
                const qPrio = PRIORITY_ORDER[this.queue[idx - 1].priority] ?? 1;
                if (qPrio >= prio) break;
                idx -= 1;
            }
            this.queue.splice(idx, 0, n);
        }
        this._emit();
        return n.id;
    }

    /**
     * Dedupe-aware add: if a notification with the same `key` is already
     * visible or queued, merge the new fields into it and refresh instead
     * of stacking a duplicate.
     */
    addOrUpdate(notification) {
        if (!notification.key) return this.add(notification);
        const all = [...this.visible, ...this.queue];
        const existing = all.find((n) => n.key === notification.key);
        if (existing) {
            Object.assign(existing, notification, { id: existing.id });
            existing._updatedAt = Date.now();
            this._emit();
            return existing.id;
        }
        return this.add(notification);
    }

    remove(id) {
        const vi = this.visible.findIndex((n) => n.id === id);
        if (vi >= 0) {
            const [removed] = this.visible.splice(vi, 1);
            this._promote();
            this._emit();
            return removed;
        }
        const qi = this.queue.findIndex((n) => n.id === id);
        if (qi >= 0) {
            const [removed] = this.queue.splice(qi, 1);
            this._emit();
            return removed;
        }
        return null;
    }

    _promote() {
        while (this.visible.length < this.maxVisible && this.queue.length > 0) {
            // Queue is kept sorted by priority; take the first.
            const next = this.queue.shift();
            this.visible.push(next);
        }
    }

    clearQueue() {
        const removed = this.queue.splice(0);
        if (removed.length) this._emit();
        return removed;
    }

    getVisible() { return this.visible; }
    getQueue() { return this.queue; }
    getById(id) {
        return this.visible.find((n) => n.id === id)
            || this.queue.find((n) => n.id === id)
            || null;
    }
}

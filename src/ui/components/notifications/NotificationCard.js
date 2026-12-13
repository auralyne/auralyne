// NotificationCard - visual component for a single notification.
// Owns its DOM node and its timer. The lifetime/progress animation is
// fixed (not affected by hover); suspend()/restore() only react to window
// visibility changes. All callbacks are isolated so a failing action can
// never break the manager.

import { t } from '../../../i18n/index.js';

const TYPE_META = {
    info:          { icon: 'i',  label: 'Info' },
    success:       { icon: '✓',  label: 'Success' },
    warning:       { icon: '!',  label: 'Warning' },
    error:         { icon: '×',  label: 'Error' },
    update:        { icon: '↑',  label: 'Update' },
    news:          { icon: '★',  label: 'News' },
    confirmation:  { icon: '?',  label: 'Confirmation' },
    progress:      { icon: '…',  label: 'Progress' },
};

// Default display durations per type (ms). 0/Infinity => sticky.
export const DEFAULT_DURATIONS = {
    info: 5000,
    success: 4500,
    warning: 6500,
    error: 8000,
    update: 6000,
    news: 8000,
    confirmation: 0,
    progress: 0,
};

function safeCall(fn, ...args) {
    if (typeof fn !== 'function') return;
    try { fn(...args); } catch (e) { console.error('[Notifications] callback error', e); }
}

export class NotificationCard {
    /**
     * @param {object} notification - store entry (id, type, title, ...)
     * @param {object} handlers - { onDismiss(id), onAction(id, action) }
     */
    constructor(notification, handlers) {
        this.n = notification;
        this.handlers = handlers;
        this.destroyed = false;
        this._closed = false;
        this._rafId = null;
        this._timeoutId = null;
        // Deadline-based timing: _deadline is the performance.now()
        // timestamp at which the notification expires. Pause stores the
        // remaining time; resume re-arms from it. This avoids the
        // double-subtraction drift that used to freeze notifications.
        this._durationMs = this._duration();
        this._remaining = this._durationMs;
        this._deadline = 0;
        this._paused = false;
        this._buildDom();
        this._bindEvents();
        if (this._hasTimer()) {
            this._startTimer();
        }
    }

    _duration() {
        if (this.n.persistent) return Infinity;
        const d = this.n.duration;
        if (d === undefined || d === null) return DEFAULT_DURATIONS[this.n.type] ?? 5000;
        return d;
    }

    _hasTimer() {
        return this._durationMs > 0 && this._durationMs !== Infinity;
    }

    _buildDom() {
        const meta = TYPE_META[this.n.type] || TYPE_META.info;
        const el = document.createElement('div');
        el.className = `ntf-card ntf-${this.n.type}`;
        el.setAttribute('role', 'status');
        el.dataset.ntfId = this.n.id;

        const imgHtml = this.n.image
            ? `<img class="ntf-img" src="${this.n.image}" alt="" draggable="false">`
            : '';
        const descHtml = this.n.description
            ? `<div class="ntf-desc" title="${escapeAttr(this.n.description)}">${escapeHtml(this.n.description)}</div>`
            : '';
        const actions = (this.n.actions || []).slice(0, 2);
        const actionsHtml = actions.length
            ? `<div class="ntf-actions">${actions.map((a, i) =>
                `<button type="button" class="ntf-btn${a.primary ? ' ntf-btn-primary' : ''}" data-idx="${i}">${escapeHtml(a.label || 'OK')}</button>`
            ).join('')}</div>`
            : '';
        const barHtml = this._remaining > 0 && this._remaining !== Infinity
            ? '<div class="ntf-progress"><div class="ntf-progress-bar"></div></div>'
            : '';

        el.innerHTML = `
            <div class="ntf-icon" aria-hidden="true">${meta.icon}</div>
            ${imgHtml}
            <div class="ntf-body">
                <div class="ntf-title">${escapeHtml(this.n.title || t(meta.label))}</div>
                ${descHtml}
                ${actionsHtml}
            </div>
            <button type="button" class="ntf-close" aria-label="${t('Close')}">×</button>
            ${barHtml}
        `;

        // Image failure => hide it, keep proportions via CSS object-fit.
        const img = el.querySelector('.ntf-img');
        if (img) {
            img.addEventListener('error', () => { img.style.display = 'none'; }, { once: true });
        }
        this.el = el;
        this._bar = el.querySelector('.ntf-progress-bar');
        this._actionBtns = Array.from(el.querySelectorAll('.ntf-btn'));
    }

    _bindEvents() {
        this.el.querySelector('.ntf-close').addEventListener('click', () => this.close());
        this._actionBtns.forEach((btn) => {
            btn.addEventListener('click', () => {
                const idx = Number(btn.dataset.idx);
                const action = (this.n.actions || [])[idx];
                if (!action || this._closed) return;
                btn.disabled = true; // double-click protection
                if (typeof action.onClick === 'function') {
                    safeCall(action.onClick, this.n);
                } else if (action.action && this.handlers.onAction) {
                    safeCall(this.handlers.onAction, this.n.id, action.action, this.n);
                }
                if (action.keepOpen !== true) this.close();
            });
        });
        // No hover pause: the lifetime/progress animation is fixed and
        // must not change with mouse position. Only window visibility
        // (document.hidden) suspends the timer, via suspend()/restore().
        // Keyboard: Escape closes when focused inside.
        this.el.addEventListener('keydown', (e) => {
            if (e.key === 'Escape') { e.stopPropagation(); this.close(); }
        });
    }

    _startTimer() {
        this._deadline = performance.now() + this._remaining;
        this._tick();
        this._armTimeout();
    }

    _armTimeout() {
        if (this._timeoutId) clearTimeout(this._timeoutId);
        const left = Math.max(0, this._deadline - performance.now());
        this._timeoutId = setTimeout(() => this._expire(), left);
    }

    _tick() {
        if (this.destroyed || this._paused || this._closed || !this._hasTimer()) return;
        const left = Math.max(0, this._deadline - performance.now());
        this._remaining = left;
        if (this._bar) {
            this._bar.style.width = `${(left / this._durationMs) * 100}%`;
        }
        if (left > 0) {
            this._rafId = requestAnimationFrame(() => this._tick());
        } else {
            this._expire();
        }
    }

    _expire() {
        if (this._closed) return;
        this.close();
    }

    pause() {
        if (this._paused || this._closed || !this._hasTimer()) return;
        this._paused = true;
        // Snapshot the true remaining time from the deadline — never
        // subtract elapsed twice.
        this._remaining = Math.max(0, this._deadline - performance.now());
        if (this._timeoutId) { clearTimeout(this._timeoutId); this._timeoutId = null; }
        if (this._rafId) { cancelAnimationFrame(this._rafId); this._rafId = null; }
    }

    resume() {
        if (!this._paused || this._closed || !this._hasTimer()) return;
        this._paused = false;
        if (this._remaining <= 0) {
            this._expire();
            return;
        }
        this._deadline = performance.now() + this._remaining;
        this._armTimeout();
        this._tick();
    }

    /** Programmatic pause (window hidden). */
    suspend() { this.pause(); }
    restore() { this.resume(); }

    /** Close: run onClose once, remove from the store, then animate out. */
    close() {
        if (this._closed) return;
        this._closed = true;
        safeCall(this.n.onClose, this.n);
        // Notify the store so the notification is really gone (queued
        // promotions, dismissAll consistency). store.remove is idempotent.
        safeCall(this.handlers.onDismiss, this.n.id);
        if (this._timeoutId) { clearTimeout(this._timeoutId); this._timeoutId = null; }
        if (this._rafId) { cancelAnimationFrame(this._rafId); this._rafId = null; }
        this.el.classList.add('ntf-leaving');
        const done = () => this.destroy();
        this.el.addEventListener('animationend', done, { once: true });
        // Fallback if animations are disabled (reduced motion).
        setTimeout(done, 350);
    }

    destroy() {
        if (this.destroyed) return;
        this.destroyed = true;
        if (this._timeoutId) clearTimeout(this._timeoutId);
        if (this._rafId) cancelAnimationFrame(this._rafId);
        this.el.remove();
    }
}

function escapeHtml(s) {
    return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}
function escapeAttr(s) {
    return escapeHtml(s).replace(/'/g, '&#39;');
}

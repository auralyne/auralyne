// NotificationHost - Global notification container
import { NotificationManager } from './NotificationManager.js';

export class NotificationHost {
    constructor() {
        this.container = null;
        this.manager = new NotificationManager();
        this.setupEventListeners();
    }

    init() {
        // Create notification container
        if (!this.container) {
            this.container = document.createElement('div');
            this.container.id = 'notification-host';
            this.container.className = 'notification-host';
            document.body.appendChild(this.container);
        }
    }

    setupEventListeners() {
        if (window.__TAURI__) {
            // Listen for notification show
            window.__TAURI__.event.listen('notification_show', (event) => {
                const notification = event.payload;
                this.manager.showNotification(notification);
            });

            // Listen for notification update
            window.__TAURI__.event.listen('notification_update', (event) => {
                const notification = event.payload;
                this.manager.updateNotification(notification);
            });

            // Listen for notification hide
            window.__TAURI__.event.listen('notification_hide', () => {
                this.manager.hideNotification();
            });

            // Listen for notification retry
            window.__TAURI__.event.listen('notification_retry', (event) => {
                const notificationId = event.payload;
                this.manager.handleRetry(notificationId);
            });
        }
    }
}

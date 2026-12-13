// NotificationManager - Manages notification UI
import tauriClient from '../../backend/TauriClient.js';
import { t } from '../../../i18n/index.js';

export class NotificationManager {
    constructor() {
        this.currentNotification = null;
        this.container = null;
    }

    showNotification(notification) {
        // Create container if it doesn't exist
        if (!this.container) {
            this.container = document.getElementById('notification-host');
            if (!this.container) {
                console.error('[Notification] Notification host container not found');
                return;
            }
        }

        // Remove existing notification
        this.hideNotification();

        // Create notification element based on type
        const element = this.createNotificationElement(notification);
        this.container.appendChild(element);
        this.currentNotification = { data: notification, element };
    }

    updateNotification(notification) {
        if (!this.currentNotification || this.currentNotification.data.id !== notification.id) {
            return;
        }

        // Update progress if it's a progress notification
        if (notification.notification_type === 'Progress' && notification.progress !== undefined) {
            const progressBar = this.currentNotification.element.querySelector('.notification-progress-bar');
            if (progressBar) {
                const percentage = Math.round(notification.progress * 100);
                progressBar.style.width = `${percentage}%`;
                const progressText = this.currentNotification.element.querySelector('.notification-progress-text');
                if (progressText) {
                    progressText.textContent = `${percentage}%`;
                }
            }
        }
    }

    hideNotification() {
        if (this.currentNotification && this.currentNotification.element) {
            this.currentNotification.element.remove();
            this.currentNotification = null;
        }
    }

    createNotificationElement(notification) {
        const element = document.createElement('div');
        element.className = `notification notification-${notification.notification_type.toLowerCase()}`;
        element.dataset.notificationId = notification.id;

        if (notification.notification_type === 'Progress') {
            element.innerHTML = `
                <div class="notification-content">
                    <div class="notification-title">${notification.title}</div>
                    <div class="notification-progress">
                        <div class="notification-progress-bar"></div>
                        <div class="notification-progress-text">0%</div>
                    </div>
                </div>
            `;
            // Set initial progress
            if (notification.progress !== undefined) {
                const percentage = Math.round(notification.progress * 100);
                const progressBar = element.querySelector('.notification-progress-bar');
                progressBar.style.width = `${percentage}%`;
                const progressText = element.querySelector('.notification-progress-text');
                progressText.textContent = `${percentage}%`;
            }
        } else if (notification.notification_type === 'Error') {
            element.innerHTML = `
                <div class="notification-content">
                    <div class="notification-title">${notification.title}</div>
                    <div class="notification-message">${notification.message}</div>
                    <div class="notification-actions">
                        <button class="notification-btn notification-btn-ignore" data-action="ignore">${t('Ignore')}</button>
                        <button class="notification-btn notification-btn-retry" data-action="retry">${t('Retry')}</button>
                    </div>
                </div>
            `;
            // Add action listeners
            element.querySelector('.notification-btn-ignore').addEventListener('click', () => {
                this.handleAction(notification.id, 'Ignore');
            });
            element.querySelector('.notification-btn-retry').addEventListener('click', () => {
                this.handleAction(notification.id, 'Retry');
            });
        } else {
            element.innerHTML = `
                <div class="notification-content">
                    <div class="notification-title">${notification.title}</div>
                    <div class="notification-message">${notification.message}</div>
                </div>
            `;
        }

        return element;
    }

    async handleAction(notificationId, action) {
        // Send action to backend
        try {
            await tauriClient.invoke('handle_notification_action', {
                notificationId,
                action
            });
        } catch (error) {
            console.error('[Notification] Failed to handle action:', error);
        }
    }

    async handleRetry(notificationId) {
        // This is called when backend emits a retry event
        // The UI should just show that a retry is happening
        console.log('[Notification] Retry triggered for:', notificationId);
    }
}

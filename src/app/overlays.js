// AuralyneApp — Overlay panels, nav actions, project file attachments.
// Methods are mixed into AuralyneApp.prototype (see mixins.js).

import { conversationService } from '../services/conversation/ConversationService.js';
import { workspaceService } from '../services/workspace/WorkspaceService.js';
import { messageService } from '../services/message/MessageService.js';
import { modelService } from '../services/model/ModelService.js';
import { providerService } from '../services/provider/ProviderService.js';
import { attachmentService } from '../services/attachment/AttachmentService.js';
import { settingsPanel } from '../ui/components/SettingsPanel.js';
import { marketplacePanel } from '../ui/components/MarketplacePanel.js';
import { skillsPanel } from '../ui/components/SkillsPanel.js';
import { onboardingPanel } from '../ui/components/OnboardingPanel.js';
import { initWindowChrome, syncThemeWithOs } from '../ui/windowChrome.js';
import { initUpdatePrompt } from '../ui/components/UpdatePrompt.js';
import { initWhatsNew } from '../ui/components/WhatsNew.js';
import { initI18n, applyStaticI18n, setLang, getLang, LANGS, LANG_NAMES, t } from '../i18n/index.js';
import { mountWildlife } from '../decor/PixelWildlife.js';
import tauriClient from '../backend/TauriClient.js';
import workspaceIcon from '../assets/workspace.png';
import { marked } from 'marked';
import hljs from 'highlight.js/lib/core';
import xml from 'highlight.js/lib/languages/xml';
import javascript from 'highlight.js/lib/languages/javascript';
import python from 'highlight.js/lib/languages/python';
import rust from 'highlight.js/lib/languages/rust';
import css from 'highlight.js/lib/languages/css';
import bash from 'highlight.js/lib/languages/bash';
import json from 'highlight.js/lib/languages/json';
import 'highlight.js/styles/github-dark.css';
import { renderMarkdown, fitTables } from '../utils/markdown.js';
import { notifications } from '../ui/components/notifications/index.js';
import { formatModelDisplayName } from '../utils/modelName.js';
export class OverlaysMethods {
    closeOverlayPanels() {
        const wasOpen = settingsPanel.isOpen || marketplacePanel.isOpen || skillsPanel.isOpen;
        if (settingsPanel.isOpen) settingsPanel.close();
        if (marketplacePanel.isOpen) marketplacePanel.close();
        if (skillsPanel.isOpen) {
            skillsPanel.close();
            this._skillCatalog = null; // skills may have been added/removed
        }
        if (wasOpen) this.restoreNavAfterOverlay();
    }

    // Overlay pages keep the sidebar exactly as the user left it: collapsed
    // stays collapsed, closed rail stays a 64px icon strip, open panel stays
    // open. The .overlay-open class (set by the panels) already raises the
    // sidebar above the page — nothing else to do here.
    enterOverlayNavMode() {
    }

    restoreNavAfterOverlay() {
        const welcomeActive = !!document.getElementById('welcome-screen')
            ?.classList.contains('active');
        this.applyWelcomeNavMode(welcomeActive);
    }

    handleNavAction(action) {
        // The marketplace overlay hosts TWO sidebar entries: 'marketplace'
        // (model library) and 'skills' (extensions/plugins deep-link).
        // libraryPage tells them apart — clicking 'marketplace' while the
        // plugins view is open must NOT early-return, it switches to home.
        // isOpen can desync from the DOM (a crashed open() leaves the flag
        // set while the page stays .hidden) — in that state every nav
        // click early-returns and the overlay looks dead until F5. Treat
        // "flag set but page hidden" as closed.
        const mpPage = document.getElementById('marketplace-page');
        const mpReallyOpen = marketplacePanel.isOpen
            && !!mpPage && !mpPage.classList.contains('hidden');
        if (!mpReallyOpen && marketplacePanel.isOpen) marketplacePanel.isOpen = false;
        const onPluginsView = mpReallyOpen
            && marketplacePanel.libraryPage === 'plugins';
        // Clicking the tab you're already on must not reload the page.
        if ((action === 'settings' && settingsPanel.isOpen)
            || (action === 'marketplace' && mpReallyOpen && !onPluginsView)
            || (action === 'skills' && onPluginsView)) {
            return;
        }
        // Switching between the two overlays keeps the sidebar in overlay
        // mode — restoring then re-entering it would flicker for nothing.
        const overlayWasOpen = settingsPanel.isOpen || mpReallyOpen || skillsPanel.isOpen;
        const isOverlayAction = action === 'settings' || action === 'marketplace' || action === 'skills';
        if (settingsPanel.isOpen) settingsPanel.close();
        if (marketplacePanel.isOpen) marketplacePanel.close();
        if (skillsPanel.isOpen) {
            skillsPanel.close();
            this._skillCatalog = null;
        }
        if (!overlayWasOpen || !isOverlayAction) {
            this.restoreNavAfterOverlay();
        }
        switch(action) {
            case 'new-chat':
                this.newConversation();
                break;
            case 'new-workspace':
                this.openWorkspaceModal(null);
                break;
            case 'marketplace':
                this.enterOverlayNavMode();
                marketplacePanel.open();
                break;
            case 'skills':
                // Extensions (skills/tools/packs/MCP) live inside the
                // marketplace now — the sidebar entry deep-links there.
                this.enterOverlayNavMode();
                marketplacePanel.openPlugins();
                break;
            case 'freefall':
                // Opens the transparent Auralyne Flow overlay. With no task it
                // shows the compose/consent screen; the session itself
                // starts from the overlay (or deep-links with a task).
                tauriClient.freefallStart().catch(e => {
                    console.warn('[FreeFall] start failed:', e);
                });
                break;
            case 'settings':
                this.enterOverlayNavMode();
                this.openSettingsModal();
                break;
        }
    }

    async handleFileUpload() {
        try {
            const selectedFiles = await tauriClient.openFileDialog();
            console.log('[File Upload] Selected files:', selectedFiles);

            if (selectedFiles && selectedFiles.length > 0) {
                // Persisted attachments need a conversation id.
                if (!this.currentConversationId) {
                    await this.newConversation();
                }
                if (!this.currentConversationId) return;

                // Optimistic pass: every chip appears immediately, then all
                // files persist in parallel and get their DB id patched in.
                const pending = [];
                const normPath = (p) => String(p || '').toLowerCase();
                for (const file of selectedFiles) {
                    // Skip files already pinned to this chat.
                    if (this.attachedFiles.some(f => normPath(f.path) === normPath(file.path))) {
                        continue;
                    }
                    // Same media gate as drag & drop: images, videos and
                    // audio require a multimodal model with Vision on.
                    const fileMediaKind = this.mediaKindOfFile(file);
                    if (fileMediaKind) {
                        const refusal = await this.mediaRefusalKind(fileMediaKind);
                        if (refusal) {
                            const noun = { image: 'an image', video: 'a video', audio: 'an audio file' }[fileMediaKind] || 'media';
                            if (refusal === 'disabled') {
                                notifications.warning({
                                    title: t('Vision disabled'),
                                    description: t('This model supports multimodal input but it is disabled. Enable it to send images, videos and audio.'),
                                    duration: 0,
                                    persistent: true,
                                    actions: [
                                        { label: t('Enable vision'), primary: true, onClick: () => this.enableVision() },
                                    ],
                                });
                            } else {
                                notifications.warning({
                                    title: t('Multimodal not supported'),
                                    description: `${file.name || 'This file'} is ${noun} — the current model does not support ${fileMediaKind} analysis.`,
                                    duration: 6000,
                                });
                            }
                            continue;
                        }
                    }
                    const localId = `local_${Date.now()}_${Math.random().toString(36).slice(2, 9)}`;
                    this.attachedFiles.push({
                        id: localId,
                        name: file.name,
                        path: file.path,
                        size: file.size,
                        extension: file.extension,
                        type: 'file',
                        pending: true
                    });
                    pending.push({ file, localId });
                }
                this.renderAttachedFiles();

                await Promise.all(pending.map(async ({ file, localId }) => {
                    try {
                        const dbId = await attachmentService.add(this.currentConversationId, file.path);
                        const item = this.attachedFiles.find(f => f.id === localId);
                        if (item) {
                            item.id = dbId;
                            item.pending = false;
                        }
                    } catch (e) {
                        console.warn('[File Upload] Failed to persist attachment:', e);
                        // Keep the chip usable for this session even if the
                        // DB write failed — same fallback as before.
                        const item = this.attachedFiles.find(f => f.id === localId);
                        if (item) item.pending = false;
                    }
                }));

                // Update UI
                this.renderAttachedFiles();
                this.loadAttachments();
                this.loadConversations();

                this.closeAttachSheet();
            }
        } catch (error) {
            console.error('[File Upload] Error:', error);
            notifications.error({
                title: t('File selection failed'),
                description: String(error?.message || error),
            });
        }
    }

    async handleFolderUpload() {
        try {
            const folderPath = await tauriClient.openProjectDialog();
            console.log('[Project Upload] Selected folder path:', folderPath);

            if (folderPath) {
                await this.attachFolderPath(folderPath);
            }
        } catch (error) {
            console.error('[Project Upload] Error:', error);
            const errorMessage = error?.message || error?.toString() || t('Unknown error');
            notifications.error({
                title: t('Project creation failed'),
                description: errorMessage,
            });
        }
    }

    // Live project file counts: rescan each attached project every 5s so
    // the badge reflects files created/deleted by the agent (or by hand)
    // without waiting for a conversation reload. scan_project is
    // incremental and also refreshes the project_files index the tools
    // rely on, so the count and the agent's view stay in sync.
    _ensureProjectCountPolling() {
        if (this._projectCountTimer) return;
        this._projectCountTimer = setInterval(() => this._pollProjectFileCounts(), 5000);
    }

    async _pollProjectFileCounts() {
        const folders = (this.attachedFolders || []).filter(f => f.id && !f.pending);
        if (folders.length === 0) {
            clearInterval(this._projectCountTimer);
            this._projectCountTimer = null;
            return;
        }
        const tray = document.getElementById('attachment-tray');
        for (const item of folders) {
            try {
                const count = await tauriClient.scanProject(item.id);
                if (typeof count !== 'number' || count === item.fileCount) continue;
                item.fileCount = count;
                const badge = tray && tray.querySelector(`.attached-folder-badge[data-id="${item.id}"] .folder-count`);
                if (badge) {
                    badge.textContent = `· ${count} ${t(count > 1 ? 'files' : 'file')}`;
                }
            } catch (e) {
                // Project dir may be gone — leave the last known count.
            }
        }
    }

    renderAttachedFiles() {
        const attachmentTray = document.getElementById('attachment-tray');
        if (!attachmentTray) return;

        attachmentTray.innerHTML = '';

        // Combine regular files and folder structures
        const allAttachments = [
            ...this.attachedFiles.filter(f => f.type !== 'folder'),
            ...this.attachedFolders
        ];

        if (allAttachments.length === 0) {
            attachmentTray.classList.add('empty');
            return;
        }

        attachmentTray.classList.remove('empty');

        this._ensureProjectCountPolling();

        allAttachments.forEach(item => {
            if (item.type === 'folder') {
                // Render folder badge
                const folderBadge = document.createElement('div');
                folderBadge.className = 'attached-folder-badge';
                folderBadge.dataset.id = item.id;

                folderBadge.innerHTML = `
                    <div class="folder-icon">
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                            <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
                        </svg>
                    </div>
                    <div class="folder-name" title="${item.name}">${item.name}<span class="folder-count">${item.pending ? '…' : `· ${item.fileCount || 0} ${t(item.fileCount > 1 ? 'files' : 'file')}`}</span></div>
                    <button class="folder-remove-btn" data-id="${item.id}" title="${t('Remove folder')}">
                        <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                `;

                attachmentTray.appendChild(folderBadge);

                // Add remove button event listener
                folderBadge.querySelector('.folder-remove-btn').addEventListener('click', (e) => {
                    e.stopPropagation();
                    this.removeAttachment(item.id);
                });
            } else {
                // Render file card
                const fileCard = document.createElement('div');
                fileCard.className = 'attached-file-card';
                fileCard.dataset.id = item.id;

                // Get file icon based on type
                const iconSvg = this.getFileIcon(item.extension);

                fileCard.innerHTML = `
                    <div class="file-icon">
                        ${iconSvg}
                    </div>
                    <div class="file-name" title="${item.name}">${item.name}</div>
                    <button class="file-remove-btn" data-id="${item.id}" title="${t('Remove file')}" aria-label="${t('Remove {name}', { name: item.name })}">
                        <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                `;

                // Images get a real thumbnail (data-URL cached per path);
                // the generic icon stays as fallback while it loads.
                if (this.isImageFile({ name: item.name }) && item.path) {
                    const iconWrap = fileCard.querySelector('.file-icon');
                    const img = document.createElement('img');
                    img.className = 'attached-thumb';
                    img.alt = '';
                    this._loadImagePreview(item.path).then(url => {
                        if (url && fileCard.isConnected) {
                            iconWrap.innerHTML = '';
                            iconWrap.appendChild(img);
                            img.src = url;
                        }
                    });
                }

                attachmentTray.appendChild(fileCard);

                // Add remove button event listener
                fileCard.querySelector('.file-remove-btn').addEventListener('click', (e) => {
                    e.stopPropagation();
                    this.removeAttachment(item.id);
                });
            }
        });
    }

    // Data-URL thumbnail for an image path, cached so re-renders (and
    // conversation switches) don't re-read the file.
    async _loadImagePreview(path) {
        try {
            if (!this._imagePreviewCache) this._imagePreviewCache = new Map();
            let url = this._imagePreviewCache.get(path);
            if (!url) {
                url = await tauriClient.getImageDataUrl(path);
                this._imagePreviewCache.set(path, url);
            }
            return url;
        } catch (e) {
            return null;
        }
    }

    getFileIcon(extension) {
        const ext = extension.toLowerCase();

        // PDF
        if (ext === 'pdf') {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/>
                <polyline points="14 2 14 8 20 8"/>
                <text x="8" y="16" font-size="7" fill="currentColor" font-weight="bold">PDF</text>
            </svg>`;
        }

        // Code files
        const codeExtensions = ['js', 'ts', 'jsx', 'tsx', 'py', 'java', 'cpp', 'c', 'h', 'cs', 'go', 'rs', 'rb', 'php', 'swift', 'kt', 'scala', 'rust', 'sql', 'sh', 'bash', 'ps1'];
        if (codeExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <polyline points="16 18 22 12 16 6"/>
                <polyline points="8 6 2 12 8 18"/>
            </svg>`;
        }

        // Document files
        const docExtensions = ['doc', 'docx', 'txt', 'rtf', 'odt', 'md'];
        if (docExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/>
                <polyline points="14 2 14 8 20 8"/>
                <line x1="16" y1="13" x2="8" y2="13"/>
                <line x1="16" y1="17" x2="8" y2="17"/>
                <line x1="10" y1="9" x2="8" y2="9"/>
            </svg>`;
        }

        // Spreadsheet
        const sheetExtensions = ['xls', 'xlsx', 'csv', 'ods'];
        if (sheetExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/>
                <polyline points="14 2 14 8 20 8"/>
                <rect x="8" y="13" width="8" height="6" rx="1"/>
            </svg>`;
        }

        // Images (vision attachments)
        const imageExtensions = ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tiff', 'tif', 'svg', 'ico'];
        if (imageExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <rect x="3" y="3" width="18" height="18" rx="2" ry="2"/>
                <circle cx="8.5" cy="8.5" r="1.5"/>
                <polyline points="21 15 16 10 5 21"/>
            </svg>`;
        }

        // Videos (mtmd video input)
        const videoExtensions = ['mp4', 'mov', 'm4v', 'mkv', 'webm', 'avi', 'wmv', 'flv', 'mpg', 'mpeg', '3gp', '3g2', 'ts', 'mts', 'm2ts'];
        if (videoExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <polygon points="23 7 16 12 23 17 23 7"/>
                <rect x="1" y="5" width="15" height="14" rx="2" ry="2"/>
            </svg>`;
        }

        // Archive
        const archiveExtensions = ['zip', 'rar', '7z', 'tar', 'gz'];
        if (archiveExtensions.includes(ext)) {
            return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M21 8v13H3V8"/>
                <rect x="1" y="3" width="22" height="5"/>
                <line x1="10" y1="12" x2="14" y2="12"/>
            </svg>`;
        }

        // Generic file icon
        return `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/>
            <polyline points="14 2 14 8 20 8"/>
        </svg>`;
    }

    async removeAttachment(itemId) {
        const item =
            this.attachedFolders.find(f => f.id === itemId) ||
            this.attachedFiles.find(f => f.id === itemId);

        // Persist the removal server-side so the item does not come back
        // when the conversation is reopened.
        try {
            if (item?.type === 'folder') {
                await tauriClient.detachProjectFromConversation(this.currentConversationId, item.id);
            } else {
                await attachmentService.delete(String(itemId));
            }
        } catch (e) {
            console.warn('[ATTACH] Failed to persist removal:', e);
        }

        this.attachedFiles = this.attachedFiles.filter(f => f.id !== itemId);
        this.attachedFolders = this.attachedFolders.filter(f => f.id !== itemId);
        this.renderAttachedFiles();
        this.loadConversations(); // refresh sidebar counts
    }

    clearAttachments() {
        // Attachments stay pinned to the chat bar like projects: files and
        // folders are only removed manually or when switching conversation.
        this.renderAttachedFiles();
    }

    // ------------------------------------------------------------------
    // Paste Vault — large pastes are stored as documents, not inlined.
    // ------------------------------------------------------------------

}

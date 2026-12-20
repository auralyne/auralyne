// AuralyneApp — File attachments, media checks, attachment cards.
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
import auralyneLogo from '../assets/auralyne-logo.png';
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
export class AttachmentsMethods {
    async handleDroppedFiles(files) {
        for (const file of files) {
            await this.handleFileAttachment(file);
        }
    }

    // Tauri drop path: payload is an absolute path string. Resolve whether it
    // is a file (attachment) or a directory (project) via the backend.
    async handleDroppedPath(pathString) {
        const meta = await tauriClient.pathMetadata(pathString);
        console.log('[DROP] pathMetadata:', meta);
        if (meta.is_dir) {
            await this.attachFolderPath(meta.path);
        } else if (meta.is_file) {
            // Same shape as the HTML5 File objects handleFileAttachment
            // expects: { name, path, size, extension }.
            await this.handleFileAttachment(meta);
        }
    }

    // Attach a folder as a project (shared by the folder button dialog and
    // drag & drop).
    async attachFolderPath(folderPath) {
        // Same folder already pinned: attaching it twice would duplicate
        // the project in the chat for zero benefit.
        const norm = (p) => String(p || '').toLowerCase();
        if (this.attachedFolders.some(f => norm(f.path) === norm(folderPath))) {
            notifications.info({
                title: t('Already attached'),
                description: `${folderPath.split(/[\\/]/).filter(Boolean).pop() || folderPath} is already attached to this chat.`,
                duration: 3000,
            });
            return;
        }

        // Persisted projects need a conversation id: dropping a folder on
        // the welcome screen must create one first (same as files).
        if (!this.currentConversationId) {
            await this.newConversation();
        }
        if (!this.currentConversationId) return;

        // Optimistic badge: show the folder instantly, create + scan the
        // project in the background and patch the item when done.
        const folderName = folderPath.split(/[\\/]/).filter(Boolean).pop() || folderPath;
        const item = {
            id: `pending_folder_${Date.now()}_${Math.random().toString(36).slice(2, 9)}`,
            name: folderName,
            path: folderPath,
            type: 'folder',
            fileCount: 0,
            pending: true
        };
        this.attachedFolders.push(item);
        this.renderAttachedFiles();

        (async () => {
            try {
                const projectInfo = await tauriClient.createProject(folderPath, this.currentConversationId);
                console.log('[Project Upload] Project created:', projectInfo);
                const fileCount = await tauriClient.scanProject(projectInfo.id);
                console.log('[Project Upload] Project scanned, files found:', fileCount);
                item.id = projectInfo.id;
                item.name = projectInfo.name || folderName;
                item.fileCount = fileCount;
                item.pending = false;
            } catch (error) {
                console.error('[Project Upload] Failed:', error);
                const idx = this.attachedFolders.indexOf(item);
                if (idx !== -1) this.attachedFolders.splice(idx, 1);
                notifications.error({
                    title: t('Project failed'),
                    description: `${folderName}: ${error?.message || error}`,
                    duration: 8000,
                });
            }
            this.renderAttachedFiles();
            this.loadConversations();
        })();

        this.closeAttachSheet();
    }

    async handleFileAttachment(file) {
        const mediaKind = this.mediaKindOfFile(file);
        const isMedia = mediaKind !== null;
        const mediaNoun = { image: 'an image', video: 'a video', audio: 'an audio file' }[mediaKind] || 'media';

        if (isMedia) {
            // Media goes through the mtmd path — only when the loaded
            // model's GGUF metadata confirms (or leaves open) support for
            // THIS modality AND the picker Vision toggle is on.
            const refusal = await this.mediaRefusalKind(mediaKind);
            if (refusal) {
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
                    this.showMediaRefusedMessage(mediaKind);
                    notifications.warning({
                        title: t('Multimodal not supported'),
                        description: `${file.name || 'This file'} is ${mediaNoun} — the current model does not support ${mediaKind} analysis.`,
                        duration: 6000,
                    });
                }
                return;
            }
        } else if (!this.isSupportedFileType(file)) {
            this.showUnsupportedFileMessage(file.name);
            notifications.warning({
                title: t('Unsupported file type'),
                description: `${file.name || 'This file'} cannot be attached. Supported: text, code, PDF, Office docs, spreadsheets, databases.`,
                duration: 6000,
            });
            return;
        }

        // Same file already pinned: attaching it twice would send the
        // image twice to the model for zero benefit. Case-insensitive —
        // Windows paths are case-insensitive.
        const normPath = (p) => String(p || '').toLowerCase();
        if (this.attachedFiles.some(f => normPath(f.path) === normPath(file.path))) {
            notifications.info({
                title: t('Already attached'),
                description: `${file.name || 'This file'} is already attached to this chat.`,
                duration: 3000,
            });
            return;
        }

        try {
            // Persisted attachments need a conversation id: dropping a file
            // on the welcome screen must create one first (same as folders).
            if (!this.currentConversationId) {
                await this.newConversation();
            }
            if (!this.currentConversationId) {
                notifications.error({
                    title: t('Attachment failed'),
                    description: t('Could not create a conversation for the attachment.'),
                    duration: 8000,
                });
                return;
            }

            // Optimistic chip: render instantly, persist in background and
            // patch the DB id once attachmentService.add resolves.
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
            this.renderAttachedFiles();

            (async () => {
                try {
                    const result = await attachmentService.add(this.currentConversationId, file.path);
                    console.log('Attachment added:', result);
                    const item = this.attachedFiles.find(f => f.id === localId);
                    if (item) {
                        item.id = result;
                        item.pending = false;
                    }
                } catch (error) {
                    console.error('Failed to add attachment:', error);
                    const idx = this.attachedFiles.findIndex(f => f.id === localId);
                    if (idx !== -1) this.attachedFiles.splice(idx, 1);
                    this.showAttachmentError(error.message);
                    notifications.error({
                        title: t('Attachment failed'),
                        description: `${file.name || 'file'}: ${error && error.message ? error.message : error}`,
                        duration: 8000,
                    });
                }
                this.renderAttachedFiles();
                this.loadAttachments();
                this.loadConversations();
            })();
        } catch (error) {
            console.error('Failed to add attachment:', error);
            this.showAttachmentError(error.message);
            notifications.error({
                title: t('Attachment failed'),
                description: `${file.name || 'file'}: ${error && error.message ? error.message : error}`,
                duration: 8000,
            });
        }
    }

    isImageFile(file) {
        const imageExtensions = ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tiff', 'tif', 'svg', 'ico'];
        const extension = (file.name || '').split('.').pop().toLowerCase();
        return imageExtensions.includes(extension);
    }

    isVideoFile(file) {
        const videoExtensions = ['mp4', 'mov', 'm4v', 'mkv', 'webm', 'avi', 'wmv', 'flv', 'mpg', 'mpeg', '3gp', '3g2', 'ts', 'mts', 'm2ts'];
        const extension = (file.name || '').split('.').pop().toLowerCase();
        return videoExtensions.includes(extension);
    }

    isAudioFile(file) {
        // Mirrors vision/audio.rs — miniaudio-decodable containers only.
        const audioExtensions = ['mp3', 'wav', 'flac', 'ogg', 'oga'];
        const extension = (file.name || '').split('.').pop().toLowerCase();
        return audioExtensions.includes(extension);
    }

    // 'image' | 'video' | 'audio' | null — the mtmd modality a file maps to.
    mediaKindOfFile(file) {
        if (this.isImageFile(file)) return 'image';
        if (this.isVideoFile(file)) return 'video';
        if (this.isAudioFile(file)) return 'audio';
        return null;
    }

    // Whether the loaded model's GGUF metadata confirms (or leaves open)
    // vision support — INDEPENDENT of the picker Vision toggle. Cached
    // per model name; 'Unknown' counts as capable because the backend
    // re-validates authoritatively at send time.
    async modelSupportsVision() {
        const model = this.currentModel || 'default';
        if (this._visionCapable && this._visionCapable.model === model) {
            return this._visionCapable.ok;
        }
        let ok = false;
        try {
            // File-based detection: /props would report Unsupported while
            // the server runs without --mmproj (Vision toggle off), which
            // is exactly the case this check must see through.
            const caps = await tauriClient.getModelVisionCapability();
            const status = caps?.status;
            ok = status === 'Supported' || status === 'Unknown';
            console.log('[VISION] file capabilities:', caps);
        } catch (e) {
            console.warn('[VISION] capability check failed:', e);
            ok = false;
        }
        this._visionCapable = { model, ok };
        return ok;
    }

    // Per-modality media capability of the loaded model, from the
    // backend's GGUF/mmproj detection (clip.has_*_encoder keys).
    // 'Supported' and 'Unknown' both count as capable — the backend
    // re-validates authoritatively at send time. Cached per model.
    async modelSupportsMedia(kind) {
        const model = this.currentModel || 'default';
        if (!this._mediaCaps || this._mediaCaps.model !== model) {
            let modalities = null;
            try {
                const caps = await tauriClient.getModelVisionCapability();
                modalities = caps?.modalities || null;
                console.log('[MEDIA] file capabilities:', caps);
            } catch (e) {
                console.warn('[MEDIA] capability check failed:', e);
            }
            this._mediaCaps = { model, modalities };
        }
        const m = this._mediaCaps.modalities;
        if (!m) {
            // Older backend without per-modality fields: image/video
            // fall back to the legacy vision verdict, audio is unknown.
            if (kind === 'audio') return false;
            return this.modelSupportsVision();
        }
        const s = m[kind];
        return s === 'Supported' || s === 'Unknown';
    }

    // Image attach gate: model must support vision AND the picker Vision
    // toggle must be on (otherwise the server spawns without --mmproj).
    async isVisionCapable() {
        if (!this.visionEnabled) return false;
        return this.modelSupportsVision();
    }

    // Re-enable the picker Vision toggle from a notification action.
    async enableVision() {
        this.visionEnabled = true;
        localStorage.setItem('visionEnabled', 'true');
        const toggle = document.getElementById('vision-mode-toggle-picker');
        if (toggle) toggle.checked = true;
        this._visionCapable = null;
        this._mediaCaps = null;
        try {
            await tauriClient.setVisionEnabled(true);
        } catch (error) {
            console.error('[VISION] Failed to enable vision:', error);
        }
    }

    // Vision refusal for an image attachment: returns 'disabled' when the
    // model supports vision but the toggle is off (recoverable), 'unsupported'
    // when the model itself cannot do vision, null when attach may proceed.
    async visionRefusalKind() {
        return this.mediaRefusalKind('image');
    }

    // Same gate per modality: 'image' | 'video' | 'audio'.
    async mediaRefusalKind(kind) {
        if (await this.modelSupportsMedia(kind)) {
            return this.visionEnabled ? null : 'disabled';
        }
        return 'unsupported';
    }

    // Some models emit reasoning as literal <think>…</think> markup inside
    // the content stream instead of the reasoning channel. Strip those
    // blocks from what is displayed; an unclosed trailing block means the
    // model is still thinking (caller shows the working indicator).
    _stripThinkMarkup(text) {
        if (!text || !text.includes('<')) return { visible: text || '', inThink: false };
        const re = /<\/?(?:think|thinking)\s*>/gi;
        let out = '';
        let last = 0;
        let inThink = false;
        let m;
        while ((m = re.exec(text)) !== null) {
            if (!inThink) out += text.slice(last, m.index);
            inThink = m[0][1] !== '/';
            last = re.lastIndex;
        }
        if (!inThink) out += text.slice(last);
        return { visible: out, inThink };
    }

    isSupportedFileType(file) {
        const supportedExtensions = [
            // Text
            'txt', 'md', 'markdown', 'csv', 'tsv', 'json', 'jsonl', 'xml', 'yaml', 'yml', 'toml', 'ini', 'cfg', 'log',
            // Code
            'ts', 'tsx', 'js', 'jsx', 'mjs', 'c', 'h', 'cpp', 'hpp', 'rs', 'py', 'java', 'go', 'rb', 'php', 'swift', 'kt', 'kts', 'sh', 'bash', 'ps1', 'sql', 'html', 'css', 'scss', 'vue', 'svelte',
            // Documents
            'pdf', 'docx', 'docm', 'dotx', 'pptx', 'ppsx', 'potx', 'xlsx', 'xlsm', 'xltx', 'xls', 'xlsb', 'epub', 'html', 'eml',
            // LibreOffice / OpenDocument
            'odt', 'ods', 'odp', 'odg',
            // Rich text / Apple iWork / databases
            'rtf', 'pages', 'numbers', 'key', 'sqlite', 'sqlite3', 'db', 'db3'
        ];
        const extension = file.name.split('.').pop().toLowerCase();
        return supportedExtensions.includes(extension);
    }

    showMediaRefusedMessage(kind) {
        const messagesContent = document.getElementById('messages-content');
        const messagesContainer = document.getElementById('messages-container');
        if (!messagesContent || !messagesContainer) return;
        const noun = { image: 'image', video: 'video', audio: 'audio' }[kind] || 'media';

        const errorMessage = document.createElement('div');
        errorMessage.className = 'error-message attachment-error';
        errorMessage.innerHTML = `
            <div class="error-icon">⚠️</div>
            <div class="error-text">${t('The current model does not support {kind} analysis.', { kind: noun })}</div>
            <div class="error-subtext">${t('Select a multimodal model (e.g. Qwen2.5-VL, Qwen3-Omni, Voxtral) to attach media files.')}</div>
        `;
        messagesContent.appendChild(errorMessage);
        this.scrollToBottom();
        
        setTimeout(() => {
            errorMessage.remove();
        }, 5000);
    }

    showUnsupportedFileMessage(fileName) {
        const messagesContent = document.getElementById('messages-content');
        const messagesContainer = document.getElementById('messages-container');
        if (!messagesContent || !messagesContainer) return;
        
        const errorMessage = document.createElement('div');
        errorMessage.className = 'error-message attachment-error';
        errorMessage.innerHTML = `
            <div class="error-icon">⚠️</div>
            <div class="error-text">${t('The file "{name}" is not supported.', { name: fileName })}</div>
            <div class="error-subtext">${t('Supported formats: PDF, TXT, MD, DOCX, JSON, TS, RS, PY...')}</div>
        `;
        messagesContent.appendChild(errorMessage);
        this.scrollToBottom();
        
        setTimeout(() => {
            errorMessage.remove();
        }, 5000);
    }

    showAttachmentError(error) {
        const messagesContent = document.getElementById('messages-content');
        const messagesContainer = document.getElementById('messages-container');
        if (!messagesContent || !messagesContainer) return;
        
        const errorMessage = document.createElement('div');
        errorMessage.className = 'error-message attachment-error';
        errorMessage.innerHTML = `
            <div class="error-icon">❌</div>
            <div class="error-text">${t('Error adding file')}</div>
            <div class="error-subtext">${error}</div>
        `;
        messagesContent.appendChild(errorMessage);
        this.scrollToBottom();
        
        setTimeout(() => {
            errorMessage.remove();
        }, 5000);
    }

    async loadAttachments() {
        if (!this.currentConversationId) return;

        try {
            const attachments = await attachmentService.list(this.currentConversationId);
            this.renderAttachments(attachments);
        } catch (error) {
            console.error('Failed to load attachments:', error);
        }
    }

    renderAttachments(attachments) {
        const attachmentsContainer = document.getElementById('attachments-container');
        if (!attachmentsContainer) return;

        attachmentsContainer.innerHTML = '';

        attachments.forEach(attachment => {
            const card = this.createAttachmentCard(attachment);
            attachmentsContainer.appendChild(card);
        });
    }

    createAttachmentCard(attachment) {
        const card = document.createElement('div');
        card.className = 'attachment-card';
        card.dataset.attachmentId = attachment.id;

        const icon = this.getFileIcon(attachment.extension);
        const size = this.formatFileSize(attachment.size_bytes);
        const status = this.getExtractionStatus(attachment.extraction_status);

        card.innerHTML = `
            <div class="attachment-icon">${icon}</div>
            <div class="attachment-info">
                <div class="attachment-name">${attachment.original_name}</div>
                <div class="attachment-meta">${attachment.mime_type || attachment.extension.toUpperCase()} · ${size}</div>
                <div class="attachment-status">${status}</div>
            </div>
            <button class="attachment-delete" title="${t('Delete')}">×</button>
        `;

        card.querySelector('.attachment-delete').addEventListener('click', () => {
            this.deleteAttachment(attachment.id);
        });

        return card;
    }

    getFileIcon(extension) {
        const iconMap = {
            'pdf': '📄',
            'docx': '📝',
            'xlsx': '📊',
            'pptx': '📽️',
            'txt': '📃',
            'md': '📝',
            'json': '🔧',
            'rs': '🦀',
            'py': '🐍',
            'js': '📜',
            'ts': '📘',
            'html': '🌐',
            'css': '🎨'
        };
        return iconMap[extension.toLowerCase()] || '📎';
    }

    formatFileSize(bytes) {
        if (bytes < 1024) return bytes + ' B';
        if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
        return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
    }

    getExtractionStatus(status) {
        const statusMap = {
            'pending': '⏳ ' + t('Analyzing...'),
            'processing': '⏳ ' + t('Analyzing...'),
            'ready': '✓ ' + t('Ready'),
            'error': '⚠️ ' + t('Analysis error'),
            'unsupported': '⚠️ ' + t('Not supported')
        };
        return statusMap[status] || status;
    }

    async deleteAttachment(attachmentId) {
        const ok = await this.showConfirmDialog({
            title: t('Delete file?'),
            message: t('Are you sure you want to delete this file?'),
            confirmLabel: t('Delete'),
        });
        if (!ok) return;

        try {
            await attachmentService.delete(attachmentId);
            this.loadAttachments();
        } catch (error) {
            console.error('Failed to delete attachment:', error);
            this.showAttachmentError(error.message);
        }
    }

    // Custom scrollbar
}

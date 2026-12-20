// AuralyneApp — Drag & drop and drop zone.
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
export class DndMethods {
    setupDragAndDrop() {
        const messagesContainer = document.getElementById('messages-container');

        // Tauri-native OS drag & drop: HTML5 dataTransfer.files carries no
        // real paths inside the webview, so Tauri intercepts OS drops and
        // emits window events with absolute path strings instead.
        if (window.__TAURI__?.event) {
            window.__TAURI__.event.listen('tauri://file-drop-hover', () => {
                this.showDropZone();
            });
            window.__TAURI__.event.listen('tauri://file-drop-cancelled', () => {
                this.hideDropZone();
            });
            window.__TAURI__.event.listen('tauri://file-drop', async (event) => {
                this.hideDropZone();
                const paths = Array.isArray(event.payload) ? event.payload : [];
                console.log('[DROP] Tauri file-drop paths:', paths);
                for (const p of paths) {
                    try {
                        await this.handleDroppedPath(String(p));
                    } catch (e) {
                        console.error('[DROP] Failed to handle dropped path:', p, e);
                    }
                }
            });
        }

        if (!messagesContainer) return;

        // Prevent default drag behaviors
        ['dragenter', 'dragover', 'dragleave', 'drop'].forEach(eventName => {
            messagesContainer.addEventListener(eventName, (e) => {
                e.preventDefault();
                e.stopPropagation();
            }, false);
        });

        // Only react to drags that actually carry files: selecting text and
        // moving the mouse fires dragenter/dragover with text types, which
        // must never open the drop zone.
        const dragHasFiles = (e) => {
            const types = e.dataTransfer ? Array.from(e.dataTransfer.types || []) : [];
            return types.includes('Files');
        };

        // Highlight drop zone when dragging files
        messagesContainer.addEventListener('dragenter', (e) => {
            if (!dragHasFiles(e)) return;
            messagesContainer.classList.add('drag-over');
            this.showDropZone();
        });

        messagesContainer.addEventListener('dragover', (e) => {
            if (dragHasFiles(e)) this.showDropZone();
        });

        messagesContainer.addEventListener('dragleave', (e) => {
            if (e.target === messagesContainer) {
                messagesContainer.classList.remove('drag-over');
                this.hideDropZone();
            }
        });

        // Safety net: a drag that ends anywhere (drop outside, Esc, mouse
        // released off-window) must never leave the overlay stuck open.
        document.addEventListener('dragend', () => {
            messagesContainer.classList.remove('drag-over');
            this.hideDropZone();
        });
        document.addEventListener('drop', (e) => {
            if (e.target !== messagesContainer) {
                messagesContainer.classList.remove('drag-over');
                this.hideDropZone();
            }
        });

        // Handle file drop
        messagesContainer.addEventListener('drop', (e) => {
            messagesContainer.classList.remove('drag-over');
            this.hideDropZone();
            
            const files = e.dataTransfer.files;
            if (files.length > 0) {
                this.handleDroppedFiles(files);
            }
        });
    }

    showDropZone() {
        let dropZone = document.getElementById('drop-zone');
        if (!dropZone) {
            dropZone = document.createElement('div');
            dropZone.id = 'drop-zone';
            dropZone.className = 'drop-zone';
            dropZone.innerHTML = `
                <svg class="drop-zone-frame" aria-hidden="true"></svg>
                <div class="drop-zone-content">
                    <img class="drop-zone-icon" src="${workspaceIcon}" alt="" width="56" height="56">
                    <div class="drop-zone-text">Drop your files or folders here</div>
                    <div class="drop-zone-subtext">Release to add files and folders to your workspace</div>
                </div>
            `;
            document.body.appendChild(dropZone);
            this._dropZoneResizeHandler = () => this.updateDropZoneFrame();
            window.addEventListener('resize', this._dropZoneResizeHandler);
        }
        this.updateDropZoneFrame();
        dropZone.style.display = 'flex';
    }

    // Premium dashed frame: individual rounded pill segments distributed
    // uniformly along a rounded-rect path (4 straight sides + 4 corner
    // arcs). Each segment gets an integer number of pills with equal
    // spacing, so every side is mirror-symmetric and corners stay clean.
    updateDropZoneFrame() {
        const dropZone = document.getElementById('drop-zone');
        const svg = dropZone && dropZone.querySelector('.drop-zone-frame');
        if (!svg || dropZone.style.display === 'none') return;

        const W = window.innerWidth;
        const H = window.innerHeight;
        const INSET = 24;
        const R = 28;          // corner radius
        const DASH = 24;       // pill length along the path
        const PITCH = 68;      // target center-to-center spacing
        const MIN_GAP = 8;

        svg.setAttribute('viewBox', `0 0 ${W} ${H}`);
        svg.replaceChildren();

        const NS = 'http://www.w3.org/2000/svg';
        const x0 = INSET, y0 = INSET, x1 = W - INSET, y1 = H - INSET;
        const straightW = x1 - x0 - 2 * R;
        const straightH = y1 - y0 - 2 * R;

        const addPill = (ax, ay, bx, by) => {
            const line = document.createElementNS(NS, 'line');
            line.setAttribute('x1', ax); line.setAttribute('y1', ay);
            line.setAttribute('x2', bx); line.setAttribute('y2', by);
            line.setAttribute('class', 'drop-zone-pill');
            svg.appendChild(line);
        };

        // Evenly spaced pill centers on a segment of length `len`.
        // Returns count; positions are (i + 0.5) * len / n -> symmetric.
        const pillCount = (len) => {
            let n = Math.max(1, Math.round(len / PITCH));
            while (n > 1 && len / n - DASH < MIN_GAP) n--;
            return n;
        };

        // Straight segment: from (sx, sy) along unit dir (dx, dy), length len.
        const pillsOnLine = (sx, sy, dx, dy, len) => {
            const n = pillCount(len);
            const pitch = len / n;
            for (let i = 0; i < n; i++) {
                const c = (i + 0.5) * pitch;
                const half = Math.min(DASH, pitch - MIN_GAP) / 2;
                addPill(
                    sx + dx * (c - half), sy + dy * (c - half),
                    sx + dx * (c + half), sy + dy * (c + half)
                );
            }
        };

        // Corner: one continuous quarter-arc path (no individual pills).
        const addCorner = (sx, sy, ex, ey) => {
            const path = document.createElementNS(NS, 'path');
            path.setAttribute('d', `M ${sx} ${sy} A ${R} ${R} 0 0 1 ${ex} ${ey}`);
            path.setAttribute('class', 'drop-zone-corner');
            svg.appendChild(path);
        };

        // Top side: left -> right
        pillsOnLine(x0 + R, y0, 1, 0, straightW);
        // Top-right corner
        addCorner(x1 - R, y0, x1, y0 + R);
        // Right side: top -> bottom
        pillsOnLine(x1, y0 + R, 0, 1, straightH);
        // Bottom-right corner
        addCorner(x1, y1 - R, x1 - R, y1);
        // Bottom side: right -> left
        pillsOnLine(x1 - R, y1, -1, 0, straightW);
        // Bottom-left corner
        addCorner(x0 + R, y1, x0, y1 - R);
        // Left side: bottom -> top
        pillsOnLine(x0, y1 - R, 0, -1, straightH);
        // Top-left corner
        addCorner(x0, y0 + R, x0 + R, y0);
    }

    hideDropZone() {
        const dropZone = document.getElementById('drop-zone');
        if (dropZone) {
            dropZone.style.display = 'none';
        }
    }

}

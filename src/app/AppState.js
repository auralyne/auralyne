// AppState - Centralized state management for Auralyne
export class AppState {
    constructor() {
        this.currentConversationId = null;
        this.currentModel = 'Fast';
        this.baseModel = 'Fast';
        this.intelligentSwitchEnabled = true;
        this.thinkingMode = false;
        this.messages = [];
        this.conversations = [];
        this.systemInfo = null;
        this.attachedFiles = [];
        this.isGenerating = false;
        this.sidebarCollapsed = false;
        
        // Thinking state
        this.thinkingState = 'IDLE';
        this.thinkingContent = '';
        this.userOpenedThinking = false;
        this.userInteractedWithScroll = false;
        this.userIsScrolling = false;
    }

    setConversationId(id) {
        this.currentConversationId = id;
    }

    setModel(model) {
        this.currentModel = model;
        this.baseModel = model;
    }

    setThinkingMode(enabled) {
        this.thinkingMode = enabled;
    }

    setGenerating(isGenerating) {
        this.isGenerating = isGenerating;
    }

    addMessage(message) {
        this.messages.push(message);
    }

    setMessages(messages) {
        this.messages = messages;
    }

    setConversations(conversations) {
        this.conversations = conversations;
    }

    setSystemInfo(systemInfo) {
        this.systemInfo = systemInfo;
    }

    setSidebarCollapsed(collapsed) {
        this.sidebarCollapsed = collapsed;
    }

    getState() {
        return {
            currentConversationId: this.currentConversationId,
            currentModel: this.currentModel,
            thinkingMode: this.thinkingMode,
            messages: this.messages,
            conversations: this.conversations,
            isGenerating: this.isGenerating,
            sidebarCollapsed: this.sidebarCollapsed
        };
    }
}

export const appState = new AppState();

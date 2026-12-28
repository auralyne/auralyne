// ConversationService - Manages conversation operations
import { tauriClient } from '../../backend/TauriClient.js';

export class ConversationService {
    async getAll() {
        console.log('[DEBUG] ConversationService.getAll called');
        const result = await tauriClient.getConversations();
        console.log('[DEBUG] ConversationService.getAll result:', result);
        console.log('[DEBUG] ConversationService.getAll result type:', typeof result);
        if (result && result.length > 0) {
            console.log('[DEBUG] First conversation keys:', Object.keys(result[0]));
            console.log('[DEBUG] First conversation sample:', result[0]);
        }
        return result;
    }

    async create(title, model) {
        console.log('[DEBUG] ConversationService.create called with title:', title, 'model:', model);
        const result = await tauriClient.createConversation(title, model);
        console.log('[DEBUG] ConversationService.create result:', result);
        console.log('[DEBUG] ConversationService.create result type:', typeof result);
        console.log('[DEBUG] ConversationService.create result keys:', result ? Object.keys(result) : 'null/undefined');
        return result;
    }

    async getById(conversationId) {
        return await tauriClient.getConversation(conversationId);
    }

    async delete(conversationId) {
        return await tauriClient.deleteConversation(conversationId);
    }

    async deleteAll() {
        return await tauriClient.deleteAllConversations();
    }

    async purgeOld(retentionDays, exceptId) {
        return await tauriClient.purgeOldConversations(retentionDays, exceptId);
    }

    async updateTitle(conversationId, title) {
        return await tauriClient.updateConversationTitle(conversationId, title);
    }

    async updateModel(conversationId, model) {
        return await tauriClient.updateConversationModel(conversationId, model);
    }

    async setPinned(conversationId, pinned) {
        return await tauriClient.setConversationPinned(conversationId, pinned);
    }

    async setToolsEnabled(conversationId, enabled) {
        return await tauriClient.setConversationToolsEnabled(conversationId, enabled);
    }

    async duplicate(conversationId, title) {
        return await tauriClient.duplicateConversation(conversationId, title);
    }

    async stats(conversationId) {
        return await tauriClient.getConversationStats(conversationId);
    }

    async generateTitle(conversationId) {
        return await tauriClient.generateConversationTitle(conversationId);
    }

    async search(query) {
        return await tauriClient.searchConversations(query);
    }
}

export const conversationService = new ConversationService();

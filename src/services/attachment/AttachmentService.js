// AttachmentService - Manages attachment operations
import { tauriClient } from '../../backend/TauriClient.js';

export class AttachmentService {
    async add(conversationId, filePath) {
        return await tauriClient.addAttachment(conversationId, filePath);
    }

    async list(conversationId) {
        return await tauriClient.listAttachments(conversationId);
    }

    async delete(attachmentId) {
        return await tauriClient.deleteAttachment(attachmentId);
    }

    async getFileInfo(filePath) {
        return await tauriClient.getFileInfo(filePath);
    }
}

export const attachmentService = new AttachmentService();

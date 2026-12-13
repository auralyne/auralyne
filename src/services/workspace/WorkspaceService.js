// WorkspaceService - Manages workspace (project) operations
import { tauriClient } from '../../backend/TauriClient.js';

export class WorkspaceService {
    async getAll(includeArchived = false) {
        return await tauriClient.getAllWorkspaces(includeArchived);
    }

    async getById(workspaceId) {
        return await tauriClient.getWorkspace(workspaceId);
    }

    async create(data) {
        return await tauriClient.createWorkspace(data);
    }

    async update(workspaceId, fields) {
        return await tauriClient.updateWorkspace(workspaceId, fields);
    }

    async archive(workspaceId, archived) {
        return await tauriClient.archiveWorkspace(workspaceId, archived);
    }

    async delete(workspaceId) {
        return await tauriClient.deleteWorkspace(workspaceId);
    }

    async createChat(workspaceId, title, model) {
        return await tauriClient.createWorkspaceChat(workspaceId, title, model);
    }

    async getChats(workspaceId) {
        return await tauriClient.getWorkspaceChats(workspaceId);
    }

    async getForConversation(conversationId) {
        return await tauriClient.getConversationWorkspace(conversationId);
    }

    async moveConversation(conversationId, workspaceId) {
        return await tauriClient.moveConversationToWorkspace(conversationId, workspaceId);
    }

    async updateInstructions(workspaceId, instructions) {
        return await tauriClient.updateWorkspaceInstructions(workspaceId, instructions);
    }

    async linkProject(workspaceId, projectId) {
        return await tauriClient.linkWorkspaceProject(workspaceId, projectId);
    }

    async unlinkProject(workspaceId, projectId) {
        return await tauriClient.unlinkWorkspaceProject(workspaceId, projectId);
    }

    async getProjects(workspaceId) {
        return await tauriClient.getWorkspaceProjects(workspaceId);
    }

    async getMemory(workspaceId, includeObsolete = false) {
        return await tauriClient.getWorkspaceMemory(workspaceId, includeObsolete);
    }

    async getMemoryProposals(workspaceId, pendingOnly = true) {
        return await tauriClient.getWorkspaceMemoryProposals(workspaceId, pendingOnly);
    }

    async resolveMemoryProposal(proposalId, approve) {
        return await tauriClient.resolveWorkspaceMemoryProposal(proposalId, approve);
    }

    async deleteMemory(memoryId) {
        return await tauriClient.deleteWorkspaceMemory(memoryId);
    }

    async setMemoryStatus(memoryId, status) {
        return await tauriClient.setWorkspaceMemoryStatus(memoryId, status);
    }

    async searchMessages(workspaceId, query, limit = 20) {
        return await tauriClient.searchWorkspaceMessages(workspaceId, query, limit);
    }

    async addFile(workspaceId, filePath) {
        return await tauriClient.addWorkspaceFile(workspaceId, filePath);
    }

    async getFiles(workspaceId) {
        return await tauriClient.getWorkspaceFiles(workspaceId);
    }

    async deleteFile(fileId) {
        return await tauriClient.deleteWorkspaceFile(fileId);
    }
}

export const workspaceService = new WorkspaceService();

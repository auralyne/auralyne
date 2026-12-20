// TauriClient — workspaces, memory, files.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const workspacesApi = {
async createWorkspace(data) {
    return await this.__TAURI__.invoke('create_workspace', {
        name: data.name,
        description: data.description ?? null,
        instructions: data.instructions ?? null,
        icon: data.icon ?? null,
        color: data.color ?? null,
    });
},

async getWorkspace(workspaceId) {
    return await this.__TAURI__.invoke('get_workspace', { workspaceId });
},

async getAllWorkspaces(includeArchived = false) {
    return await this.__TAURI__.invoke('get_all_workspaces', { includeArchived });
},

async updateWorkspace(workspaceId, fields) {
    return await this.__TAURI__.invoke('update_workspace', {
        workspaceId,
        name: fields.name ?? null,
        description: fields.description ?? null,
        instructions: fields.instructions ?? null,
        icon: fields.icon ?? null,
        color: fields.color ?? null,
        defaultModel: fields.default_model !== undefined ? fields.default_model : null,
    });
},

async archiveWorkspace(workspaceId, archived) {
    return await this.__TAURI__.invoke('archive_workspace', { workspaceId, archived });
},

async deleteWorkspace(workspaceId) {
    return await this.__TAURI__.invoke('delete_workspace', { workspaceId });
},

async createWorkspaceChat(workspaceId, title, model) {
    return await this.__TAURI__.invoke('create_workspace_chat', {
        workspaceId, title, model,
    });
},

async getWorkspaceChats(workspaceId) {
    return await this.__TAURI__.invoke('get_workspace_chats', { workspaceId });
},

async getConversationWorkspace(conversationId) {
    return await this.__TAURI__.invoke('get_conversation_workspace', { conversationId });
},

async moveConversationToWorkspace(conversationId, workspaceId) {
    return await this.__TAURI__.invoke('move_conversation_to_workspace', {
        conversationId, workspaceId,
    });
},

async updateWorkspaceInstructions(workspaceId, instructions) {
    return await this.__TAURI__.invoke('update_workspace_instructions', {
        workspaceId, instructions,
    });
},

async linkWorkspaceProject(workspaceId, projectId) {
    return await this.__TAURI__.invoke('link_workspace_project', { workspaceId, projectId });
},

async unlinkWorkspaceProject(workspaceId, projectId) {
    return await this.__TAURI__.invoke('unlink_workspace_project', { workspaceId, projectId });
},

async getWorkspaceProjects(workspaceId) {
    return await this.__TAURI__.invoke('get_workspace_projects', { workspaceId });
},

async getWorkspaceMemory(workspaceId, includeObsolete = false) {
    return await this.__TAURI__.invoke('get_workspace_memory', {
        workspaceId, includeObsolete,
    });
},

async getWorkspaceMemoryProposals(workspaceId, pendingOnly = true) {
    return await this.__TAURI__.invoke('get_workspace_memory_proposals', {
        workspaceId, pendingOnly,
    });
},

async resolveWorkspaceMemoryProposal(proposalId, approve) {
    return await this.__TAURI__.invoke('resolve_workspace_memory_proposal', {
        proposalId, approve,
    });
},

async deleteWorkspaceMemory(memoryId) {
    return await this.__TAURI__.invoke('delete_workspace_memory', { memoryId });
},

async setWorkspaceMemoryStatus(memoryId, status) {
    return await this.__TAURI__.invoke('set_workspace_memory_status', {
        memoryId, status,
    });
},

async searchWorkspaceMessages(workspaceId, query, limit = 20) {
    return await this.__TAURI__.invoke('search_workspace_messages', {
        workspaceId, query, limit,
    });
},

async addWorkspaceFile(workspaceId, filePath) {
    return await this.__TAURI__.invoke('add_workspace_file', {
        workspaceId, filePath,
    });
},

async getWorkspaceFiles(workspaceId) {
    return await this.__TAURI__.invoke('get_workspace_files', { workspaceId });
},

async deleteWorkspaceFile(fileId) {
    return await this.__TAURI__.invoke('delete_workspace_file', { fileId });
}
};

// TauriClient - Centralized Tauri API client
// All Tauri invoke calls should go through this client

class TauriClient {
    constructor() {
        this.__TAURI__ = window.__TAURI__;
        console.log('[TauriClient] Initialized, __TAURI__ available:', !!this.__TAURI__);
    }

    async invoke(commandName, args = {}) {
        if (!this.__TAURI__) {
            console.error('[TauriClient] __TAURI__ not available');
            throw new Error('Tauri API not available');
        }
        console.log('[TauriClient] Invoking:', commandName, 'with args:', args);
        return await this.__TAURI__.invoke(commandName, args);
    }

    // System
    async getSystemInfo() {
        return await this.__TAURI__.invoke('get_system_info');
    }

    async getSystemProfile() {
        return await this.__TAURI__.invoke('get_system_profile');
    }

    // Conversations
    async getConversations() {
        return await this.__TAURI__.invoke('get_conversations');
    }

    async createConversation(title, model) {
        return await this.__TAURI__.invoke('create_conversation', { title, model });
    }

    async getConversation(conversationId) {
        return await this.__TAURI__.invoke('get_conversation', { conversationId });
    }

    async deleteConversation(conversationId) {
        return await this.__TAURI__.invoke('delete_conversation', { conversationId });
    }

    async updateConversationTitle(conversationId, title) {
        return await this.__TAURI__.invoke('update_conversation_title', { conversationId, title });
    }

    async updateConversationModel(conversationId, model) {
        return await this.__TAURI__.invoke('update_conversation_model', { conversationId, model });
    }

    async deleteAllConversations() {
        return await this.__TAURI__.invoke('delete_all_conversations');
    }

    // Permission system: mode + command approvals + persistent grants
    async getPermissionMode() {
        return await this.__TAURI__.invoke('get_permission_mode');
    }

    async setPermissionMode(mode) {
        return await this.__TAURI__.invoke('set_permission_mode', { mode });
    }

    async submitApprovalResponse(requestId, approved, scope = 'once') {
        return await this.__TAURI__.invoke('submit_approval_response', {
            requestId, approved, scope
        });
    }

    async listCommandPermissions() {
        return await this.__TAURI__.invoke('list_command_permissions');
    }

    async revokeCommandPermission(id) {
        return await this.__TAURI__.invoke('revoke_command_permission', { id });
    }

    async submitAskUserAnswer(requestId, answer) {
        return await this.__TAURI__.invoke('submit_ask_user_answer', { requestId, answer });
    }

    async purgeOldConversations(retentionDays, exceptId) {
        return await this.__TAURI__.invoke('purge_old_conversations', { retentionDays, exceptId });
    }

    async generateConversationTitle(conversationId) {
        return await this.__TAURI__.invoke('generate_conversation_title', { conversationId });
    }

    async searchConversations(query) {
        return await this.__TAURI__.invoke('search_conversations', { query });
    }

    // Workspaces
    async createWorkspace(data) {
        return await this.__TAURI__.invoke('create_workspace', {
            name: data.name,
            description: data.description ?? null,
            instructions: data.instructions ?? null,
            icon: data.icon ?? null,
            color: data.color ?? null,
        });
    }

    async getWorkspace(workspaceId) {
        return await this.__TAURI__.invoke('get_workspace', { workspaceId });
    }

    async getAllWorkspaces(includeArchived = false) {
        return await this.__TAURI__.invoke('get_all_workspaces', { includeArchived });
    }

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
    }

    async archiveWorkspace(workspaceId, archived) {
        return await this.__TAURI__.invoke('archive_workspace', { workspaceId, archived });
    }

    async deleteWorkspace(workspaceId) {
        return await this.__TAURI__.invoke('delete_workspace', { workspaceId });
    }

    async createWorkspaceChat(workspaceId, title, model) {
        return await this.__TAURI__.invoke('create_workspace_chat', {
            workspaceId, title, model,
        });
    }

    async getWorkspaceChats(workspaceId) {
        return await this.__TAURI__.invoke('get_workspace_chats', { workspaceId });
    }

    async getConversationWorkspace(conversationId) {
        return await this.__TAURI__.invoke('get_conversation_workspace', { conversationId });
    }

    async moveConversationToWorkspace(conversationId, workspaceId) {
        return await this.__TAURI__.invoke('move_conversation_to_workspace', {
            conversationId, workspaceId,
        });
    }

    async updateWorkspaceInstructions(workspaceId, instructions) {
        return await this.__TAURI__.invoke('update_workspace_instructions', {
            workspaceId, instructions,
        });
    }

    async linkWorkspaceProject(workspaceId, projectId) {
        return await this.__TAURI__.invoke('link_workspace_project', { workspaceId, projectId });
    }

    async unlinkWorkspaceProject(workspaceId, projectId) {
        return await this.__TAURI__.invoke('unlink_workspace_project', { workspaceId, projectId });
    }

    async getWorkspaceProjects(workspaceId) {
        return await this.__TAURI__.invoke('get_workspace_projects', { workspaceId });
    }

    async getWorkspaceMemory(workspaceId, includeObsolete = false) {
        return await this.__TAURI__.invoke('get_workspace_memory', {
            workspaceId, includeObsolete,
        });
    }

    async getWorkspaceMemoryProposals(workspaceId, pendingOnly = true) {
        return await this.__TAURI__.invoke('get_workspace_memory_proposals', {
            workspaceId, pendingOnly,
        });
    }

    async resolveWorkspaceMemoryProposal(proposalId, approve) {
        return await this.__TAURI__.invoke('resolve_workspace_memory_proposal', {
            proposalId, approve,
        });
    }

    async deleteWorkspaceMemory(memoryId) {
        return await this.__TAURI__.invoke('delete_workspace_memory', { memoryId });
    }

    async setWorkspaceMemoryStatus(memoryId, status) {
        return await this.__TAURI__.invoke('set_workspace_memory_status', {
            memoryId, status,
        });
    }

    async searchWorkspaceMessages(workspaceId, query, limit = 20) {
        return await this.__TAURI__.invoke('search_workspace_messages', {
            workspaceId, query, limit,
        });
    }

    async addWorkspaceFile(workspaceId, filePath) {
        return await this.__TAURI__.invoke('add_workspace_file', {
            workspaceId, filePath,
        });
    }

    async getWorkspaceFiles(workspaceId) {
        return await this.__TAURI__.invoke('get_workspace_files', { workspaceId });
    }

    async deleteWorkspaceFile(fileId) {
        return await this.__TAURI__.invoke('delete_workspace_file', { fileId });
    }

    // Messages
    async getMessages(conversationId) {
        return await this.__TAURI__.invoke('get_messages', { conversationId });
    }

    async sendMessage(conversationId, content, model, maxTokens, temperature, topP, thinkingMode = false, attachments = null, operationMode = 'ask', pasteIds = null) {
        return await this.__TAURI__.invoke('send_message', {
            conversationId,
            content,
            model,
            maxTokens,
            temperature,
            topP,
            thinkingMode,
            attachments,
            operationMode,
            pasteIds
        });
    }

    // Paste Vault
    async savePaste(conversationId, content) {
        return await this.__TAURI__.invoke('save_paste', { conversationId, content });
    }

    async listPastes(conversationId) {
        return await this.__TAURI__.invoke('list_pastes', { conversationId });
    }

    async getPaste(pasteId, conversationId) {
        return await this.__TAURI__.invoke('get_paste', { pasteId, conversationId });
    }

    async readPasteContent(pasteId, conversationId, lineStart = null, lineEnd = null) {
        return await this.__TAURI__.invoke('read_paste_content', {
            pasteId, conversationId, lineStart, lineEnd
        });
    }

    async deletePaste(pasteId, conversationId) {
        return await this.__TAURI__.invoke('delete_paste', { pasteId, conversationId });
    }

    async restorePaste(pasteId) {
        return await this.__TAURI__.invoke('restore_paste', { pasteId });
    }

    async assignPastes(conversationId, pasteIds) {
        return await this.__TAURI__.invoke('assign_pastes', { conversationId, pasteIds });
    }

    async cleanupPastes() {
        return await this.__TAURI__.invoke('cleanup_pastes');
    }

    async regenerateMessage(conversationId, thinkingMode = false, operationMode = 'ask') {
        return await this.__TAURI__.invoke('regenerate_message', {
            conversationId,
            thinkingMode,
            operationMode
        });
    }

    async saveAssistantMessage(conversationId, content) {
        return await this.__TAURI__.invoke('save_assistant_message', {
            conversationId,
            content
        });
    }

    async setThinkingMode(enabled) {
        return await this.__TAURI__.invoke('set_thinking_mode', { enabled });
    }

    async setThinkingEffort(effort) {
        return await this.__TAURI__.invoke('set_thinking_effort', { effort });
    }

    // Models
    async discoverModels() {
        return await this.__TAURI__.invoke('discover_models');
    }

    async getModelCapabilities() {
        return await this.__TAURI__.invoke('get_model_capabilities');
    }

    async getModelVisionCapability() {
        return await this.__TAURI__.invoke('get_model_vision_capability');
    }

    async getHardwareReport() {
        return await this.__TAURI__.invoke('get_hardware_report');
    }

    async selectModel(modelId, provider) {
        return await this.__TAURI__.invoke('select_model', { modelName: modelId, provider });
    }

    async switchModel(modelName, autoFit) {
        return await this.__TAURI__.invoke('switch_model', { modelName, autoFit: autoFit ?? null });
    }

    async checkModelFit(modelName) {
        return await this.__TAURI__.invoke('check_model_fit', { modelName });
    }

    async getCurrentModel() {
        return await this.__TAURI__.invoke('get_current_model');
    }

    async getCurrentInfo() {
        return await this.__TAURI__.invoke('get_current_info');
    }

    async checkLlamaHealth() {
        return await this.__TAURI__.invoke('check_llama_health');
    }

    // BYOK providers (cloud API engines)
    async listProviderPresets() {
        return await this.__TAURI__.invoke('list_provider_presets');
    }

    async listApiProviders() {
        return await this.__TAURI__.invoke('list_api_providers');
    }

    async addApiProvider({ name, presetSlug, protocol, baseUrl, apiKey }) {
        return await this.__TAURI__.invoke('add_api_provider', {
            name: name ?? '',
            presetSlug: presetSlug ?? null,
            protocol: protocol ?? null,
            baseUrl: baseUrl ?? null,
            apiKey: apiKey ?? null,
        });
    }

    async updateApiProvider(id, { name, baseUrl, apiKey } = {}) {
        return await this.__TAURI__.invoke('update_api_provider', {
            id,
            name: name ?? null,
            baseUrl: baseUrl ?? null,
            apiKey: apiKey ?? null,
        });
    }

    async setApiProviderEnabled(id, enabled) {
        return await this.__TAURI__.invoke('set_api_provider_enabled', { id, enabled });
    }

    async deleteApiProvider(id) {
        return await this.__TAURI__.invoke('delete_api_provider', { id });
    }

    async testApiProvider(id) {
        return await this.__TAURI__.invoke('test_api_provider', { id });
    }

    async refreshProviderModels(id) {
        return await this.__TAURI__.invoke('refresh_provider_models', { id });
    }

    async listApiModels(providerId) {
        return await this.__TAURI__.invoke('list_api_models', { providerId: providerId ?? null });
    }

    async getEngineStatus() {
        return await this.__TAURI__.invoke('get_engine_status');
    }

    async checkEngineHealth() {
        return await this.__TAURI__.invoke('check_engine_health');
    }

    async selectApiModel(providerId, modelId) {
        return await this.__TAURI__.invoke('select_api_model', { providerId, modelId });
    }

    async selectLocalModel(modelName, autoFit) {
        return await this.__TAURI__.invoke('select_local_model', { modelName, autoFit: autoFit ?? null });
    }

    async downloadModel(modelId) {
        console.log('[TauriClient] Calling downloadModel for:', modelId);
        return await this.__TAURI__.invoke('download_model', { modelId });
    }

    async deleteModel(modelId) {
        console.log('[TauriClient] Calling deleteModel for:', modelId);
        return await this.__TAURI__.invoke('delete_model', { modelId });
    }

    async renameModel(oldName, newName) {
        console.log('[TauriClient] Calling renameModel:', oldName, '->', newName);
        return await this.__TAURI__.invoke('rename_model', { oldName, newName });
    }

    async deleteAllModels() {
        console.log('[TauriClient] Calling deleteAllModels');
        return await this.__TAURI__.invoke('delete_all_models');
    }

    async factoryReset() {
        console.log('[TauriClient] Calling factoryReset');
        return await this.__TAURI__.invoke('factory_reset');
    }

    async cancelGeneration() {
        console.log('[TauriClient] Calling cancelGeneration');
        return await this.__TAURI__.invoke('cancel_generation');
    }

    async cancelModelDownload(modelId) {
        console.log('[TauriClient] Calling cancelModelDownload for:', modelId);
        return await this.__TAURI__.invoke('cancel_model_download', { modelId });
    }

    async getModelDownloadStatus(modelId) {
        console.log('[TauriClient] Calling getModelDownloadStatus for:', modelId);
        return await this.__TAURI__.invoke('get_model_download_status', { modelId });
    }

    async getMarketplaceCatalog() {
        console.log('[TauriClient] Calling getMarketplaceCatalog');
        return await this.__TAURI__.invoke('get_marketplace_catalog');
    }

    async getFileSize(filePath) {
        console.log('[TauriClient] Calling getFileSize for:', filePath);
        return await this.__TAURI__.invoke('get_file_size', { filePath });
    }

    // Attachments
    async addAttachment(conversationId, filePath) {
        return await this.__TAURI__.invoke('add_attachment', {
            conversationId,
            filePath
        });
    }

    async listAttachments(conversationId) {
        return await this.__TAURI__.invoke('list_attachments', { conversationId });
    }

    async deleteAttachment(attachmentId) {
        return await this.__TAURI__.invoke('delete_attachment', { attachmentId });
    }

    async getFileInfo(filePath) {
        return await this.__TAURI__.invoke('get_file_info', { filePath });
    }

    async getImageDataUrl(filePath) {
        return await this.__TAURI__.invoke('get_image_data_url', { filePath });
    }

    async pickExportPath(defaultName) {
        return await this.__TAURI__.invoke('pick_export_path', { defaultName });
    }

    async pickImportPath() {
        return await this.__TAURI__.invoke('pick_import_path');
    }

    async exportConversation(conversationId, format, path) {
        return await this.__TAURI__.invoke('export_conversation', { conversationId, format, path });
    }

    async exportWorkspace(workspaceId, format, path) {
        return await this.__TAURI__.invoke('export_workspace', { workspaceId, format, path });
    }

    async importConversation(path) {
        return await this.__TAURI__.invoke('import_conversation', { path });
    }

    async importWorkspace(path) {
        return await this.__TAURI__.invoke('import_workspace', { path });
    }

    async openFileDialog() {
        console.log('[TauriClient] Calling openFileDialog');
        return await this.__TAURI__.invoke('open_file_dialog');
    }

    async openFolderDialog() {
        console.log('[TauriClient] Calling openFolderDialog');
        return await this.__TAURI__.invoke('open_folder_dialog');
    }

    async openProjectDialog() {
        console.log('[TauriClient] Calling openProjectDialog');
        return await this.__TAURI__.invoke('open_project_dialog');
    }

    async pathMetadata(path) {
        console.log('[TauriClient] Calling pathMetadata for:', path);
        return await this.__TAURI__.invoke('path_metadata', { path });
    }

    async createProject(rootPath, conversationId) {
        console.log('[TauriClient] Calling createProject with path:', rootPath, 'conversationId:', conversationId);
        return await this.__TAURI__.invoke('create_project', { rootPath, conversationId });
    }

    async getActiveProject() {
        console.log('[TauriClient] Calling getActiveProject');
        return await this.__TAURI__.invoke('get_active_project');
    }

    async getAllProjects() {
        console.log('[TauriClient] Calling getAllProjects');
        return await this.__TAURI__.invoke('get_all_projects');
    }

    async getConversationProjects(conversationId) {
        console.log('[TauriClient] Calling getConversationProjects for:', conversationId);
        return await this.__TAURI__.invoke('get_conversation_projects', { conversationId });
    }

    async setActiveProject(projectId, conversationId = null) {
        console.log('[TauriClient] Calling setActiveProject with id:', projectId, 'conversationId:', conversationId);
        return await this.__TAURI__.invoke('set_active_project', { projectId, conversationId });
    }

    async closeProject(projectId) {
        console.log('[TauriClient] Calling closeProject with id:', projectId);
        return await this.__TAURI__.invoke('close_project', { projectId });
    }

    async detachProjectFromConversation(conversationId, projectId) {
        console.log('[TauriClient] Detaching project', projectId, 'from conversation', conversationId);
        return await this.__TAURI__.invoke('detach_project_from_conversation', { conversationId, projectId });
    }

    async deleteProject(projectId) {
        console.log('[TauriClient] Calling deleteProject with id:', projectId);
        return await this.__TAURI__.invoke('delete_project', { projectId });
    }

    async scanProject(projectId) {
        console.log('[TauriClient] Calling scanProject with id:', projectId);
        return await this.__TAURI__.invoke('scan_project', { projectId });
    }

    async getProjectInfo(projectId) {
        console.log('[TauriClient] Calling getProjectInfo with id:', projectId);
        return await this.__TAURI__.invoke('get_project_info', { projectId });
    }

    async listFiles(projectId, pathFilter, extensionFilter) {
        console.log('[TauriClient] Calling listFiles');
        return await this.__TAURI__.invoke('list_files', {
            projectId,
            pathFilter,
            extensionFilter
        });
    }

    async readFile(projectId, relativePath, lineStart, lineEnd) {
        console.log('[TauriClient] Calling readFile');
        return await this.__TAURI__.invoke('read_file', {
            projectId,
            relativePath,
            lineStart,
            lineEnd
        });
    }

    async writeFile(projectId, relativePath, content) {
        console.log('[TauriClient] Calling writeFile');
        return await this.__TAURI__.invoke('write_file', {
            projectId,
            relativePath,
            content
        });
    }

    async editFile(projectId, relativePath, oldText, newText) {
        console.log('[TauriClient] Calling editFile');
        return await this.__TAURI__.invoke('edit_file', {
            projectId,
            relativePath,
            oldText,
            newText
        });
    }

    async runCommand(projectId, command, workingDirectory, timeout) {
        console.log('[TauriClient] Calling runCommand');
        return await this.__TAURI__.invoke('run_command', {
            projectId,
            command,
            workingDirectory,
            timeout
        });
    }

    async searchInFiles(projectId, query, pathFilter, extensionFilter) {
        console.log('[TauriClient] Calling searchInFiles');
        return await this.__TAURI__.invoke('search_in_files', {
            projectId,
            query,
            pathFilter,
            extensionFilter
        });
    }

    async createDirectory(projectId, relativePath) {
        console.log('[TauriClient] Calling createDirectory');
        return await this.__TAURI__.invoke('create_directory', {
            projectId,
            relativePath
        });
    }

    async searchText(projectId, query, caseSensitive) {
        console.log('[TauriClient] Calling searchText');
        return await this.__TAURI__.invoke('search_text', {
            projectId,
            query,
            caseSensitive
        });
    }

    // MCP
    async addMcpConnector({ id, name, description, config }) {
        return await this.__TAURI__.invoke('add_mcp_connector', {
            id, name, description, config
        });
    }

    async removeMcpConnector(id) {
        return await this.__TAURI__.invoke('remove_mcp_connector', { id });
    }

    async setMcpConnectorEnabled(id, enabled) {
        return await this.__TAURI__.invoke('set_mcp_connector_enabled', { id, enabled });
    }

    async getMcpConnectors() {
        return await this.__TAURI__.invoke('get_mcp_connectors');
    }

    async mcpConnectorsStatus() {
        return await this.__TAURI__.invoke('mcp_connectors_status');
    }

    async mcpConnectorNeedsAuth(id) {
        return await this.__TAURI__.invoke('mcp_connector_needs_auth', { id });
    }

    async mcpConnectorHasOAuth(id) {
        return await this.__TAURI__.invoke('mcp_connector_has_oauth', { id });
    }

    async authorizeMcpOAuth(id) {
        return await this.__TAURI__.invoke('authorize_mcp_oauth', { id });
    }

    async mcpConnectorConnect(id) {
        return await this.__TAURI__.invoke('mcp_connector_connect', { id });
    }

    async revokeMcpOAuth(id) {
        return await this.__TAURI__.invoke('revoke_mcp_oauth', { id });
    }

    // Tool groups (Tools sheet)
    async getToolGroups() {
        return await this.__TAURI__.invoke('get_tool_groups');
    }

    async setToolGroupEnabled(group, enabled) {
        return await this.__TAURI__.invoke('set_tool_group_enabled', { group, enabled });
    }

    // Token management
    async storeToken(token) {
        return await this.__TAURI__.invoke('store_token', { token });
    }

    async retrieveToken() {
        return await this.__TAURI__.invoke('retrieve_token');
    }

    async deleteToken() {
        return await this.__TAURI__.invoke('delete_token');
    }

    // Settings
    async getUserSettings() {
        console.log('[TauriClient] Calling getUserSettings');
        return await this.__TAURI__.invoke('get_user_settings');
    }

    async updateUserSettings(settings) {
        console.log('[TauriClient] Calling updateUserSettings with:', settings);
        return await this.__TAURI__.invoke('update_user_settings', { settings });
    }

    async setVisionEnabled(enabled) {
        return await this.__TAURI__.invoke('set_vision_enabled', { enabled });
    }

    async setMtpEnabled(enabled) {
        return await this.__TAURI__.invoke('set_mtp_enabled', { enabled });
    }

    async getModelSettings(modelName) {
        console.log('[TauriClient] Calling getModelSettings for:', modelName);
        return await this.__TAURI__.invoke('get_model_settings', { modelName });
    }

    async saveModelSettings(settings) {
        console.log('[TauriClient] Calling saveModelSettings with:', settings);
        return await this.__TAURI__.invoke('save_model_settings', { settings });
    }

    async getAllModelSettings() {
        console.log('[TauriClient] Calling getAllModelSettings');
        return await this.__TAURI__.invoke('get_all_model_settings');
    }

    async deleteModelSettings(modelName) {
        console.log('[TauriClient] Calling deleteModelSettings for:', modelName);
        return await this.__TAURI__.invoke('delete_model_settings', { modelName });
    }

    async resetModelSettings(modelName) {
        console.log('[TauriClient] Calling resetModelSettings for:', modelName);
        return await this.__TAURI__.invoke('reset_model_settings', { modelName });
    }

    async applyModelSettings(modelName) {
        console.log('[TauriClient] Calling applyModelSettings for:', modelName);
        return await this.__TAURI__.invoke('apply_model_settings', { modelName });
    }

    async getModelInferenceStats() {
        console.log('[TauriClient] Calling getModelInferenceStats');
        return await this.__TAURI__.invoke('get_model_inference_stats');
    }

    async getInferenceProfiles() {
        console.log('[TauriClient] Calling getInferenceProfiles');
        return await this.__TAURI__.invoke('get_inference_profiles');
    }

    // Tool calls
    async registerTool(tool) {
        console.log('[TauriClient] Calling registerTool for:', tool.name);
        return await this.__TAURI__.invoke('register_tool', { tool });
    }

    async getRegisteredTools() {
        console.log('[TauriClient] Calling getRegisteredTools');
        return await this.__TAURI__.invoke('get_registered_tools');
    }

    async getToolCallsForMessage(messageId) {
        console.log('[TauriClient] Calling getToolCallsForMessage for:', messageId);
        return await this.__TAURI__.invoke('get_tool_calls_for_message', { messageId });
    }

    async getToolCallsForConversation(conversationId) {
        console.log('[TauriClient] Calling getToolCallsForConversation for:', conversationId);
        return await this.__TAURI__.invoke('get_tool_calls_for_conversation', { conversationId });
    }

    // Web tools
    async openExternalUrl(url) {
        console.log('[TauriClient] Opening external URL:', url);
        return await this.__TAURI__.shell.open(url);
    }

    async readWebpageSection(documentId, sectionId) {
        console.log('[TauriClient] Calling readWebpageSection for:', documentId, sectionId);
        return await this.__TAURI__.invoke('read_webpage_section', {
            documentId,
            sectionId,
        });
    }

    // File safety: operation history, diffs, undo, trash
    async listFileOperations(projectId = null, conversationId = null, limit = 200) {
        return await this.__TAURI__.invoke('list_file_operations', {
            projectId, conversationId, limit,
        });
    }

    async getFileOperationDiff(opId) {
        return await this.__TAURI__.invoke('get_file_operation_diff', { opId });
    }

    async undoFileOperation(opId) {
        return await this.__TAURI__.invoke('undo_file_operation', { opId });
    }

    async listTrashItems() {
        return await this.__TAURI__.invoke('list_trash_items');
    }

    async restoreTrashItem(opId) {
        return await this.__TAURI__.invoke('restore_trash_item', { opId });
    }

    async purgeTrashItem(opId) {
        return await this.__TAURI__.invoke('purge_trash_item', { opId });
    }

    // ---- Marketplace ----
    async mpHardware() {
        return await this.__TAURI__.invoke('mp_hardware');
    }

    async mpCatalogStatus() {
        return await this.__TAURI__.invoke('mp_catalog_status');
    }

    async mpSyncCatalog() {
        return await this.__TAURI__.invoke('mp_sync_catalog');
    }

    async mpListCatalog() {
        return await this.__TAURI__.invoke('mp_list_catalog');
    }

    async mpDiscover() {
        return await this.__TAURI__.invoke('mp_discover');
    }

    async mpCategories() {
        return await this.__TAURI__.invoke('mp_categories');
    }

    async mpMedia(reference) {
        return await this.__TAURI__.invoke('mp_media', { reference });
    }

    async mpCategoryModels(category) {
        return await this.__TAURI__.invoke('mp_category_models', { category });
    }

    async mpModelDetail(modelId) {
        return await this.__TAURI__.invoke('mp_model_detail', { modelId });
    }

    async mpHfSearch(query, filters = null, sort = null, limit = null) {
        return await this.__TAURI__.invoke('mp_hf_search', { query, filters, sort, limit });
    }

    async mpHfRepo(repoId) {
        return await this.__TAURI__.invoke('mp_hf_repo', { repoId });
    }

    async mpFavoritesList() {
        return await this.__TAURI__.invoke('mp_favorites_list');
    }

    async mpFavoriteAdd(favorite) {
        return await this.__TAURI__.invoke('mp_favorite_add', { favorite });
    }

    async mpFavoriteRemove(id) {
        return await this.__TAURI__.invoke('mp_favorite_remove', { id });
    }

    async mpDownloadModel(request) {
        return await this.__TAURI__.invoke('mp_download_model', { req: request });
    }

    async mpDownloadsList() {
        return await this.__TAURI__.invoke('mp_downloads_list');
    }

    async mpDownloadCancel(downloadId) {
        return await this.__TAURI__.invoke('mp_download_cancel', { downloadId });
    }

    async mpHfTokenSet(token) {
        return await this.__TAURI__.invoke('mp_hf_token_set', { token });
    }

    async mpHfTokenStatus() {
        return await this.__TAURI__.invoke('mp_hf_token_status');
    }

    async mpGgufProbe(path) {
        return await this.__TAURI__.invoke('mp_gguf_probe', { path });
    }

    async mpGgufImport(path, customName = null) {
        return await this.__TAURI__.invoke('mp_gguf_import', { path, customName });
    }

    async mpMmprojImport(path, model) {
        return await this.__TAURI__.invoke('mp_mmproj_import', { path, model });
    }

    // GPU Manager
    async gpuListDevices() {
        return await this.__TAURI__.invoke('gpu_list_devices');
    }

    async gpuGetStats() {
        return await this.__TAURI__.invoke('gpu_get_stats');
    }

    async gpuRuntimeDevices() {
        return await this.__TAURI__.invoke('gpu_runtime_devices');
    }

    async gpuValidatePlacement(placement, modelName = null) {
        return await this.__TAURI__.invoke('gpu_validate_placement', { placement, modelName });
    }

    async gpuAutoPlace(modelName) {
        return await this.__TAURI__.invoke('gpu_auto_place', { modelName });
    }

    async gpuGetModelPlacement(modelName) {
        return await this.__TAURI__.invoke('gpu_get_model_placement', { modelName });
    }

    async gpuSetModelPlacement(modelName, placement, profileId = null) {
        return await this.__TAURI__.invoke('gpu_set_model_placement', { modelName, placement, profileId });
    }

    async gpuDeleteModelPlacement(modelName) {
        return await this.__TAURI__.invoke('gpu_delete_model_placement', { modelName });
    }

    async gpuListProfiles() {
        return await this.__TAURI__.invoke('gpu_list_profiles');
    }

    async gpuSaveProfile(profile) {
        return await this.__TAURI__.invoke('gpu_save_profile', { profile });
    }

    async gpuDeleteProfile(id) {
        return await this.__TAURI__.invoke('gpu_delete_profile', { id });
    }

    async gpuApplyProfileToModel(modelName, profileId) {
        return await this.__TAURI__.invoke('gpu_apply_profile_to_model', { modelName, profileId });
    }

    async gpuGetCurrentAllocation() {
        return await this.__TAURI__.invoke('gpu_get_current_allocation');
    }

    // ---- Skills ----
    async skillsList() {
        return await this.__TAURI__.invoke('skills_list');
    }

    async skillsDetail(skillId) {
        return await this.__TAURI__.invoke('skills_detail', { skillId });
    }

    async skillsReadFile(skillId, path) {
        return await this.__TAURI__.invoke('skills_read_file', { skillId, path });
    }

    async skillsWriteFile(skillId, path, content) {
        return await this.__TAURI__.invoke('skills_write_file', { skillId, path, content });
    }

    async skillsDeleteFile(skillId, path) {
        return await this.__TAURI__.invoke('skills_delete_file', { skillId, path });
    }

    async skillsCreate(skillId, content) {
        return await this.__TAURI__.invoke('skills_create', { skillId, content });
    }

    async skillsUpdate(skillId, content) {
        return await this.__TAURI__.invoke('skills_update', { skillId, content });
    }

    async skillsDelete(skillId) {
        return await this.__TAURI__.invoke('skills_delete', { skillId });
    }

    async skillsSetEnabled(skillId, enabled) {
        return await this.__TAURI__.invoke('skills_set_enabled', { skillId, enabled });
    }

    async skillsExport(skillId) {
        return await this.__TAURI__.invoke('skills_export', { skillId });
    }

    async skillsReveal(skillId) {
        return await this.__TAURI__.invoke('skills_reveal', { skillId });
    }

    async skillsImportPreviewZip(path) {
        return await this.__TAURI__.invoke('skills_import_preview_zip', { path });
    }

    async skillsImportPreviewFolder(path) {
        return await this.__TAURI__.invoke('skills_import_preview_folder', { path });
    }

    async skillsImportPreviewMd(path) {
        return await this.__TAURI__.invoke('skills_import_preview_md', { path });
    }

    async skillsInstall(token, overwrite) {
        return await this.__TAURI__.invoke('skills_install', { token, overwrite });
    }

    async skillsDiscard(token) {
        return await this.__TAURI__.invoke('skills_discard', { token });
    }

    async skillsListActive(conversationId) {
        return await this.__TAURI__.invoke('skills_list_active', { conversationId });
    }

    async skillsActivate(conversationId, skillId) {
        return await this.__TAURI__.invoke('skills_activate', { conversationId, skillId });
    }

    async skillsDeactivate(conversationId, skillId) {
        return await this.__TAURI__.invoke('skills_deactivate', { conversationId, skillId });
    }

    async skillsRescan() {
        return await this.__TAURI__.invoke('skills_rescan');
    }

    async skillsPickFiles() {
        return await this.__TAURI__.invoke('skills_pick_files');
    }

    async skillsPickFolder() {
        return await this.__TAURI__.invoke('skills_pick_folder');
    }

    // ---- Skills remote catalog (skills-* GitHub releases) ----
    async skillsCatalogStatus() {
        return await this.__TAURI__.invoke('skills_catalog_status');
    }

    async skillsCatalogSync() {
        return await this.__TAURI__.invoke('skills_catalog_sync');
    }

    async skillsCatalogList() {
        return await this.__TAURI__.invoke('skills_catalog_list');
    }

    async skillsCatalogMedia(reference) {
        return await this.__TAURI__.invoke('skills_catalog_media', { reference });
    }

    async skillsCatalogInstall(id, overwrite) {
        return await this.__TAURI__.invoke('skills_catalog_install', { id, overwrite });
    }

    // ---- Release & Update Manager registry ----
    async updatesComponentsList(kind) {
        return await this.__TAURI__.invoke('updates_components_list', { kind: kind || null });
    }

    async updatesHistory(limit) {
        return await this.__TAURI__.invoke('updates_history', { limit: limit || null });
    }

    // ----- Plugins (marketplace: tools / packs / catalog) -----

    async pluginsToolsList() {
        return await this.__TAURI__.invoke('plugins_tools_list');
    }

    async pluginsToolSetEnabled(id, enabled) {
        return await this.__TAURI__.invoke('plugins_tool_set_enabled', { id, enabled });
    }

    async pluginsToolDelete(id) {
        return await this.__TAURI__.invoke('plugins_tool_delete', { id });
    }

    async pluginsToolPreview(path) {
        return await this.__TAURI__.invoke('plugins_tool_preview', { path });
    }

    async pluginsToolInstall(token, overwrite) {
        return await this.__TAURI__.invoke('plugins_tool_install', { token, overwrite });
    }

    async pluginsToolDiscard(token) {
        return await this.__TAURI__.invoke('plugins_tool_discard', { token });
    }

    async pluginsPackList() {
        return await this.__TAURI__.invoke('plugins_pack_list');
    }

    async pluginsPackPreview(path) {
        return await this.__TAURI__.invoke('plugins_pack_preview', { path });
    }

    async pluginsPackInstall(token, overwrite) {
        return await this.__TAURI__.invoke('plugins_pack_install', { token, overwrite });
    }

    async pluginsPackDelete(id) {
        return await this.__TAURI__.invoke('plugins_pack_delete', { id });
    }

    async pluginsCatalogList() {
        return await this.__TAURI__.invoke('plugins_catalog_list');
    }

    async pluginsCatalogInstall(id) {
        return await this.__TAURI__.invoke('plugins_catalog_install', { id });
    }

    async pluginsPickFiles() {
        return await this.__TAURI__.invoke('plugins_pick_files');
    }

    async pluginsPickFolder() {
        return await this.__TAURI__.invoke('plugins_pick_folder');
    }

    // ----- llama.cpp runtime manager -----

    async runtimeGetStatus() {
        return await this.__TAURI__.invoke('runtime_get_status');
    }

    async runtimeCheckNow() {
        return await this.__TAURI__.invoke('runtime_check_now');
    }

    async runtimeEffectivePath() {
        return await this.__TAURI__.invoke('runtime_effective_path');
    }

    async runtimeCancelUpdate() {
        return await this.__TAURI__.invoke('runtime_cancel_update');
    }

    async runtimeActivateNow() {
        return await this.__TAURI__.invoke('runtime_activate_now');
    }
}

// Export singleton instance
const tauriClient = new TauriClient();
export default tauriClient;
export { tauriClient };

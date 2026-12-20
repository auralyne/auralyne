// TauriClient — attachments, dialogs, import/export, projects, file safety.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const filesApi = {
// Attachments
async addAttachment(conversationId, filePath) {
    return await this.__TAURI__.invoke('add_attachment', {
        conversationId,
        filePath
    });
},

async listAttachments(conversationId) {
    return await this.__TAURI__.invoke('list_attachments', { conversationId });
},

async deleteAttachment(attachmentId) {
    return await this.__TAURI__.invoke('delete_attachment', { attachmentId });
},

async getFileInfo(filePath) {
    return await this.__TAURI__.invoke('get_file_info', { filePath });
},

async getImageDataUrl(filePath) {
    return await this.__TAURI__.invoke('get_image_data_url', { filePath });
},

async pickExportPath(defaultName) {
    return await this.__TAURI__.invoke('pick_export_path', { defaultName });
},

async pickImportPath() {
    return await this.__TAURI__.invoke('pick_import_path');
},

async exportConversation(conversationId, format, path) {
    return await this.__TAURI__.invoke('export_conversation', { conversationId, format, path });
},

async exportWorkspace(workspaceId, format, path) {
    return await this.__TAURI__.invoke('export_workspace', { workspaceId, format, path });
},

async importConversation(path) {
    return await this.__TAURI__.invoke('import_conversation', { path });
},

async importWorkspace(path) {
    return await this.__TAURI__.invoke('import_workspace', { path });
},

async openFileDialog() {
    console.log('[TauriClient] Calling openFileDialog');
    return await this.__TAURI__.invoke('open_file_dialog');
},

async openFolderDialog() {
    console.log('[TauriClient] Calling openFolderDialog');
    return await this.__TAURI__.invoke('open_folder_dialog');
},

async openProjectDialog() {
    console.log('[TauriClient] Calling openProjectDialog');
    return await this.__TAURI__.invoke('open_project_dialog');
},

async pathMetadata(path) {
    console.log('[TauriClient] Calling pathMetadata for:', path);
    return await this.__TAURI__.invoke('path_metadata', { path });
},

async createProject(rootPath, conversationId) {
    console.log('[TauriClient] Calling createProject with path:', rootPath, 'conversationId:', conversationId);
    return await this.__TAURI__.invoke('create_project', { rootPath, conversationId });
},

async getActiveProject() {
    console.log('[TauriClient] Calling getActiveProject');
    return await this.__TAURI__.invoke('get_active_project');
},

async getAllProjects() {
    console.log('[TauriClient] Calling getAllProjects');
    return await this.__TAURI__.invoke('get_all_projects');
},

async getConversationProjects(conversationId) {
    console.log('[TauriClient] Calling getConversationProjects for:', conversationId);
    return await this.__TAURI__.invoke('get_conversation_projects', { conversationId });
},

async setActiveProject(projectId, conversationId = null) {
    console.log('[TauriClient] Calling setActiveProject with id:', projectId, 'conversationId:', conversationId);
    return await this.__TAURI__.invoke('set_active_project', { projectId, conversationId });
},

async closeProject(projectId) {
    console.log('[TauriClient] Calling closeProject with id:', projectId);
    return await this.__TAURI__.invoke('close_project', { projectId });
},

async detachProjectFromConversation(conversationId, projectId) {
    console.log('[TauriClient] Detaching project', projectId, 'from conversation', conversationId);
    return await this.__TAURI__.invoke('detach_project_from_conversation', { conversationId, projectId });
},

async deleteProject(projectId) {
    console.log('[TauriClient] Calling deleteProject with id:', projectId);
    return await this.__TAURI__.invoke('delete_project', { projectId });
},

async scanProject(projectId) {
    console.log('[TauriClient] Calling scanProject with id:', projectId);
    return await this.__TAURI__.invoke('scan_project', { projectId });
},

async getProjectInfo(projectId) {
    console.log('[TauriClient] Calling getProjectInfo with id:', projectId);
    return await this.__TAURI__.invoke('get_project_info', { projectId });
},

async listFiles(projectId, pathFilter, extensionFilter) {
    console.log('[TauriClient] Calling listFiles');
    return await this.__TAURI__.invoke('list_files', {
        projectId,
        pathFilter,
        extensionFilter
    });
},

async readFile(projectId, relativePath, lineStart, lineEnd) {
    console.log('[TauriClient] Calling readFile');
    return await this.__TAURI__.invoke('read_file', {
        projectId,
        relativePath,
        lineStart,
        lineEnd
    });
},

async writeFile(projectId, relativePath, content) {
    console.log('[TauriClient] Calling writeFile');
    return await this.__TAURI__.invoke('write_file', {
        projectId,
        relativePath,
        content
    });
},

async editFile(projectId, relativePath, oldText, newText) {
    console.log('[TauriClient] Calling editFile');
    return await this.__TAURI__.invoke('edit_file', {
        projectId,
        relativePath,
        oldText,
        newText
    });
},

async runCommand(projectId, command, workingDirectory, timeout) {
    console.log('[TauriClient] Calling runCommand');
    return await this.__TAURI__.invoke('run_command', {
        projectId,
        command,
        workingDirectory,
        timeout
    });
},

async searchInFiles(projectId, query, pathFilter, extensionFilter) {
    console.log('[TauriClient] Calling searchInFiles');
    return await this.__TAURI__.invoke('search_in_files', {
        projectId,
        query,
        pathFilter,
        extensionFilter
    });
},

async createDirectory(projectId, relativePath) {
    console.log('[TauriClient] Calling createDirectory');
    return await this.__TAURI__.invoke('create_directory', {
        projectId,
        relativePath
    });
},

async searchText(projectId, query, caseSensitive) {
    console.log('[TauriClient] Calling searchText');
    return await this.__TAURI__.invoke('search_text', {
        projectId,
        query,
        caseSensitive
    });
},


// File safety: operation history, diffs, undo, trash
async listFileOperations(projectId = null, conversationId = null, limit = 200) {
    return await this.__TAURI__.invoke('list_file_operations', {
        projectId, conversationId, limit,
    });
},

async getFileOperationDiff(opId) {
    return await this.__TAURI__.invoke('get_file_operation_diff', { opId });
},

async undoFileOperation(opId) {
    return await this.__TAURI__.invoke('undo_file_operation', { opId });
},

async listTrashItems() {
    return await this.__TAURI__.invoke('list_trash_items');
},

async restoreTrashItem(opId) {
    return await this.__TAURI__.invoke('restore_trash_item', { opId });
},

async purgeTrashItem(opId) {
    return await this.__TAURI__.invoke('purge_trash_item', { opId });
}
};

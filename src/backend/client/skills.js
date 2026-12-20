// TauriClient — skills platform and remote catalog.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const skillsApi = {
// ---- Skills ----
async skillsList() {
    return await this.__TAURI__.invoke('skills_list');
},

async skillsDetail(skillId) {
    return await this.__TAURI__.invoke('skills_detail', { skillId });
},

async skillsReadFile(skillId, path) {
    return await this.__TAURI__.invoke('skills_read_file', { skillId, path });
},

async skillsWriteFile(skillId, path, content) {
    return await this.__TAURI__.invoke('skills_write_file', { skillId, path, content });
},

async skillsDeleteFile(skillId, path) {
    return await this.__TAURI__.invoke('skills_delete_file', { skillId, path });
},

async skillsCreate(skillId, content) {
    return await this.__TAURI__.invoke('skills_create', { skillId, content });
},

async skillsUpdate(skillId, content) {
    return await this.__TAURI__.invoke('skills_update', { skillId, content });
},

async skillsDelete(skillId) {
    return await this.__TAURI__.invoke('skills_delete', { skillId });
},

async skillsSetEnabled(skillId, enabled) {
    return await this.__TAURI__.invoke('skills_set_enabled', { skillId, enabled });
},

async skillsExport(skillId) {
    return await this.__TAURI__.invoke('skills_export', { skillId });
},

async skillsReveal(skillId) {
    return await this.__TAURI__.invoke('skills_reveal', { skillId });
},

async skillsImportPreviewZip(path) {
    return await this.__TAURI__.invoke('skills_import_preview_zip', { path });
},

async skillsImportPreviewFolder(path) {
    return await this.__TAURI__.invoke('skills_import_preview_folder', { path });
},

async skillsImportPreviewMd(path) {
    return await this.__TAURI__.invoke('skills_import_preview_md', { path });
},

async skillsInstall(token, overwrite) {
    return await this.__TAURI__.invoke('skills_install', { token, overwrite });
},

async skillsDiscard(token) {
    return await this.__TAURI__.invoke('skills_discard', { token });
},

async skillsListActive(conversationId) {
    return await this.__TAURI__.invoke('skills_list_active', { conversationId });
},

async skillsActivate(conversationId, skillId) {
    return await this.__TAURI__.invoke('skills_activate', { conversationId, skillId });
},

async skillsDeactivate(conversationId, skillId) {
    return await this.__TAURI__.invoke('skills_deactivate', { conversationId, skillId });
},

async skillsRescan() {
    return await this.__TAURI__.invoke('skills_rescan');
},

async skillsPickFiles() {
    return await this.__TAURI__.invoke('skills_pick_files');
},

async skillsPickFolder() {
    return await this.__TAURI__.invoke('skills_pick_folder');
},

// ---- Skills remote catalog (skills-* GitHub releases) ----
async skillsCatalogStatus() {
    return await this.__TAURI__.invoke('skills_catalog_status');
},

async skillsCatalogSync() {
    return await this.__TAURI__.invoke('skills_catalog_sync');
},

async skillsCatalogList() {
    return await this.__TAURI__.invoke('skills_catalog_list');
},

async skillsCatalogMedia(reference) {
    return await this.__TAURI__.invoke('skills_catalog_media', { reference });
},

async skillsCatalogInstall(id, overwrite) {
    return await this.__TAURI__.invoke('skills_catalog_install', { id, overwrite });
}
};

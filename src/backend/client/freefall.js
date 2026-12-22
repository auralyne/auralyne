// Auralyne Auralyne Flow — desktop agent extension commands.

export const freefallApi = {
async freefallStatus() {
    return await this.__TAURI__.invoke('freefall_status');
},

async freefallCheckRuntime() {
    return await this.__TAURI__.invoke('freefall_check_runtime');
},

async freefallStart(task) {
    return await this.__TAURI__.invoke('freefall_start', { task: task || null });
},

async freefallSubmitTask(task) {
    return await this.__TAURI__.invoke('freefall_submit_task', { task });
},

async freefallStop() {
    return await this.__TAURI__.invoke('freefall_stop');
},

async freefallConfirm(approved) {
    return await this.__TAURI__.invoke('freefall_confirm', { approved });
},

async freefallOpenOverlay() {
    return await this.__TAURI__.invoke('freefall_open_overlay');
},

async freefallHideOverlay() {
    return await this.__TAURI__.invoke('freefall_hide_overlay');
},

async pluginsExtensionUninstall(id) {
    return await this.__TAURI__.invoke('plugins_extension_uninstall', { id });
},
};

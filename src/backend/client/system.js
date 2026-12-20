// TauriClient — system info.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const systemApi = {
// System
async getSystemInfo() {
    return await this.__TAURI__.invoke('get_system_info');
},

async getSystemProfile() {
    return await this.__TAURI__.invoke('get_system_profile');
}
};

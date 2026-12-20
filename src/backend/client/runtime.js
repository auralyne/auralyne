// TauriClient — llama.cpp runtime manager.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const runtimeApi = {
// ----- llama.cpp runtime manager -----

async runtimeGetStatus() {
    return await this.__TAURI__.invoke('runtime_get_status');
},

async runtimeCheckNow() {
    return await this.__TAURI__.invoke('runtime_check_now');
},

async runtimeEffectivePath() {
    return await this.__TAURI__.invoke('runtime_effective_path');
},

async runtimeCancelUpdate() {
    return await this.__TAURI__.invoke('runtime_cancel_update');
},

async runtimeActivateNow() {
    return await this.__TAURI__.invoke('runtime_activate_now');
}
};

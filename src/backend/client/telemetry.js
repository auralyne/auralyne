// TauriClient — anonymous opt-in telemetry consent.
// Methods are mixed into TauriClient.prototype; `this` is the client instance.

export const telemetryApi = {
async getTelemetryConsent() {
    return await this.__TAURI__.invoke('get_telemetry_consent');
},

async setTelemetryConsent(categories) {
    return await this.__TAURI__.invoke('set_telemetry_consent', { categories });
}
};

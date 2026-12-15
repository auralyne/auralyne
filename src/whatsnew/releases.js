// What's New release notes, keyed by app version (no leading "v").
// A popup is shown once per version after an update installs — versions
// without an entry here never trigger it ("only when it's useful").
//
// Each release: { title?, pages: [{ title, body, image? }] }
//   body  : string (\n for line breaks) or array of paragraphs
//   image : imported asset URL or remote URL — rendered inside the page
import gpuFixImg from '../assets/whatsnew/gpu-manager.png';

export const WHATSNEW_RELEASES = {
    '0.1.44': {
        pages: [
            {
                title: 'A safer Settings page',
                body: [
                    'A new Danger zone at the bottom of Settings gathers every irreversible action — reset the whole app, delete all chats, all models, all MCP connections or all workspaces. Each one asks for confirmation and warns that it cannot be undone.',
                    'Models can now be renamed and deleted directly from their settings page, and the save footer stays visible while you scroll.',
                ],
            },
            {
                title: 'GPU Manager, fixed',
                body: [
                    'The GPU cards no longer overflow their neighbors, software rasterizers (Microsoft Basic Render Driver) and virtual "CPU" adapters are filtered out of the detected devices list.',
                    'Cards and badges are now readable in light theme too.',
                ],
                image: gpuFixImg,
            },
            {
                title: 'Inference finally uses your GPU',
                body: [
                    'A freshly downloaded llama.cpp runtime (e.g. the Vulkan build matching your GPU) is now activated immediately instead of waiting for the next app restart — no more silent CPU-only inference session.',
                    'If a model was already running on the old runtime, the server restarts once on the new backend automatically.',
                ],
            },
            {
                title: 'Smoother everywhere',
                body: [
                    'Marketplace model pages no longer flash when switching between Overview, Quantizations, Compatibility and Files.',
                    'The "llama.cpp unreachable" popup no longer appears when the idle watchdog intentionally unloads the model.',
                    'This popup itself: multi-page release notes with screenshots, a Skip button and a "never show again" option.',
                ],
            },
        ],
    },
    '0.1.43': {
        pages: [
            {
                title: 'Update installer hardening',
                body: [
                    'Downloaded installers are now checksum-verified before install, partial downloads can no longer mix releases, and the update window stays open until the installation actually finishes.',
                ],
            },
        ],
    },
};

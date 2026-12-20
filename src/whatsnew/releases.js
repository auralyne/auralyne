// What's New release notes, keyed by app version (no leading "v").
// A popup is shown once per version after an update installs — versions
// without an entry here never trigger it ("only when it's useful").
//
// Each release: { title?, pages: [{ title, body, image? }] }
//   body  : string (\n for line breaks) or array of paragraphs
//   image : imported asset URL or remote URL — rendered inside the page
import gpuFixImg from '../assets/whatsnew/gpu-manager.png';

export const WHATSNEW_RELEASES = {
    '0.1.61': {
        pages: [
            {
                title: 'Works offline',
                body: [
                    'Auralyne now detects your internet connection at startup. When you are offline, every internet-dependent surface — web search, webpage reading, remote MCP connectors — is hidden instead of failing mid-conversation, and everything comes back on its own the moment you reconnect.',
                    'Local models, files, skills and project tools keep working exactly the same with or without a connection.',
                ],
            },
            {
                title: 'Muse Glimmer 1.5, and faster answers',
                body: [
                    'The catalog adds Muse Glimmer 1.5 30B plus a fresh batch of Mistral releases, with up-to-date compatibility info for each.',
                    'Models that ship a draft companion (the new dflash speculative-decoding files) now download it automatically alongside the main model. Auralyne launches llama.cpp with the right flags, so you get faster token generation for free — and the VRAM fit check already accounts for the extra file before you download.',
                ],
            },
            {
                title: 'Task plans capture everything',
                body: [
                    'When the assistant plans a task, the plan block is now the single place where you watch it work. Tool calls made before the plan was written appear in a new "Other operations" section, and calls that run after the last step still lands inside the plan instead of scattering across the chat.',
                    'Each operation stays clickable: arguments, results, diffs and timings open right where the work happened.',
                ],
            },
            {
                title: 'Fixes',
                body: [
                    'Tool calls no longer leak into the message stream while a task plan is active — the plan block is the only activity surface, live and after reload.',
                    'Scrolling in the chat no longer snaps back or locks when the tools panel is open.',
                    'Model compatibility estimates now include companion files (vision projector, draft model), so "will it fit?" answers are accurate.',
                ],
            },
        ],
    },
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

// What's New release notes, keyed by app version (no leading "v").
// A popup is shown once per version after an update installs — versions
// without an entry here never trigger it ("only when it's useful").
//
// Each release: { title?, pages: [{ title, body, image? }] }
//   body  : string (\n for line breaks) or array of paragraphs
//   image : imported asset URL or remote URL — rendered inside the page
import gpuFixImg from '../assets/whatsnew/gpu-manager.png';
import ffComposeImg from '../assets/whatsnew/ff-compose.png';
import ffRunningImg from '../assets/whatsnew/ff-running.png';
import ffCompactImg from '../assets/whatsnew/ff-compact.png';

export const WHATSNEW_RELEASES = {
    '0.2.0': {
        title: 'Auralyne 0.2.0',
        pages: [
            {
                title: 'A desktop agent that lives in your chat',
                body: [
                    'Auralyne Flow turns your assistant into a pair of hands: describe a task in plain language and it watches the screen, plans the steps and acts with real mouse and keyboard input — fully local, MIT licensed, with you in control the whole time.',
                    'It sees its own work: fresh screenshots whenever it needs them, a pointer that glides to its targets like a real hand, and full task history you can replay.',
                ],
                image: ffRunningImg,
            },
            {
                title: 'Local AI, zero friction',
                body: [
                    'Auralyne picks the right model for your GPU and RAM, downloads the matching llama.cpp runtime automatically, and manages conversation compaction so long chats never lose context. Reasoning levels and vision support are detected the moment you select a model.',
                    'No subscription, no account, no telemetry. Your chats and files stay on your machine — connect Gmail, Drive or Calendar only if you want to, with encrypted, revocable tokens.',
                ],
                image: ffCompactImg,
            },
        ],
    },
    '0.1.69': {
        pages: [
            {
                title: 'Auralyne Flow lives inside your chat',
                body: [
                    'Start a Flow task from any conversation and it already knows what you were talking about — the recent messages travel with the task as context, and everything Flow does streams back into that same chat as it happens. No more jumping between windows to see what it accomplished.',
                    'Tasks also remember each other: follow-ups like "that window" or "do it again" work, because Flow keeps a running history of what it did — commands included — for the last hour.',
                ],
                image: ffComposeImg,
            },
            {
                title: 'It sees its own work',
                body: [
                    'Flow can now grab a fresh screenshot whenever it wants — before planning a tricky step or right after acting — instead of working from stale frames. Tune how often it looks in Settings → Auralyne Flow: every 1 to 10 actions, plus JPEG quality Low/Medium/High to balance detail vs. speed.',
                    'And the pointer finally moves like a real hand: the cursor glides to its target and settles before clicking, so you can actually follow what it is doing.',
                ],
                image: ffRunningImg,
            },
            {
                title: 'Instant answers, fewer false alarms',
                body: [
                    'Picking a model now shows its reasoning levels immediately — no more waiting for the model to finish loading first. Auralyne Flow also checks vision support up front: if the selected model cannot see images, it tells you instantly instead of failing minutes into the task.',
                    'Toggling Vision no longer restart-loops the engine, and Flow patiently waits out long model loads instead of erroring out after a few seconds.',
                ],
                image: ffCompactImg,
            },
        ],
    },
    '0.1.68': {
        pages: [
            {
                title: 'Auralyne Flow — your desktop agent, built in',
                body: [
                    'Auralyne Flow drives your whole screen: it watches, plans and acts with real mouse and keyboard input while you keep the final say. Describe a task in plain language — "organize my downloads", "fill out this form" — and it opens apps, fills forms and browses the web for you.',
                    'It comes with Auralyne: no install step, no Marketplace detour — it is already there on first launch. It runs on the model you already use, local or API, and stays alive between tasks so you can just type the next instruction.',
                ],
                image: ffComposeImg,
            },
            {
                title: 'Small touches, solid feel',
                body: [
                    'The input box grows with what you type — multi-line instructions expand the window instead of clipping, with a styled scrollbar.',
                    'The Start button wears your accent color, and errors finally show up: if something goes wrong, the message appears right under the button instead of silently doing nothing.',
                ],
            },
        ],
    },
    '0.1.67': {
        pages: [
            {
                title: 'Auralyne Flow: a desktop agent, built in',
                body: [
                    'Auralyne Flow is a new extension that drives your whole screen — it watches, plans and acts with real mouse and keyboard input while you keep the final say. Describe a task in plain language and it opens apps, fills forms, organizes files and browses the web for you.',
                    'It runs on the model you already use: fully local with llama.cpp, or any connected API provider. The session stays alive after each task — just type the next instruction in the chat bar and it keeps going.',
                ],
                image: ffComposeImg,
            },
            {
                title: 'Multi-monitor and per-task history',
                body: [
                    'Auralyne Flow now sees every display at once: all monitors are composited into a single frame, so the agent can work across screens with pixel-accurate clicks — no more blind spots on the second monitor.',
                    'Each task gets its own reply in your chat history with a collapsible action log, so multi-step sessions read like a real conversation instead of one merged recap.',
                ],
            },
            {
                title: 'An overlay that gets out of the way',
                body: [
                    'The new overlay shows one thing at a time: what the agent is doing right now, in plain language — "Opened the Start menu", "Typed …" — instead of raw command lines. Technical events live in a collapsed Activity log.',
                    'When a task finishes, the window shrinks to a slim bar in the corner and expands again the moment work resumes. Click the bar to bring it back.',
                    'Screen-capture consent is only asked when your content actually leaves the machine — local models skip it entirely, and remote providers ask once.',
                ],
                image: ffRunningImg,
            },
            {
                title: 'Under the hood',
                body: [
                    'Reasoning models no longer stall Auralyne Flow: empty reasoning-only replies are retried as feedback instead of killing the task, and thinking can be disabled per session.',
                    'Fixed a corrupted search index that could disable message search after an unclean shutdown — the database now repairs itself.',
                ],
                image: ffCompactImg,
            },
        ],
    },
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

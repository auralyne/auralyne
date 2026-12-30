// AppBackground - Shared pixel atmosphere (welcome-screen identity).
// Renders the pixel sky, aurora bands, grid floor and pixel bits using
// the same assets and CSS classes as the main chat background, so
// overlay pages share the home look.
// Purely decorative: pointer-events are disabled by the .app-background CSS.
import { mountWildlife } from '../../decor/PixelWildlife.js';

const MOTES = [
    { left: '14%', top: '76%', duration: '15s', delay: '-3s' },
    { left: '26%', top: '86%', duration: '18s', delay: '-8s' },
    { left: '38%', top: '70%', duration: '13s', delay: '-5s' },
    { left: '50%', top: '80%', duration: '16s', delay: '-1s' },
    { left: '62%', top: '62%', duration: '12s', delay: '-9s' },
    { left: '74%', top: '84%', duration: '14s', delay: '-4s' },
    { left: '86%', top: '68%', duration: '13s', delay: '-6s' },
    { left: '92%', top: '50%', duration: '17s', delay: '-11s' },
    { left: '8%',  top: '52%', duration: '19s', delay: '-13s' },
    { left: '58%', top: '46%', duration: '15s', delay: '-14s' },
];

export function createAppBackground() {
    const root = document.createElement('div');
    root.className = 'app-background';
    root.setAttribute('aria-hidden', 'true');

    root.innerHTML = `
        <div class="scene-backdrop"></div>
        <div class="pixel-band pixel-band--a"></div>
        <div class="pixel-band pixel-band--b"></div>
        <div class="pixel-band pixel-band--c"></div>
        <div class="pixel-floor"></div>
        <div class="mote-field">
            ${MOTES.map(m => `<span class="mote" style="left:${m.left}; top:${m.top}; width:3px; height:3px; animation-duration:${m.duration}; animation-delay:${m.delay};"></span>`).join('')}
        </div>
        <div class="ambient-glow"></div>
        <div class="app-background-veil"></div>`;

    // Ambient pixel fauna clone: same engine as the chat layer. Appended
    // last so it paints above the opaque ambient field (z-1, earlier in
    // DOM order) but under the veil (z-2). The engine self-pauses while
    // the host page is hidden.
    mountWildlife(root);

    return root;
}

// Mounts the shared background inside a positioned container (once).
// Returns the created element, or the existing one if already mounted.
// The wildlife engine is a single shared instance whose canvases get
// adopted by whichever .app-background mounted last — so an existing
// clone must re-adopt them on every call, or the animals stay parked
// inside a hidden page's background.
export function mountAppBackground(container, selector = '.app-background') {
    if (!container) return null;
    let bg = container.querySelector(selector);
    if (!bg) {
        bg = createAppBackground();
        container.prepend(bg);
    } else {
        mountWildlife(bg);
    }
    return bg;
}

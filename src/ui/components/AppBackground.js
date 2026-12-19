// AppBackground - Shared pixel atmosphere (welcome-screen identity).
// Renders the pixel sky, aurora bands, grid floor, pixel bits and the
// sprite scene using the same assets and CSS classes as the main chat
// background, so overlay pages share the home look.
// Purely decorative: pointer-events are disabled by the .app-background CSS.
import pxInvader from '../../assets/pixel/invader.svg';
import pxSpark from '../../assets/pixel/spark.svg';
import pxPlus from '../../assets/pixel/plus.svg';
import pxDiamond from '../../assets/pixel/diamond.svg';
import pxBolt from '../../assets/pixel/bolt.svg';
import pxArrow from '../../assets/pixel/arrow.svg';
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

// Same sprite composition as the main .leaf-scene in index.html: identical
// classes so positions, entrance and sway animations and --leaf-scale sizing apply.
const LEAF_SCENE = `
    <img class="botanical-img botanical-main-left px-hero" src="${pxInvader}" alt="" draggable="false">
    <img class="botanical-img px-gem-main" src="${pxDiamond}" alt="" draggable="false">
    <img class="botanical-img px-gem-sm" src="${pxDiamond}" alt="" draggable="false">
    <img class="botanical-img px-bolt-tr" src="${pxBolt}" alt="" draggable="false">
    <img class="botanical-img px-arrow-r" src="${pxArrow}" alt="" draggable="false">
    <img class="botanical-img px-plus-1" src="${pxPlus}" alt="" draggable="false">
    <img class="botanical-img px-plus-2" src="${pxPlus}" alt="" draggable="false">
    <img class="botanical-img px-spark-1" src="${pxSpark}" alt="" draggable="false">
    <img class="botanical-img px-spark-2" src="${pxSpark}" alt="" draggable="false">
    <img class="botanical-img px-spark-3" src="${pxSpark}" alt="" draggable="false">
    <img class="botanical-img px-spark-4" src="${pxSpark}" alt="" draggable="false">`;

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
        <div class="app-background-veil"></div>
        <div class="app-leaf-scene">${LEAF_SCENE}</div>`;

    // Ambient pixel fauna clone: same engine as the chat layer. Appended
    // last so it paints above the opaque ambient field (z-1, earlier in
    // DOM order) but under the veil (z-2) and the leaf-scene sprites (z-3).
    // The engine self-pauses while the host page is hidden.
    mountWildlife(root);

    // Pick up the current sprite scale so clones match the main scene before
    // the next resize/setupLeafScale pass.
    const refScene = document.querySelector('.leaf-scene');
    const scale = refScene && getComputedStyle(refScene).getPropertyValue('--leaf-scale');
    const leafScene = root.querySelector('.app-leaf-scene');
    if (scale && leafScene) {
        leafScene.style.setProperty('--leaf-scale', scale.trim());
    }

    return root;
}

// Mounts the shared background inside a positioned container (once).
// Returns the created element, or the existing one if already mounted.
export function mountAppBackground(container, selector = '.app-background') {
    if (!container) return null;
    const existing = container.querySelector(selector);
    if (existing) return existing;
    const bg = createAppBackground();
    container.prepend(bg);
    return bg;
}

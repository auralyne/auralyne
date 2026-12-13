// AppBackground - Shared botanical atmosphere (welcome-screen identity).
// Renders the conservatory backdrop, sage mist, light motes, the ambient
// glow field and the fern leaf scene using the same assets and CSS classes
// as the main chat background, so overlay pages share the home look.
// Purely decorative: pointer-events are disabled by the .app-background CSS.
import conservatoryBg from '../../assets/botanical/conservatory-bg.webp';
import leaf1 from '../../assets/botanical/leaf-1.webp';
import leaf2 from '../../assets/botanical/leaf-2.webp';
import leaf3 from '../../assets/botanical/leaf-3.webp';
import leaf4 from '../../assets/botanical/leaf-4.webp';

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

// Same fern composition as the main .leaf-scene in index.html: identical
// classes so positions, sway animations and --leaf-scale sizing apply.
const LEAF_SCENE = `
    <div class="leaf-halo leaf-halo--right"></div>
    <img class="botanical-img fern-side-l" src="${leaf4}" alt="" draggable="false">
    <img class="botanical-img fern-canopy-tr" src="${leaf3}" alt="" draggable="false">
    <img class="botanical-img fern-under-l" src="${leaf4}" alt="" draggable="false">
    <img class="botanical-img fern-under-r" src="${leaf2}" alt="" draggable="false">
    <img class="botanical-img fern-near-l" src="${leaf2}" alt="" draggable="false">
    <div class="botanical-main-right">
        <img class="botanical-main-right-img" src="${leaf3}" alt="" draggable="false">
    </div>
    <img class="botanical-img fern-fg-br" src="${leaf2}" alt="" draggable="false">
    <img class="botanical-img fern-near-r" src="${leaf4}" alt="" draggable="false">
    <img class="botanical-img botanical-main-left" src="${leaf1}" alt="" draggable="false">
    <div class="leaf-halo leaf-halo--left"></div>`;

export function createAppBackground() {
    const root = document.createElement('div');
    root.className = 'app-background';
    root.setAttribute('aria-hidden', 'true');

    root.innerHTML = `
        <img class="scene-backdrop" src="${conservatoryBg}" alt="" draggable="false">
        <div class="botanical-mist botanical-mist--bl"></div>
        <div class="botanical-mist botanical-mist--br"></div>
        <div class="mote-field">
            ${MOTES.map(m => `<span class="mote" style="left:${m.left}; top:${m.top}; width:2px; height:2px; animation-duration:${m.duration}; animation-delay:${m.delay};"></span>`).join('')}
        </div>
        <div class="ambient-glow"></div>
        <div class="app-background-veil"></div>
        <div class="app-leaf-scene">${LEAF_SCENE}</div>`;

    // Pick up the current leaf scale so clones match the main scene before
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

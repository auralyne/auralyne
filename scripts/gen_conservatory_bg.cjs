// Regenerates src/assets/botanical/conservatory-bg.webp
// Deep graphite night-garden backdrop: soft gradient + distant blurred
// vegetation silhouettes. No light halos, no text, no UI.
const sharp = require('sharp');
const path = require('path');

const W = 2400, H = 1350;
const DIR = path.join(__dirname, '..', 'src', 'assets', 'botanical');

// 1) Base: vertical graphite gradient with a faint cold-green floor lift.
const base = Buffer.from(
    `<svg width="${W}" height="${H}" xmlns="http://www.w3.org/2000/svg">
      <defs>
        <linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#0c0e0d"/>
          <stop offset="0.55" stop-color="#141716"/>
          <stop offset="1" stop-color="#1b1e1c"/>
        </linearGradient>
        <radialGradient id="floor" cx="0.5" cy="1" r="0.9">
          <stop offset="0" stop-color="#223027" stop-opacity="0.35"/>
          <stop offset="0.6" stop-color="#1a211d" stop-opacity="0.15"/>
          <stop offset="1" stop-color="#141716" stop-opacity="0"/>
        </radialGradient>
      </defs>
      <rect width="${W}" height="${H}" fill="url(#g)"/>
      <rect width="${W}" height="${H}" fill="url(#floor)"/>
    </svg>`
);

// 2) Distant vegetation silhouettes: blurred, desaturated, darkened plants
//    rising from the edges so the garden feels larger than the window.
async function silhouette(file, { width, left, top, blur, brightness, rotate, flop }) {
    let img = sharp(path.join(DIR, file))
        .resize({ width })
        .grayscale()
        .modulate({ brightness, saturation: 0 })
        .blur(blur);
    if (flop) img = img.flop();
    if (rotate) img = img.rotate(rotate);
    const buf = await img.png().toBuffer();
    const meta = await sharp(buf).metadata();
    return {
        input: buf,
        left: Math.round(left),
        top: Math.round(top === undefined ? H - meta.height : top),
    };
}

(async () => {
    const layers = await Promise.all([
        // Big distant fern mass, bottom-left
        silhouette('leaf-1.webp', { width: 1350, left: -120, blur: 11, brightness: 0.7 }),
        // Canopy drifting in from top-right
        silhouette('leaf-2.webp', { width: 1250, left: W - 1050, top: -300, blur: 13, brightness: 0.62, rotate: 180 }),
        // Smaller distant frond, bottom-right
        silhouette('leaf-4.webp', { width: 850, left: W - 480, blur: 15, brightness: 0.55 }),
        // Extra distant frond low-center-left for density
        silhouette('leaf-2.webp', { width: 800, left: W * 0.16, blur: 18, brightness: 0.45, flop: true }),
        // Distant frond peeking from upper-left
        silhouette('leaf-4.webp', { width: 620, left: W * 0.05, top: H * 0.02, blur: 17, brightness: 0.42 }),
        // Distant fern mass behind the top-right canopy
        silhouette('leaf-1.webp', { width: 900, left: W - 420, top: -180, blur: 15, brightness: 0.5, flop: true }),
    ]);

    await sharp(base)
        .composite(layers)
        // gentle edge vignette for depth (darkening only)
        .composite([{
            input: Buffer.from(
                `<svg width="${W}" height="${H}" xmlns="http://www.w3.org/2000/svg">
                  <defs>
                    <radialGradient id="v" cx="0.5" cy="0.45" r="0.75">
                      <stop offset="0.55" stop-color="#000" stop-opacity="0"/>
                      <stop offset="1" stop-color="#000" stop-opacity="0.45"/>
                    </radialGradient>
                  </defs>
                  <rect width="${W}" height="${H}" fill="url(#v)"/>
                </svg>`
            ),
            blend: 'multiply',
        }])
        .webp({ quality: 82 })
        .toFile(path.join(DIR, 'conservatory-bg.webp'));

    console.log('conservatory-bg.webp regenerated (no halos)');
})().catch((e) => { console.error(e); process.exit(1); });

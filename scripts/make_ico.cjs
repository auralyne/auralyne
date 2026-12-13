const fs = require('fs');
const path = require('path');

const inputPath = process.argv[2] || path.join(__dirname, '..', 'auralyne code.png');
const outDir = path.join(__dirname, '..', 'src-tauri', 'icons');
const outPath = path.join(outDir, 'icon.ico');

if (!fs.existsSync(inputPath)) {
  console.error('Input PNG not found:', inputPath);
  process.exit(2);
}

if (!fs.existsSync(outDir)) fs.mkdirSync(outDir, { recursive: true });

const png = fs.readFileSync(inputPath);
const pngSize = png.length;

// ICO header: 6 bytes
const header = Buffer.alloc(6);
header.writeUInt16LE(0, 0); // reserved
header.writeUInt16LE(1, 2); // type = 1 (icon)
header.writeUInt16LE(1, 4); // count

// Directory entry: 16 bytes
const dir = Buffer.alloc(16);
// width and height: 0 means 256
dir.writeUInt8(0, 0); // width
dir.writeUInt8(0, 1); // height
dir.writeUInt8(0, 2); // color palette
dir.writeUInt8(0, 3); // reserved
// For PNG in ICO, set planes=0 and bitcount=32
dir.writeUInt16LE(0, 4); // planes
dir.writeUInt16LE(32, 6); // bit count
dir.writeUInt32LE(pngSize, 8); // bytes in resource
const imageOffset = 6 + 16; // header + dir
dir.writeUInt32LE(imageOffset, 12); // image offset

const out = Buffer.concat([header, dir, png]);
fs.writeFileSync(outPath, out);
console.log('Wrote', outPath, 'from', inputPath);

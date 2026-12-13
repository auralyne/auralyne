const fs = require('fs'), path = require('path');
const CAT = 'catalog-release';
const media = [];
(function walk(d) {
  for (const f of fs.readdirSync(d)) {
    const p = path.join(d, f);
    if (fs.statSync(p).isDirectory()) { walk(p); continue; }
    if (/\.(png|svg|webp|jpe?g|gif|avif)$/i.test(f)) {
      media.push(path.relative(CAT, p).split(path.sep).join('/'));
    }
  }
})(path.join(CAT, 'media'));
media.sort();
const idx = JSON.parse(fs.readFileSync(path.join(CAT, 'catalog-index.json'), 'utf8'));
idx.media = media;
fs.writeFileSync(path.join(CAT, 'catalog-index.json'), JSON.stringify(idx, null, 2) + '\n');
console.log('media entries:', media.length);
media.forEach(m => console.log(' ', m));

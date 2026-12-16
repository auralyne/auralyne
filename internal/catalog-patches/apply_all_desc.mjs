import { readFileSync, writeFileSync, readdirSync } from 'fs';
import { join } from 'path';

const dir = 'C:/Users/Admin/Desktop/Auralyne tchat/catalog/models';
const patches = ['desc_patch.json','desc_all_1.json','desc_all_2.json','desc_all_3.json','desc_all_4.json','desc_all_5.json']
  .map(f => JSON.parse(readFileSync(join('C:/Users/Admin/Desktop/Auralyne tchat/internal/catalog-patches', f), 'utf8')));
const desc = Object.assign({}, ...patches.map(p => Object.fromEntries(Object.entries(p).map(([k,v]) => [k.toLowerCase(), v]))));

let applied = 0, missing = [];
const files = readdirSync(dir).filter(f => f.endsWith('.json'));
for (const f of files) {
  const j = JSON.parse(readFileSync(join(dir, f), 'utf8'));
  const key = (j.repo_id || j.repo || '').toLowerCase();
  if (desc[key]) { j.description = desc[key]; writeFileSync(join(dir, f), JSON.stringify(j, null, 2)); applied++; }
  else missing.push(f);
}
console.log('files:', files.length, 'applied:', applied, 'missing:', missing.length);
missing.slice(0, 40).forEach(m => console.log('MISS', m));

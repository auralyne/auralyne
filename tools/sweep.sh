#!/usr/bin/env bash
# Sweep: node tools/bench.mjs '<json>' >> results.jsonl
cd "C:/Users/Admin/Desktop/Auralyne tchat"
OUT=C:/Users/Admin/AppData/Local/Temp/bench_results.jsonl
echo "$1" | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>{const a=JSON.parse(s);a.forEach(c=>console.log(JSON.stringify(c)))})" | while read -r cfg; do
  echo "=== $cfg ==="
  node tools/bench.mjs "$cfg" | tee -a "$OUT"
done

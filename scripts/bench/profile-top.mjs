// The functions a CPU profile of the page (idle-cpu.mjs's) spent the most time in, by self time and by total time:
//   node scripts/bench/profile-top.mjs <profile.cpuprofile> [n=25]
import fs from 'node:fs';

const [file, nArg] = process.argv.slice(2);
const n = Number(nArg ?? 25);
const p = JSON.parse(fs.readFileSync(file, 'utf8'));
const byId = new Map(p.nodes.map((x) => [x.id, x]));
const parent = new Map();
for (const x of p.nodes) for (const c of x.children ?? []) parent.set(c, x.id);
const hits = new Map();
for (const s of p.samples) hits.set(s, (hits.get(s) ?? 0) + 1);
const total = p.samples.length;
const label = (x) => {
  const f = x.callFrame;
  const where = f.url ? `${f.url.split('/').pop()}:${f.lineNumber + 1}:${f.columnNumber}` : '';
  return `${f.functionName || '(anonymous)'} ${where}`.trim();
};
const self = new Map();
const incl = new Map();
for (const [id, h] of hits) {
  const x = byId.get(id);
  self.set(label(x), (self.get(label(x)) ?? 0) + h);
  const seen = new Set();
  for (let at = id; at !== undefined; at = parent.get(at)) {
    const l = label(byId.get(at));
    if (seen.has(l)) continue;
    seen.add(l);
    incl.set(l, (incl.get(l) ?? 0) + h);
  }
}
const show = (m, title) => {
  console.log(`\n${title} (of ${total} samples)`);
  for (const [l, h] of [...m].sort((a, b) => b[1] - a[1]).slice(0, n)) console.log(`${((100 * h) / total).toFixed(1).padStart(5)} %  ${l}`);
};
show(self, 'self');
show(incl, 'total');

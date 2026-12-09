// Capture les quatre directions d'ESC-839 : `node design/docs-etude-2-3/render.mjs` écrit apercus/<d>.png (sombre,
// 1440 × 900) et apercus/<d>-clair.png (clair). Il dit aussi tout texte qui déborde de sa boîte et tout ce qui sort de la fenêtre.
import { mkdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));
const { chromium } = createRequire(join(dir, '../../package.json'))('playwright');
const url = pathToFileURL(join(dir, 'maquette.html')).href;
const out = join(dir, 'apercus');
mkdirSync(out, { recursive: true });
const names = { a: 'a-docs-range', b: 'b-fondu-dans-le-travail', c: 'c-produit', d: 'd-retire' };
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
let problems = 0;
for (const d of Object.keys(names))
  for (const theme of ['dark', 'light']) {
    await page.goto('about:blank');
    await page.goto(`${url}?d=${d}${theme === 'light' ? '&theme=light' : ''}`);
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(80);
    if (theme === 'dark') {
      const issues = await page.evaluate(() => {
        const over = [...document.querySelectorAll('.btn, .pill, .row, .tb-tab, .seg span, h1, h2, .card .t')]
          .filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis')
          .map((e) => `déborde : ${e.className} « ${e.textContent.trim().slice(0, 50)} »`);
        const outside = [...document.querySelectorAll('.ann, .btn, .panel > *')]
          .filter((e) => {
            const r = e.getBoundingClientRect();
            return r.width && (r.right > innerWidth + 0.5 || r.bottom > innerHeight + 0.5);
          })
          .map((e) => `hors fenêtre : ${e.className} « ${e.textContent.trim().slice(0, 40)} »`);
        const cut = [...document.querySelectorAll('.panel')]
          .flatMap((p) => [...p.querySelectorAll('div')].filter((e) => e.scrollHeight > e.clientHeight + 2 && getComputedStyle(e).overflow === 'hidden'))
          .map((e) => `coupé : ${e.className || e.tagName} (${e.scrollHeight} > ${e.clientHeight})`);
        return [...over, ...outside, ...cut];
      });
      if (issues.length) {
        problems += issues.length;
        console.log(d, issues);
      }
    }
    await page.screenshot({ path: join(out, `${names[d]}${theme === 'light' ? '-clair' : ''}.png`) });
  }
await browser.close();
console.log(`${Object.keys(names).length * 2} captures dans ${out}${problems ? `, ${problems} problèmes` : ', aucun problème'}`);

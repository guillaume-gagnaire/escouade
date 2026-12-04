// Captures the two directions of ESC-12 beside this file: `node design/conv-work-2-3/render.mjs [prefix]` writes
// captures/<d>-<route>.png (dark, 1440 × 900), <d>-<route>-clair.png (light), and the same at 1024 × 728 with `-1024`
// before the extension. It also says page errors, an empty page, any text that overflows its box and anything that
// leaves the window.
import { mkdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));
const { chromium } = createRequire(join(dir, '../../package.json'))('playwright');
const url = pathToFileURL(join(dir, 'maquette.html')).href;
const out = join(dir, 'captures');
mkdirSync(out, { recursive: true });
const only = process.argv[2];
const sizes = [
  [1440, 900, ''],
  [1024, 728, '-1024'],
];
const shots = ['a', 'b'].flatMap((d) => ['replie', 'deplie', 'encours'].map((r) => [d, r]));
const browser = await chromium.launch();
let count = 0;
let problems = 0;
for (const [width, height, suffix] of sizes) {
  const page = await browser.newPage({ viewport: { width, height } });
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  for (const [d, route] of shots)
    for (const theme of ['dark', 'light']) {
      if (only && !`${d}-${route}`.startsWith(only)) continue;
      await page.goto('about:blank');
      await page.goto(`${url}?d=${d}${theme === 'light' ? '&theme=light' : ''}#${route}`);
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(60);
      if (theme === 'dark') {
        const issues = await page.evaluate(() => {
          if (!document.querySelector('#root')?.children.length) return ['page vide'];
          const sel = '.btn, .pill, .fchip, .rcpt, .wk .hd, .tool, .stabs span, .opt, .chead dd';
          const over = [...document.querySelectorAll(sel)]
            .filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis')
            .map((e) => `déborde : ${e.className} « ${e.textContent.trim().slice(0, 40)} »`);
          const W = innerWidth;
          const outside = [...document.querySelectorAll('.btn, .composer, .q, .wk, .rcpt, .ledger')]
            .filter((e) => {
              const r = e.getBoundingClientRect();
              return r.width && (r.right > W + 0.5 || r.left < -0.5);
            })
            .map((e) => `hors fenêtre : ${e.className}`);
          return [...over, ...outside];
        });
        if (errors.length) issues.push(...errors.splice(0));
        if (issues.length) {
          problems += issues.length;
          console.log(`${d}-${route}${suffix}`, issues);
        }
      }
      await page.screenshot({ path: join(out, `${d}-${route}${theme === 'light' ? '-clair' : ''}${suffix}.png`) });
      count++;
    }
  await page.close();
}
await browser.close();
console.log(`ok · ${count} captures · ${problems} problème(s)`);

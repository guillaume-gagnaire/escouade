// Renders the ESC-14 mockups (live review, two directions). `node design/live-review-2-3/render.mjs [prefix] [--sheets]`
// writes captures/<d>-<route>.png (dark, 1440 × 900), <d>-<route>-clair.png (light), and the same at 1024 × 728 with
// `-1024` before the extension. It says any page error, an empty page, any text that overflows its box, anything that
// leaves the window, and anything a fixed-height box cuts off (the code itself scrolls in the app: left out). With
// `--sheets`, it also writes contact sheets (captures/planches/, not versioned): the four variants of a screen side by side.
import { mkdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));
const { chromium } = createRequire(join(dir, '../../package.json'))('playwright');
const url = pathToFileURL(join(dir, 'maquette.html')).href;
const out = join(dir, 'captures');
mkdirSync(out, { recursive: true });
const args = process.argv.slice(2);
const sheets = args.includes('--sheets');
const only = args.find((a) => !a.startsWith('--'));
const sizes = [
  [1440, 900, ''],
  [1024, 728, '-1024'],
];
const routes = ['suivi', 'refus', 'fin'];
const shots = ['a', 'b'].flatMap((d) => routes.map((r) => [d, r]));
const browser = await chromium.launch();
let count = 0;
let problems = 0;
for (const [width, height, suffix] of sizes) {
  const page = await browser.newPage({ viewport: { width, height } });
  page.on('pageerror', (e) => {
    problems++;
    console.log(`erreur de la page (${width}) :`, e.message);
  });
  for (const [d, route] of shots)
    for (const theme of ['dark', 'light']) {
      if (only && !`${d}-${route}`.startsWith(only)) continue;
      await page.goto('about:blank');
      await page.goto(`${url}?d=${d}${theme === 'light' ? '&theme=light' : ''}#${route}`);
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(60);
      if (theme === 'dark') {
        const issues = await page.evaluate(() => {
          const sel =
            '.btn, .chip, .tag, .follow, .src, .vtab, .qchip, .ahead .nm, .tool, .frow, .ev .fn, .perm .t, .perm .where, .ask .w b, .dock .w b, .rbar, .hz .lab';
          const over = [...document.querySelectorAll(sel)]
            .filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis')
            .map((e) => `déborde : ${e.className} « ${e.textContent.trim().slice(0, 40)} »`);
          const W = innerWidth;
          const H = innerHeight;
          const outside = [...document.querySelectorAll('.btn, .why, .ask, .dock, .rbar, .perm, .composer, .follow')]
            .filter((e) => {
              const r = e.getBoundingClientRect();
              if (!r.width) return false;
              // Inside the code, a widget lower than the pane is scrolled to in the app: only its own pane bounds it.
              const pane = e.closest('.pane')?.getBoundingClientRect();
              const inCode = e.closest('.code');
              if (inCode && pane) return r.right > pane.right + 0.5 || r.left < pane.left - 0.5;
              return r.right > W + 0.5 || r.bottom > H + 0.5 || r.left < -0.5 || r.top < -0.5;
            })
            .map((e) => `hors fenêtre : ${e.className} « ${e.textContent.trim().slice(0, 40)} »`);
          // What a fixed-height box cuts off: the conversation, the editor's bars, the review list. The code and the
          // queue scroll in the app.
          const cut = [...document.querySelectorAll('.ahead, .ebar, .vtabs, .crumb, .ask, .dock, .perm, .vside, .rev, .composer')]
            .filter((e) => e.scrollHeight > e.clientHeight + 2)
            .map((e) => `coupé : ${e.className} (${e.scrollHeight} > ${e.clientHeight})`);
          // The conversation must show its last item above the composer.
          const conv = document.querySelector('.conv');
          const convCut =
            conv && conv.scrollHeight > conv.clientHeight + 2 ? [`conversation coupée (${conv.scrollHeight} > ${conv.clientHeight})`] : [];
          const empty = document.getElementById('root').children.length ? [] : ['page vide'];
          return [...empty, ...over, ...outside, ...cut, ...convCut];
        });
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
if (sheets) {
  const sheetDir = join(out, 'planches');
  mkdirSync(sheetDir, { recursive: true });
  const page = await browser.newPage({ viewport: { width: 1480, height: 1000 } });
  for (const [d, route] of shots) {
    if (only && !`${d}-${route}`.startsWith(only)) continue;
    const src = (v) => pathToFileURL(join(out, `${d}-${route}${v}.png`)).href;
    const cell = (v, w) =>
      `<figure style="margin:0"><img src="${src(v)}" style="width:${w}px"><figcaption>${d}-${route}${v}</figcaption></figure>`;
    const html = join(sheetDir, 'planche.html');
    writeFileSync(
      html,
      `<body style="margin:0;background:#777;font:12px sans-serif;display:grid;grid-template-columns:720px 720px;gap:8px;padding:8px">
      ${cell('', 720)}${cell('-clair', 720)}${cell('-1024', 512)}${cell('-clair-1024', 512)}</body>`,
    );
    await page.goto(pathToFileURL(html).href);
    await page.waitForLoadState('load');
    await page.screenshot({ path: join(sheetDir, `${d}-${route}.png`), fullPage: true });
  }
  await page.close();
}
await browser.close();
console.log(`ok · ${count} captures · ${problems} problème(s)`);

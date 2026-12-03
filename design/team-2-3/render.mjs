// Renders the ESC-2 mockups (the team, three directions). `node design/team-2-3/render.mjs [prefix] [--sheets]` writes
// captures/<d>-<route>.png (dark, 1440 × 900), <d>-<route>-clair.png (light), and the same at 1024 × 728 with `-1024`
// before the extension; then x-<route>, common to the three. It says any error of the page, an empty page, any text that
// overflows its box, anything that leaves the window and anything a fixed-height box cuts off. With `--sheets`, it also
// writes contact sheets (captures/planches/, not versioned) that put the four variants of a screen side by side.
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
const routes = ['entree', 'apercu', 'fait', 'equipe', 'projets', 'reglages', 'admin', 'inviter'];
const common = ['propose', 'accepter'];
const shots = [...['a', 'b', 'c'].flatMap((d) => routes.map((r) => [d, r])), ...common.map((r) => ['x', r])];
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
            '.btn, .pill, h2, h3, .stabs span, .seg span, .ttabs span, .it, .mi, .hint, .rsel, .share, .chips span, .words span, .proj, .sel, .lb, .bar .t, .prow b, .mrow b, .next b, .srow b';
          const over = [...document.querySelectorAll(sel)]
            .filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis')
            .map((e) => `déborde : ${e.className} « ${e.textContent.trim().slice(0, 40)} »`);
          const W = innerWidth;
          const H = innerHeight;
          const outside = [...document.querySelectorAll('.btn, .menu, .pop, .dialog, .settings, .tsheet, .card, .acts')]
            .filter((e) => {
              const r = e.getBoundingClientRect();
              return r.width && (r.right > W + 0.5 || r.bottom > H + 0.5 || r.left < -0.5 || r.top < -0.5);
            })
            .map((e) => `hors fenêtre : ${e.className} « ${e.textContent.trim().slice(0, 40)} »`);
          // What a fixed-height box cuts off: the dialogs, the popover, the pages of the team and of the settings.
          const cut = [
            ...document.querySelectorAll('.cbody, .dialog, .pop, .tbody, .settings .sb, .tsheet, .inbox, .rail, .tnav, .settings nav'),
          ]
            .filter((e) => e.scrollHeight > e.clientHeight + 2)
            .map((e) => `coupé : ${e.className} (${e.scrollHeight} > ${e.clientHeight})`);
          const empty = document.getElementById('root').children.length ? [] : ['page vide'];
          return [...empty, ...over, ...outside, ...cut];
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
if (args.includes('--boards')) {
  // A board per direction, to join to the request in « À toi »: four screens (where « Partager » starts, the preview,
  // the team page, the invitation), dark at 1440, then light at 1024.
  const boardDir = join(out, 'choix');
  mkdirSync(boardDir, { recursive: true });
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
  const four = ['entree', 'apercu', 'equipe', 'inviter'];
  const names = { entree: 'Où commence « Partager »', apercu: 'L’aperçu, un geste', equipe: 'La page Équipe', inviter: 'L’invitation' };
  for (const d of ['a', 'b', 'c'])
    for (const [v, label, bg, fg] of [
      ['', 'sombre', '#08090a', '#d0d3d8'],
      ['-clair-1024', 'clair', '#eceef1', '#363a42'],
    ]) {
      const cells = four
        .map(
          (r) =>
            `<figure style="margin:0"><img src="${pathToFileURL(join(out, `${d}-${r}${v}.png`)).href}" style="width:780px;border-radius:8px;display:block"><figcaption style="padding:8px 2px 0">${names[r]}</figcaption></figure>`,
        )
        .join('');
      mkdirSync(join(out, 'planches'), { recursive: true });
      const html = join(out, 'planches', 'board.html');
      writeFileSync(
        html,
        `<body style="margin:0;background:${bg};color:${fg};font:600 15px 'Segoe UI',sans-serif;display:grid;grid-template-columns:780px 780px;gap:20px;padding:20px">${cells}</body>`,
      );
      await page.goto(pathToFileURL(html).href);
      await page.waitForLoadState('load');
      await page.screenshot({ path: join(boardDir, `${d}-${label}.png`), fullPage: true });
    }
  await page.close();
}
await browser.close();
console.log(`ok · ${count} captures · ${problems} problème(s)`);

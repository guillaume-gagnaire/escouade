// Renders the ESC-836 mockups. `node design/car-2-4/render.mjs` writes, in captures/:
// - <d>-<screen>-<theme>.png: each screen (1280 × 600, pixel ratio 1.5) of each direction (now, a, b, c);
// - planche-<d>.png: one board per direction, its eight screens (Android Auto list and call, night and day; CarPlay
//   list and conversation, dark and light), a caption over each.
// It says any text that overflows its box.
import { mkdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));
const { chromium } = createRequire(join(dir, '../../package.json'))('playwright');
const url = pathToFileURL(join(dir, 'maquette.html')).href;
const out = join(dir, 'captures');
mkdirSync(out, { recursive: true });

const NAMES = {
  now: "Aujourd'hui · la liste brute",
  a: 'A · Le fil (liste riche)',
  b: 'B · Les favoris (grille + liste)',
  c: 'C · La mosaïque (onglets de grilles)',
};
const SCREENS = [
  ['aa-list', 'night', 'Android Auto · liste · nuit'],
  ['aa-list', 'day', 'Android Auto · liste · jour'],
  ['aa-call', 'night', "Android Auto · appel · nuit (l'écran d'Android Auto)"],
  ['aa-call', 'day', "Android Auto · appel · jour (l'écran d'Android Auto)"],
  ['cp-list', 'dark', 'CarPlay · liste · sombre'],
  ['cp-list', 'light', 'CarPlay · liste · clair'],
  ['cp-call', 'dark', 'CarPlay · conversation · sombre'],
  ['cp-call', 'light', 'CarPlay · conversation · clair'],
];

const browser = await chromium.launch();
let problems = 0;
const page = await browser.newPage({ viewport: { width: 1280, height: 600 }, deviceScaleFactor: 1.5 });
page.on('pageerror', (e) => {
  problems++;
  console.log('erreur de la page :', e.message);
});
for (const d of Object.keys(NAMES))
  for (const [s, t] of SCREENS) {
    await page.goto(`${url}?d=${d}&s=${s}&t=${t}`);
    await page.evaluate(() => document.fonts.ready);
    const over = await page.evaluate(() =>
      [...document.querySelectorAll('.ti,.de,.gt,.gd,.nm,.et,.vt,.t')]
        .filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis')
        .map((e) => e.textContent),
    );
    if (over.length) {
      problems++;
      console.log(`${d} ${s} ${t} : déborde :`, over);
    }
    await page.screenshot({ path: join(out, `${d}-${s}-${t}.png`) });
  }
await page.close();

// The boards: 2 columns × 4 rows of screens at half size, a caption over each.
const board = await browser.newPage({ viewport: { width: 1340, height: 1400 }, deviceScaleFactor: 1 });
for (const d of Object.keys(NAMES)) {
  const cells = SCREENS.map(
    ([s, t, cap]) =>
      `<figure><figcaption>${cap}</figcaption><img src="data:image/png;base64,${readFileSync(join(out, `${d}-${s}-${t}.png`)).toString('base64')}"></figure>`,
  ).join('');
  await board.setContent(`<!doctype html><html><head><style>
    @font-face { font-family: Inter; src: url(data:font/woff2;base64,${readFileSync(join(dir, '../../node_modules/@fontsource-variable/inter/files/inter-latin-wght-normal.woff2')).toString('base64')}); font-weight: 100 900; }
    body { margin: 0; background: #0e0f11; color: #f7f8f8; font-family: Inter, sans-serif; padding: 26px 26px 10px; width: 1288px; }
    h1 { font-size: 26px; font-weight: 600; letter-spacing: -.01em; margin: 0 0 16px; }
    .g { display: grid; grid-template-columns: 1fr 1fr; gap: 16px 16px; }
    figure { margin: 0; }
    figcaption { font-size: 14px; color: #989da6; margin: 0 0 6px; }
    img { width: 636px; height: 298px; display: block; border-radius: 10px; outline: 1px solid rgba(255,255,255,.12); }
  </style></head><body><h1>${NAMES[d]}</h1><div class="g">${cells}</div></body></html>`);
  await board.evaluate(() => document.fonts.ready);
  await board.waitForLoadState('networkidle');
  const h = await board.evaluate(() => document.body.scrollHeight);
  await board.setViewportSize({ width: 1340, height: h });
  await board.screenshot({ path: join(out, `planche-${d}.png`), fullPage: true });
}
await browser.close();
console.log(problems ? `${problems} problème(s)` : 'rendu sans débordement');

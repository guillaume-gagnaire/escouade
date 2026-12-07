// Renders the ESC-80 mockups (the car mode of a space, three directions). `node design/mobile-2-3/voiture/render.mjs`
// writes captures/<d>-<step>-<size>.png (dark) and <d>-<step>-clair-<size>.png (light), at 360 × 780 and 430 × 932, at
// a pixel ratio of 2; then one board per direction and theme (choix/<d>-sombre.png at 430, choix/<d>-clair.png at 360):
// the four steps side by side, a caption under each. It says any text that overflows its box.
import { mkdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));
const { chromium } = createRequire(join(dir, '../../../package.json'))('playwright');
const url = pathToFileURL(join(dir, 'maquette.html')).href;
const out = join(dir, 'captures');
mkdirSync(join(out, 'choix'), { recursive: true });
mkdirSync(join(out, 'planches'), { recursive: true });

const NAMES = { a: 'A · Dans la liste', b: "B · L'écran de l'espace", c: 'C · La feuille de la puce' };
const STEPS = {
  a: ['La liste des espaces (« + »)', 'Allumé', "À l'allumage : la ligne se déplie", 'Interdit par la stratégie'],
  b: ['La liste des espaces (« + »)', "L'écran de l'espace", "À l'allumage : une feuille", 'Interdit par la stratégie'],
  c: ['La puce de l’espace choisi', "La feuille de l'espace", "À l'allumage : « Avant d'allumer »", 'Interdit par la stratégie'],
};
const sizes = [
  [360, 780, '-360'],
  [430, 932, '-430'],
];
const browser = await chromium.launch();
let problems = 0;
for (const [width, height, suffix] of sizes) {
  const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
  page.on('pageerror', (e) => {
    problems++;
    console.log('erreur de la page :', e.message);
  });
  for (const d of ['a', 'b', 'c'])
    for (const theme of ['dark', 'light'])
      for (const step of [1, 2, 3, 4]) {
        await page.goto('about:blank');
        await page.goto(`${url}?d=${d}${theme === 'light' ? '&theme=light' : ''}#${step}`);
        await page.evaluate(() => document.fonts.ready);
        const over = await page.evaluate(() =>
          [...document.querySelectorAll('.tt, .ht, .btn, h1, h2, h3, .implies li')]
            .filter((e) => e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().right > innerWidth + 1)
            .map((e) => e.textContent.trim().slice(0, 40)),
        );
        if (over.length) {
          problems++;
          console.log(`déborde (${d}#${step} ${theme} ${width}) :`, over);
        }
        await page.screenshot({ path: join(out, `${d}-${step}${theme === 'light' ? '-clair' : ''}${suffix}.png`) });
      }
  await page.close();
}

// The boards: the four steps of a direction, in one image (dark at 430, light at 360).
const page = await browser.newPage({ viewport: { width: 1900, height: 1100 }, deviceScaleFactor: 1 });
for (const d of ['a', 'b', 'c'])
  for (const [theme, file, suffix] of [
    ['dark', 'sombre', '-430'],
    ['light', 'clair', '-360'],
  ]) {
    const img = (s) => pathToFileURL(join(out, `${d}-${s}${theme === 'light' ? '-clair' : ''}${suffix}.png`)).href;
    const bg = theme === 'dark' ? '#0b0c0e' : '#eef0f2';
    const fg = theme === 'dark' ? '#f7f8f8' : '#15171c';
    const html = `<!doctype html><meta charset="utf-8"><style>body{margin:0;background:${bg};color:${fg};font:600 22px Inter,system-ui,sans-serif;padding:28px 32px}
      h1{font-size:30px;margin:0 0 22px;letter-spacing:-.02em}.g{display:flex;gap:28px}figure{margin:0;display:grid;gap:12px;justify-items:center}
      img{height:${suffix === '-430' ? 900 : 880}px;border-radius:28px;box-shadow:0 0 0 1px rgba(127,127,127,.35)}figcaption{font-weight:560;font-size:20px;opacity:.85}</style>
      <h1>${NAMES[d]} · ${theme === 'dark' ? 'sombre, iPhone 430' : 'clair, Android 360'}</h1>
      <div class="g">${[1, 2, 3, 4].map((s) => `<figure><img src="${img(s)}"><figcaption>${s}. ${STEPS[d][s - 1]}</figcaption></figure>`).join('')}</div>`;
    const f = join(out, 'planches', `${d}-${file}.html`);
    writeFileSync(f, html);
    await page.goto(pathToFileURL(f).href);
    await page.waitForLoadState('load');
    await page.screenshot({ path: join(out, 'choix', `${d}-${file}.png`), fullPage: true });
  }
await browser.close();
console.log(problems ? `${problems} problème(s)` : 'aucun problème');

// Renders the ESC-838 mockups (the style of the whole mobile app, three directions). `node design/mobile-style-2-3/render.mjs`
// writes captures/<d>-<step>.png (dark) and captures/<d>-<step>-clair.png (light), at 412 × 915 (a Pixel), at a pixel
// ratio of 2; then one board per direction and theme (captures/choix/<d>-sombre.png, <d>-clair.png): the four screens
// side by side, a caption under each. It says any text that overflows its box, and any icon that is missing.
import { mkdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));
const { chromium } = createRequire(join(dir, '../../package.json'))('playwright');
const url = pathToFileURL(join(dir, 'maquette.html')).href;
const out = join(dir, 'captures');
mkdirSync(join(out, 'choix'), { recursive: true });
mkdirSync(join(out, 'planches'), { recursive: true });

const NAMES = { a: 'A · La couleur du projet', b: 'B · Qui attend passe devant', c: 'C · Une à la fois' };
const STEPS = ['À toi, une question', 'Agents', 'Une conversation au travail', 'Kanban, À tester'];
const only = process.argv[2];
const browser = await chromium.launch();
let problems = 0;
const page = await browser.newPage({ viewport: { width: 412, height: 915 }, deviceScaleFactor: 2 });
page.on('pageerror', (e) => {
  problems++;
  console.log('erreur de la page :', e.message);
});
for (const d of ['a', 'b', 'c'].filter((x) => !only || x === only))
  for (const theme of ['dark', 'light'])
    for (const step of [1, 2, 3, 4]) {
      await page.goto('about:blank');
      await page.goto(`${url}?d=${d}${theme === 'light' ? '&theme=light' : ''}#${step}`);
      await page.evaluate(() => document.fonts.ready);
      const report = await page.evaluate(() => {
        const over = [...document.querySelectorAll('h1, h2, b, .t, .tt, .nm, .st, .btn-p, .btn-s, .opt, .an, .key, .seg span, .cols span, .ul span, .colsc span, .board .l, .rel, .tabs > span')]
          .filter((e) => {
            const r = e.getBoundingClientRect();
            if (!r.width) return false;
            const clipped = getComputedStyle(e).textOverflow === 'ellipsis' || e.closest('.ell');
            return !e.closest('.next') && ((!clipped && e.scrollWidth > e.clientWidth + 1) || r.right > innerWidth + 0.5);
          })
          .map((e) => e.textContent.trim().slice(0, 40));
        const empty = [...document.querySelectorAll('svg.i')].filter((s) => !s.innerHTML.trim()).length;
        return { over, empty };
      });
      if (report.over.length || report.empty) {
        problems++;
        console.log(`(${d}#${step} ${theme}) déborde :`, report.over, report.empty ? `· ${report.empty} icône(s) vide(s)` : '');
      }
      await page.screenshot({ path: join(out, `${d}-${step}${theme === 'light' ? '-clair' : ''}.png`) });
    }
await page.close();

// The boards: the four screens of a direction, in one image.
const board = await browser.newPage({ viewport: { width: 1900, height: 1100 }, deviceScaleFactor: 1 });
for (const d of ['a', 'b', 'c'].filter((x) => !only || x === only))
  for (const [theme, file] of [
    ['dark', 'sombre'],
    ['light', 'clair'],
  ]) {
    const img = (s) => pathToFileURL(join(out, `${d}-${s}${theme === 'light' ? '-clair' : ''}.png`)).href;
    const bg = theme === 'dark' ? '#0b0c0e' : '#eef0f2';
    const fg = theme === 'dark' ? '#f7f8f8' : '#15171c';
    const html = `<!doctype html><meta charset="utf-8"><style>body{margin:0;background:${bg};color:${fg};font:600 22px Inter,system-ui,sans-serif;padding:28px 32px}
      h1{font-size:30px;margin:0 0 22px;letter-spacing:-.02em}.g{display:flex;gap:28px}figure{margin:0;display:grid;gap:12px;justify-items:center}
      img{width:412px;border-radius:28px;box-shadow:0 0 0 1px rgba(127,127,127,.35)}figcaption{font-weight:560;font-size:20px;opacity:.85}</style>
      <h1>${NAMES[d]} · ${theme === 'dark' ? 'sombre' : 'clair'}, Pixel 412</h1>
      <div class="g">${[1, 2, 3, 4].map((s) => `<figure><img src="${img(s)}"><figcaption>${s}. ${STEPS[s - 1]}</figcaption></figure>`).join('')}</div>`;
    const f = join(out, 'planches', `${d}-${file}.html`);
    writeFileSync(f, html);
    await board.goto(pathToFileURL(f).href);
    await board.waitForLoadState('load');
    await board.screenshot({ path: join(out, 'choix', `${d}-${file}.png`), fullPage: true });
  }
await browser.close();
console.log(problems ? `${problems} problème(s)` : 'aucun problème');

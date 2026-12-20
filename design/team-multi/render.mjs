// Renders the ESC-857 mockups. `node design/team-multi/render.mjs [prefix] [--sheets] [--boards]` writes
// captures/<route>.png (dark, 1440 × 900), <route>-clair.png (light), and the same at 1024 × 728 with `-1024` before the
// extension; the request seen by an administrator is accepted in one click (demande), or, with the team's « Vérifier
// chaque arrivée » on, by picking the newcomer's six words among three (b-demande, b-attente). It says any error of the page, an empty page, any text that overflows its box, anything that leaves the
// window and anything a fixed-height box cuts off. `--sheets` writes contact sheets (captures/planches/, not versioned);
// `--boards` writes captures/choix/, the boards joined to the request in « À toi » (dark at 1440, light at 1024).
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
const only = args.find((a) => !a.startsWith('--'));
const sizes = [
  [1440, 900, ''],
  [1024, 728, '-1024'],
];
// [name of the capture, direction, route]
const shots = [
  ['serveurs', 'x', 'serveurs'],
  ['ajouter', 'x', 'ajouter'],
  ['erreur', 'x', 'erreur'],
  ['installer', 'x', 'installer'],
  ['prendre', 'x', 'prendre'],
  ['code-prise', 'x', 'code-prise'],
  ['installation', 'x', 'installation'],
  ['execution', 'x', 'execution'],
  ['reconnu', 'x', 'reconnu'],
  ['creer', 'x', 'creer'],
  ['code', 'x', 'code'],
  ['rejoindre', 'x', 'rejoindre'],
  ['attente', 'x', 'attente'],
  ['demande', 'x', 'demande'],
  ['reglages', 'x', 'reglages'],
  ['b-attente', 'b', 'attente'],
  ['b-demande', 'b', 'demande'],
  ['gerer', 'x', 'gerer'],
];
const browser = await chromium.launch();
let count = 0;
let problems = 0;
for (const [width, height, suffix] of sizes) {
  const page = await browser.newPage({ viewport: { width, height } });
  page.on('pageerror', (e) => {
    problems++;
    console.log(`erreur de la page (${width}) :`, e.message);
  });
  for (const [name, d, route] of shots)
    for (const theme of ['dark', 'light']) {
      if (only && !name.startsWith(only)) continue;
      await page.goto('about:blank');
      await page.goto(`${url}?d=${d}${theme === 'light' ? '&theme=light' : ''}#${route}`);
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(60);
      if (theme === 'dark') {
        const issues = await page.evaluate(() => {
          const sel =
            '.btn, .pill, h2, h3, .stabs span, .seg span, .ttabs span, .it, .hint, .rsel, .words span, .proj, .lb, .prow b, .mrow b, .srow b, .trow b, .xrow b, .kind b, .bigcode, .opt .ws, .idrow b';
          const over = [...document.querySelectorAll(sel)]
            .filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis')
            .map((e) => `déborde : ${e.className} « ${e.textContent.trim().slice(0, 40)} »`);
          const W = innerWidth;
          const H = innerHeight;
          const outside = [...document.querySelectorAll('.btn, .settings, .tsheet, .req, .acts, .claim, .way, .kind')]
            .filter((e) => {
              const r = e.getBoundingClientRect();
              return r.width && (r.right > W + 0.5 || r.bottom > H + 0.5 || r.left < -0.5 || r.top < -0.5);
            })
            .map((e) => `hors fenêtre : ${e.className} « ${e.textContent.trim().slice(0, 40)} »`);
          const cut = [...document.querySelectorAll('.settings .sb, .tsheet, .tbody, .inbox, .rail, .settings nav')]
            .filter((e) => e.scrollHeight > e.clientHeight + 2)
            .map((e) => `coupé : ${e.className} (${e.scrollHeight} > ${e.clientHeight})`);
          const empty = document.getElementById('root').children.length ? [] : ['page vide'];
          return [...empty, ...over, ...outside, ...cut];
        });
        if (issues.length) {
          problems += issues.length;
          console.log(`${name}${suffix}`, issues);
        }
      }
      await page.screenshot({ path: join(out, `${name}${theme === 'light' ? '-clair' : ''}${suffix}.png`) });
      count++;
    }
  await page.close();
}
if (args.includes('--sheets')) {
  const sheetDir = join(out, 'planches');
  mkdirSync(sheetDir, { recursive: true });
  const page = await browser.newPage({ viewport: { width: 1480, height: 1000 } });
  for (const [name] of shots) {
    if (only && !name.startsWith(only)) continue;
    const src = (v) => pathToFileURL(join(out, `${name}${v}.png`)).href;
    const cell = (v, w) => `<figure style="margin:0"><img src="${src(v)}" style="width:${w}px"><figcaption>${name}${v}</figcaption></figure>`;
    const html = join(sheetDir, 'planche.html');
    writeFileSync(
      html,
      `<body style="margin:0;background:#777;font:12px sans-serif;display:grid;grid-template-columns:720px 720px;gap:8px;padding:8px">
      ${cell('', 720)}${cell('-clair', 720)}${cell('-1024', 512)}${cell('-clair-1024', 512)}</body>`,
    );
    await page.goto(pathToFileURL(html).href);
    await page.waitForLoadState('load');
    await page.screenshot({ path: join(sheetDir, `${name}.png`), fullPage: true });
  }
  await page.close();
}
if (args.includes('--boards')) {
  // The boards joined to the request in « À toi »: the whole path in four boards of four screens, dark at 1440 and
  // light at 1024, plus the two directions of the validation side by side.
  const boardDir = join(out, 'choix');
  mkdirSync(boardDir, { recursive: true });
  mkdirSync(join(out, 'planches'), { recursive: true });
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
  const boards = {
    '1-ajouter': [['ajouter', 'Ajouter un serveur : un champ'], ['prendre', 'Reconnu, neuf : le prendre'], ['execution', 'Un serveur d’exécution, par son adresse'], ['erreur', 'Ce n’est pas un serveur Escouade']],
    '2-sans-console': [['installer', 'Escouade installe le serveur'], ['code-prise', 'Le repli : code du journal, ou la variable'], ['reconnu', 'Un serveur déjà pris'], ['gerer', 'Gérer le serveur']],
    '3-equipes': [['serveurs', 'Réglages › Serveurs, les deux sortes'], ['creer', 'Créer une équipe'], ['code', 'Le code d’équipe'], ['rejoindre', 'Rejoindre avec un code']],
    '4-validation': [['demande', 'La demande, prouvée par le code : un clic'], ['attente', 'L’attente du nouveau venu'], ['reglages', 'Réglages de l’équipe : « Vérifier chaque arrivée »'], ['b-demande', 'L’option allumée : choisir parmi trois']],
  };
  for (const [board, cellsOf] of Object.entries(boards))
    for (const [v, label, bg, fg] of [
      ['', 'sombre', '#08090a', '#d0d3d8'],
      ['-clair-1024', 'clair', '#eceef1', '#363a42'],
    ]) {
      const cells = cellsOf
        .map(
          ([r, cap]) =>
            `<figure style="margin:0"><img src="${pathToFileURL(join(out, `${r}${v}.png`)).href}" style="width:780px;border-radius:8px;display:block"><figcaption style="padding:8px 2px 0">${cap}</figcaption></figure>`,
        )
        .join('');
      const html = join(out, 'planches', 'board.html');
      writeFileSync(
        html,
        `<body style="margin:0;background:${bg};color:${fg};font:600 15px 'Segoe UI',sans-serif;display:grid;grid-template-columns:780px 780px;gap:20px;padding:20px">${cells}</body>`,
      );
      await page.goto(pathToFileURL(html).href);
      await page.waitForLoadState('load');
      await page.screenshot({ path: join(boardDir, `${board}-${label}.png`), fullPage: true });
    }
  await page.close();
}
await browser.close();
console.log(`ok · ${count} captures · ${problems} problème(s)`);

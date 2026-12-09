// L'essai de Docs en utilisateur lambda (ESC-839). Deux parcours dans la vraie app de debug, sur le dossier de données
// jetable de la fixture des e2e (ESCOUADE_DATA_DIR, fenêtre cachée, Docs allumé dans ses réglages à elle), le harness étant
// le faux `claude` des tests (aucun appel d'API) :
//   A. un projet neuf et vide : la première rencontre ;
//   B. un clone jetable d'Escouade (release/2.3), ses 138 pages de spec et ses 474 décisions : l'usage au quotidien.
// Chaque tâche compte ses gestes comme un humain les ferait (clics, frappes, raccourcis, écrans défilés, mots lus) et
// estime son temps par le modèle KLM (Card, Moran et Newell, 1980) ; le temps mesuré de l'app (ses attentes) s'y ajoute.
// Captures : design/docs-etude-2-3/captures/ ; mesures : design/docs-etude-2-3/essai/mesures.json.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { addProject, closeSettings, expect, openSettingsPage, test } from '../../../tests/e2e/fixture';

const HERE = import.meta.dirname;
const SHOTS = path.resolve(HERE, '..', 'captures');
const MEASURES = path.join(HERE, 'mesures.json');
const WORKTREE = path.resolve(HERE, '..', '..', '..');
const FIXTURES = path.join(WORKTREE, 'tests', 'fixtures');

// KLM : M (se préparer) 1,35 s, P (pointer) 1,1 s, B (cliquer) 0,2 s, K (une touche) 0,28 s ; un écran défilé et parcouru
// des yeux : 1,5 s (notre hypothèse) ; lecture à 230 mots par minute.
const KLM = { click: 1.35 + 1.1 + 0.2, key: 0.28, shortcut: 1.35 + 2 * 0.28, scroll: 1.5, wordsPerSecond: 230 / 60 };

interface Measure {
  parcours: string;
  id: string;
  tache: string;
  clics: number;
  frappes: number;
  raccourcis: number;
  defilements: number;
  motsLus: number;
  attenteAppS: number;
  tempsEstimeS: number;
  tempsMurS: number;
  abouti: boolean;
  notes: string[];
}

const all: Measure[] = [];

class Task {
  clicks = 0;
  chars = 0;
  shortcuts = 0;
  scrolls = 0;
  words = 0;
  waitMs = 0;
  notes: string[] = [];
  t0 = Date.now();
  constructor(
    readonly page: Page,
    readonly parcours: string,
    readonly id: string,
    readonly name: string,
  ) {}

  async click(l: Locator) {
    await l.click();
    this.clicks++;
  }
  async type(l: Locator, text: string) {
    await l.click();
    await l.fill(text);
    this.clicks++;
    this.chars += text.length;
  }
  async press(key: string) {
    await this.page.keyboard.press(key);
    this.shortcuts++;
  }
  /** Lit ce qu'il faut lire de `l` : ses mots comptent. */
  async read(l: Locator) {
    const text = await l.innerText().catch(() => '');
    this.words += text.split(/\s+/).filter(Boolean).length;
  }
  /** Ce que l'app fait attendre (une réponse, un agent) : mesuré. */
  async wait<T>(p: Promise<T>): Promise<T> {
    const t = Date.now();
    const r = await p;
    this.waitMs += Date.now() - t;
    return r;
  }
  /** Fait défiler jusqu'à `l` dans son conteneur : le nombre d'écrans qu'un humain parcourrait pour y arriver. */
  async scrollTo(l: Locator): Promise<number> {
    const n = await l.evaluate((el) => {
      let s = el.parentElement;
      while (s && !(s.scrollHeight > s.clientHeight + 4 && /(auto|scroll)/.test(getComputedStyle(s).overflowY))) s = s.parentElement;
      if (!s) return 0;
      // Sa distance au haut de ce qui est à l'écran : les écrans à parcourir depuis là où l'on est.
      const top = el.getBoundingClientRect().top - s.getBoundingClientRect().top;
      const n = Math.max(0, Math.ceil((top - s.clientHeight * 0.8) / (s.clientHeight * 0.9)));
      el.scrollIntoView({ block: 'center' });
      return n;
    });
    this.scrolls += n;
    return n;
  }
  note(s: string) {
    this.notes.push(s);
  }
  done(abouti = true) {
    const estimate =
      this.clicks * KLM.click + this.chars * KLM.key + this.shortcuts * KLM.shortcut + this.scrolls * KLM.scroll + this.words / KLM.wordsPerSecond;
    all.push({
      parcours: this.parcours,
      id: this.id,
      tache: this.name,
      clics: this.clicks,
      frappes: this.chars,
      raccourcis: this.shortcuts,
      defilements: this.scrolls,
      motsLus: this.words,
      attenteAppS: Math.round(this.waitMs / 100) / 10,
      tempsEstimeS: Math.round(estimate + this.waitMs / 1000),
      tempsMurS: Math.round((Date.now() - this.t0) / 100) / 10,
      abouti,
      notes: this.notes,
    });
    save();
  }
}

function save() {
  const before: Measure[] = fs.existsSync(MEASURES) ? JSON.parse(fs.readFileSync(MEASURES, 'utf8')) : [];
  const keys = new Set(all.map((m) => `${m.parcours}/${m.id}`));
  const merged = [...before.filter((m) => !keys.has(`${m.parcours}/${m.id}`)), ...all].sort((a, b) =>
    `${a.parcours}/${a.id}`.localeCompare(`${b.parcours}/${b.id}`),
  );
  fs.writeFileSync(MEASURES, JSON.stringify(merged, null, 2) + '\n');
}

const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, t);

const still = (page: Page) =>
  page.evaluate(() => {
    if (document.getElementById('still')) return;
    const style = document.createElement('style');
    style.id = 'still';
    style.textContent = '*, *::before, *::after { transition: none !important; animation: none !important; caret-color: transparent !important; }';
    document.head.append(style);
  });

/** Qui commite ici (le nom et l'adresse), lu sur la machine, jamais écrit dans le dépôt : masqué des captures. */
const PEOPLE = ['user.name', 'user.email']
  .map((key) => {
    try {
      return execFileSync('git', ['config', key], { encoding: 'utf8' }).trim();
    } catch {
      return '';
    }
  })
  .filter((v) => v.length > 2);

/** Rien de la machine, de la personne ni des marques du faux agent dans une capture : textes, valeurs, attributs lus à l'écran. */
const mask = (page: Page) =>
  page.evaluate(([fixtures, people]) => {
    const marker = /\s*\[(proposer|spec)[^\]]*\]?/g;
    const dirty = (v: string) => v.includes(fixtures) || /\[(proposer|spec)/.test(v) || people.some((p) => v.includes(p));
    const hide = (s: string) =>
      people.reduce((acc, p) => acc.split(p).join('l’utilisateur'), s.split(fixtures).join('C:\\escouade-demo\\bin')).replace(marker, '');
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) if (dirty(n.nodeValue ?? '')) n.nodeValue = hide(n.nodeValue ?? '');
    for (const i of document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('input, textarea'))
      if (dirty(i.value)) i.value = hide(i.value);
    for (const el of document.querySelectorAll('[placeholder], [title], [aria-label]'))
      for (const attr of ['placeholder', 'title', 'aria-label']) {
        const v = el.getAttribute(attr);
        if (v && dirty(v)) el.setAttribute(attr, hide(v));
      }
  }, [FIXTURES, PEOPLE] as const);

async function shot(page: Page, name: string, light = false) {
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.mouse.move(1430, 890);
  await page.waitForTimeout(250);
  await mask(page);
  await page.screenshot({ path: path.join(SHOTS, `${name}.png`) });
  if (light) {
    await theme(page, 'light');
    await page.waitForTimeout(200);
    await page.screenshot({ path: path.join(SHOTS, `${name}-clair.png`) });
    await theme(page, 'dark');
  }
}

const git = (cwd: string, ...args: string[]) => execFileSync('git', args, { cwd, encoding: 'utf8', stdio: 'pipe' });

async function start(page: Page) {
  await page.setViewportSize({ width: 1440, height: 900 });
  await theme(page, 'dark');
}

test.describe('A — un projet neuf et vide', () => {
  // Le thème sombre dans les réglages du bac à sable : « Système » suivrait celui de la machine.
  test.use({ preStart: { run: () => ({ theme: 'dark' }) } });
  test('la première rencontre avec Docs', async ({ app }) => {
    const { page } = app;
    await start(page);
    // Un dépôt d'équipe où partager : un remote nu.
    const remote = path.join(app.root, 'remote.git');
    execFileSync('git', ['init', '-q', '--bare', remote]);
    git(app.repo, 'remote', 'add', 'origin', remote);
    git(app.repo, 'push', '-q', '-u', 'origin', 'main');
    await addProject(page, app.repo, { firstAgent: false });
    await still(page);
    await page.evaluate(() => document.fonts.ready);
    const tabs = page.getByRole('group', { name: 'Vue du projet' });
    const spaces = page.getByRole('region', { name: 'Espaces des docs' });
    await shot(page, 'A0-projet-ouvert');

    // T1. Comprendre à quoi sert Docs.
    {
      const t = new Task(page, 'A', 'T1', 'Comprendre à quoi sert Docs');
      await t.click(tabs.getByRole('button', { name: /^Docs/ }));
      await t.wait(expect(page.getByText('Pas encore de spécification')).toBeVisible());
      await t.read(page.locator('.docs'));
      await t.read(page.locator('.docs-side'));
      await shot(page, 'A1-docs-premier-regard', true);
      await page.getByRole('button', { name: /Nouvelle discussion/ }).hover();
      t.clicks++; // un survol pour lire l'infobulle : un pointage et une pause
      await page.waitForTimeout(900);
      await shot(page, 'A1-infobulle-nouvelle-discussion');
      await t.click(spaces.getByRole('button', { name: /Décisions/ }));
      await t.read(page.locator('.docs'));
      await shot(page, 'A1-decisions-vides');
      await t.click(spaces.getByRole('button', { name: /Documents/ }));
      await t.read(page.locator('.docs'));
      await shot(page, 'A1-documents-vides', true);
      t.note('Aucune phrase ne dit à quoi sert Docs ni pour qui : l’écran vide parle de « branche des docs » et de .escouade/spec.');
      t.done();
    }

    // T4a. Écrire une première page.
    {
      const t = new Task(page, 'A', 'T4a', 'Écrire une première page de spec à la main');
      await t.click(spaces.getByRole('button', { name: /Spécification/ }));
      await t.click(page.getByRole('button', { name: 'Écrire une première page' }));
      const form = page.getByRole('form', { name: 'Nouvelle page' });
      await t.type(form.getByPlaceholder('Paiement, Espace adhérent…'), 'Facturation');
      await t.type(form.getByPlaceholder('En plusieurs fois'), 'Factures mensuelles');
      await shot(page, 'A4-nouvelle-page');
      await t.click(form.getByRole('button', { name: 'Créer la page' }));
      // La page s'ouvre prête à être écrite (app.docsEdit) : « Modifier » seulement si elle ne l'est pas.
      const body = page.getByRole('textbox', { name: 'Texte de la page, en Markdown' });
      const edit = page.getByRole('button', { name: 'Modifier' });
      await t.wait(expect(body.or(edit).first()).toBeVisible());
      if (!(await body.isVisible())) await t.click(edit);
      await t.type(
        body,
        'Une facture part le 1er de chaque mois pour le mois écoulé. Elle est envoyée par e-mail en PDF, et reste téléchargeable dans l’espace client.',
      );
      await shot(page, 'A4-page-en-edition');
      await t.click(page.getByRole('button', { name: 'Enregistrer' }));
      await t.wait(expect(page.locator('.p-body')).toContainText('1er de chaque mois'));
      await shot(page, 'A4-page-ecrite', true);
      t.done();
    }

    // T4b. Importer une spec qu'on a déjà, une fois une page écrite : où ?
    {
      const t = new Task(page, 'A', 'T4b', 'Importer un cahier des charges après une première page');
      fs.mkdirSync(path.join(app.repo, 'docs'), { recursive: true });
      fs.writeFileSync(
        path.join(app.repo, 'docs', 'SPEC.md'),
        '# Portail client\n\n## Facturation\n\n### Factures\n\nUne facture par mois.\n\n### Relances\n\nDeux relances par e-mail.\n\n## Compte\n\n### Connexion\n\nPar lien magique.\n',
      );
      await t.click(spaces.getByRole('button', { name: /Spécification/ }));
      await page.waitForTimeout(800);
      const offered = await page.locator('[data-candidate]').count();
      const importButtons = await page.getByRole('button', { name: /import/i }).count();
      t.note(`Spec existante proposée à l’import : ${offered} ; bouton d’import visible : ${importButtons}. L’import n’est offert que tant que la spec est vide.`);
      await shot(page, 'A4b-import-introuvable');
      t.done(offered > 0);
    }

    // T5a. Ouvrir une discussion avec les réglages d'une installation neuve : « Les agents peuvent piloter Escouade » est
    // éteint par défaut (mcp_enabled: false) ; l'agent de la discussion part sans les outils d'Escouade.
    {
      const t = new Task(page, 'A', 'T5a', 'Ouvrir une discussion (réglages par défaut)');
      await t.click(page.getByRole('button', { name: /Nouvelle discussion/ }));
      const dialog = page.getByRole('dialog', { name: 'Nouvelle discussion' });
      await t.read(dialog);
      await shot(page, 'A5-nouvelle-discussion', true);
      await t.type(dialog.getByRole('textbox').first(), 'Relance des adhésions [proposer:demo-api]');
      await t.click(dialog.getByRole('button', { name: 'Commencer' }));
      const panel = page.getByRole('complementary', { name: 'Ce qui ira dans la spec' });
      await t.wait(page.waitForTimeout(30_000));
      const proposed = await panel.locator('[data-page]').count();
      await t.read(page.locator('.discussion'));
      await shot(page, 'A5-discussion-sans-outils', true);
      t.note(`Après 30 s : ${proposed} proposition dans « Ce qui ira dans la spec ». L'agent est lancé avec --disallowedTools mcp__escouade, et rien ne le dit à l'écran.`);
      t.done(proposed > 0);
    }

    // T5b. Allumer « Les agents peuvent piloter Escouade » (Réglages › Agents), puis une nouvelle discussion, et verser.
    {
      const t = new Task(page, 'A', 'T5b', 'Allumer les outils des agents, rouvrir une discussion et verser');
      await t.click(page.getByRole('button', { name: 'Réglages (Ctrl+,)' }));
      const settings = page.getByRole('dialog', { name: 'Réglages' });
      await openSettingsPage(settings, 'Agents');
      t.clicks++;
      await t.click(settings.getByRole('switch', { name: 'Les agents peuvent piloter Escouade' }));
      await shot(page, 'A5-reglage-piloter-escouade');
      await closeSettings(settings);
      t.clicks += 2;
      await t.click(page.getByRole('button', { name: /Nouvelle discussion/ }));
      const dialog = page.getByRole('dialog', { name: 'Nouvelle discussion' });
      await t.type(dialog.getByRole('textbox').first(), 'Relance des adhésions, encore [proposer:demo-api]');
      await t.click(dialog.getByRole('button', { name: 'Commencer' }));
      const panel = page.getByRole('complementary', { name: 'Ce qui ira dans la spec' });
      await t.wait(expect(panel.locator('[data-page]').first()).toBeVisible({ timeout: 120_000 }));
      await page.waitForTimeout(1500);
      await t.read(panel);
      await shot(page, 'A5-discussion-propositions', true);
      await t.click(page.locator('.discussion').getByRole('button', { name: 'Verser dans la spec' }));
      await t.wait(expect(page.locator('button.disc', { hasText: 'encore' })).toContainText('Versé'));
      await shot(page, 'A5-verse');
      t.note('« Verser » écrit sur le disque ; « Synchroniser » partage : deux gestes pour que l’équipe le voie.');
      t.done();
    }

    // T6. Planifier : faire les tickets des changements de la spec.
    {
      const t = new Task(page, 'A', 'T6', 'Planifier les tickets des changements');
      await t.click(spaces.getByRole('button', { name: /Spécification/ }));
      const bar = page.locator('[data-plan-bar]');
      await t.wait(expect(bar).toBeVisible());
      await t.read(bar);
      await shot(page, 'A6-a-planifier', true);
      await t.click(bar.getByRole('button', { name: 'Planifier' }));
      const card = page.locator('section[data-plan]');
      await t.wait(expect(card).toBeVisible({ timeout: 120_000 }));
      await t.read(card);
      await shot(page, 'A6-planifie', true);
      await t.click(tabs.getByRole('button', { name: /^Kanban/ }));
      await page.waitForTimeout(800);
      await shot(page, 'A6-kanban');
      await t.click(tabs.getByRole('button', { name: /^Docs/ }));
      t.done();
    }

    // T3a. Lire et accepter une décision.
    {
      const t = new Task(page, 'A', 'T3a', 'Lire et accepter la décision proposée');
      await t.click(spaces.getByRole('button', { name: /Décisions/ }));
      const row = page.locator('tr[data-state="proposed"]').first();
      await t.wait(expect(row).toBeVisible());
      await t.read(page.locator('aside.detail'));
      await shot(page, 'A3-decision-proposee', true);
      await t.click(page.locator('aside.detail').getByRole('button', { name: 'Accepter' }));
      await t.wait(expect(page.locator('tr[data-state="accepted"]').first()).toBeVisible());
      await shot(page, 'A3-decision-acceptee');
      t.done();
    }

    // T8a. Voir ce qui a changé dans la spec (ici, la discussion).
    {
      const t = new Task(page, 'A', 'T8a', 'Voir ce qui a changé dans la spec');
      await t.click(spaces.getByRole('button', { name: /Spécification/ }));
      const moved = page.locator('[data-moved]');
      await t.scrollTo(moved);
      await t.read(moved);
      await shot(page, 'A8-ce-qui-a-bouge');
      t.done();
    }

    // T7. Partager avec l'équipe.
    {
      const t = new Task(page, 'A', 'T7', 'Partager les docs avec l’équipe');
      const sync = page.locator('[data-docs-sync]').first();
      await t.read(sync);
      await shot(page, 'A7-a-partager', true);
      await t.click(sync.getByRole('button', { name: 'Synchroniser' }));
      const all = page.getByRole('button', { name: 'Tout partager' });
      if (await all.isVisible({ timeout: 3000 }).catch(() => false)) {
        await shot(page, 'A7-partager-aussi-le-code');
        await t.read(page.getByRole('dialog'));
        await t.click(all);
        t.note('« Partager aussi le code ? » s’ouvre : les docs vivent sur la branche du code.');
      }
      await t.wait(expect(sync).toContainText('à jour', { timeout: 60_000 }));
      await shot(page, 'A7-partage');
      const pushed = execFileSync('git', ['--git-dir', remote, 'log', '--format=%s', '-3', 'main'], { encoding: 'utf8' });
      t.note(`Sur le remote : ${pushed.trim().split('\n').join(' | ')}`);
      t.done();
    }

    // T4c. Importer une spec existante dans un autre projet, encore vide.
    {
      const portail = path.join(app.root, 'portail');
      fs.mkdirSync(path.join(portail, 'docs'), { recursive: true });
      git(portail, 'init', '-q', '-b', 'main');
      git(portail, 'config', 'user.email', 'e2e@test');
      git(portail, 'config', 'user.name', 'e2e');
      fs.copyFileSync(path.join(app.repo, 'docs', 'SPEC.md'), path.join(portail, 'docs', 'SPEC.md'));
      fs.writeFileSync(path.join(portail, 'README.md'), '# Portail\n');
      git(portail, 'add', '-A');
      git(portail, 'commit', '-qm', 'init');
      await addProject(page, portail, { firstAgent: false });
      const t = new Task(page, 'A', 'T4c', 'Importer la spec qu’un projet a déjà');
      await t.click(tabs.getByRole('button', { name: /^Docs/ }));
      const cand = page.locator('[data-candidate="docs/SPEC.md"]');
      await t.wait(expect(cand).toBeVisible());
      await t.read(page.locator('.docs'));
      await shot(page, 'A4c-spec-trouvee');
      await t.click(cand.getByRole('button', { name: 'Voir le découpage' }));
      const dialog = page.getByRole('dialog', { name: 'Importer docs/SPEC.md' });
      await t.read(dialog);
      await shot(page, 'A4c-decoupage', true);
      await t.click(dialog.getByRole('button', { name: /^Importer \d+ pages?$/ }));
      await t.wait(expect(dialog).toBeHidden());
      await t.wait(expect(page.getByRole('list', { name: 'Sujets de la spécification' })).toBeVisible());
      await shot(page, 'A4c-importee', true);
      t.done();
    }
  });
});

test.describe('B — un clone d’Escouade', () => {
  test.use({
    preStart: {
      run: (root: string) => {
        const clone = path.join(root, 'escouade');
        if (!fs.existsSync(clone)) {
          execFileSync('git', ['clone', '-q', '--depth', '400', '--branch', 'release/2.3', `file:///${WORKTREE.replace(/\\/g, '/')}`, clone], {
            stdio: 'pipe',
          });
          git(clone, 'checkout', '-q', '-b', 'main');
          git(clone, 'config', 'user.email', 'e2e@test');
          git(clone, 'config', 'user.name', 'e2e');
        }
        return { theme: 'dark' };
      },
    },
  });

  test('l’usage au quotidien', async ({ app }) => {
    test.setTimeout(900_000);
    const { page } = app;
    await start(page);
    const clone = path.join(app.root, 'escouade');
    await addProject(page, clone, { firstAgent: false });
    await still(page);
    await page.evaluate(() => document.fonts.ready);
    const tabs = page.getByRole('group', { name: 'Vue du projet' });
    const spaces = page.getByRole('region', { name: 'Espaces des docs' });

    // T1. Comprendre ce qu'on a devant soi.
    {
      const t = new Task(page, 'B', 'T1', 'Comprendre ce que contient Docs');
      await t.click(tabs.getByRole('button', { name: /^Docs/ }));
      const map = page.getByRole('list', { name: 'Sujets de la spécification' });
      await t.wait(expect(map).toBeVisible({ timeout: 60_000 }));
      await page.waitForTimeout(1500);
      await t.read(page.locator('.docs-side'));
      await shot(page, 'B1-carte-des-sujets', true);
      const m = await page.evaluate(() => {
        const main = document.querySelector('.docs .main') as HTMLElement | null;
        const tree = document.querySelector('nav.tree') as HTMLElement | null;
        const scroller = (el: HTMLElement | null) => {
          let s = el;
          while (s && !(s.scrollHeight > s.clientHeight + 4)) s = s.parentElement;
          return s;
        };
        const sm = scroller(main);
        const st = scroller(tree);
        return {
          sujets: document.querySelectorAll('[data-subject-card]').length,
          titres: [...document.querySelectorAll('[data-subject-card] .c-title')].map((e) => e.textContent?.trim()),
          ecransCarte: sm ? Math.round((sm.scrollHeight / sm.clientHeight) * 10) / 10 : 1,
          ecransArbre: st ? Math.round((st.scrollHeight / st.clientHeight) * 10) / 10 : 1,
          pagesArbre: document.querySelectorAll('nav.tree [data-page]').length,
        };
      });
      t.note(`Carte : ${JSON.stringify(m)}`);
      for (const card of await page.locator('[data-subject-card]').all()) await t.read(card);
      const moved = page.locator('[data-moved]');
      await t.scrollTo(moved);
      await shot(page, 'B1-carte-bas');
      t.done();
    }

    // T2. Trouver une info : combien de temps une session de l'API distante est-elle gardée ?
    {
      const t = new Task(page, 'B', 'T2', 'Trouver une info (durée d’une session de l’API distante)');
      const searchFields = await page.locator('.docs input[type="search"], .docs input[placeholder*="echerch"]').count();
      t.note(`Champs de recherche dans la spécification : ${searchFields}.`);
      await t.click(page.getByRole('button', { name: /Ouvrir le sujet .*distance/i }));
      await page.waitForTimeout(800);
      await shot(page, 'B2-sujet-ouvert');
      await t.click(page.getByRole('navigation', { name: 'Pages de la spécification' }).getByRole('button', { name: /API distante/ }));
      await page.waitForTimeout(800);
      await shot(page, 'B2-page-api-distante', true);
      const target = page.getByText('Une session est gardée 15 minutes', { exact: false }).first();
      const n = await t.scrollTo(target);
      await t.read(target);
      t.note(`Écrans défilés jusqu’à la phrase : ${n}.`);
      const words = await page.locator('.p-body').innerText().then((s) => s.split(/\s+/).length);
      t.note(`La page fait ${words} mots.`);
      // Un lecteur parcourt les écrans au-dessus pour trouver la bonne section : comptés dans les défilements.
      await target.evaluate((el) => ((el as HTMLElement).style.outline = '2px solid #e5a50a'));
      await shot(page, 'B2-phrase-trouvee');
      t.done();
    }

    // T2b. « Demander à la spec » : la seule recherche, par un agent.
    {
      const t = new Task(page, 'B', 'T2b', 'Chercher par « Demander à la spec »');
      await t.click(page.getByRole('button', { name: 'Demander à la spec' }));
      const dialog = page.getByRole('dialog', { name: 'Nouvelle discussion' });
      await t.read(dialog);
      await shot(page, 'B2b-demander-a-la-spec');
      t.note('Une question à la spec lance un agent (des tokens, un harness, un modèle) : il n’y a pas de champ de recherche.');
      await page.keyboard.press('Escape');
      if (await dialog.isVisible().catch(() => false)) await dialog.getByRole('button', { name: 'Annuler' }).click();
      t.done();
    }

    // T3. Lire et chercher une décision : pourquoi l'index du code a-t-il quitté les vecteurs ? (la n° 5)
    {
      const t = new Task(page, 'B', 'T3', 'Retrouver la décision qui a retiré les vecteurs de l’index du code (n° 5)');
      const t0 = Date.now();
      await t.click(spaces.getByRole('button', { name: /Décisions/ }));
      await t.wait(expect(page.locator('table tbody tr').first()).toBeVisible({ timeout: 60_000 }));
      t.note(`Registre affiché en ${Date.now() - t0} ms.`);
      await shot(page, 'B3-registre', true);
      const m = await page.evaluate(() => {
        const rows = document.querySelectorAll('table tbody tr').length;
        let s = document.querySelector('table') as HTMLElement | null;
        while (s && !(s.scrollHeight > s.clientHeight + 4)) s = s.parentElement;
        return { lignes: rows, ecrans: s ? Math.round((s.scrollHeight / s.clientHeight) * 10) / 10 : 1, champs: document.querySelectorAll('.docs input').length };
      });
      t.note(`Registre : ${JSON.stringify(m)}`);
      const row = page.locator('tr[data-decision="5"]');
      const n = await t.scrollTo(row);
      t.note(`Écrans défilés jusqu’à la n° 5 : ${n}.`);
      await t.click(row.locator('button.pick'));
      await t.read(page.locator('aside.detail'));
      await shot(page, 'B3-decision-5', true);
      t.done();
    }

    // T3b. Chercher une décision par un mot (« voiture ») : aucun champ.
    {
      const t = new Task(page, 'B', 'T3b', 'Chercher les décisions qui parlent de la voiture');
      const fields = await page.locator('.docs input').count();
      await t.click(page.getByRole('button', { name: 'Filtrer les décisions par état' }));
      await shot(page, 'B3b-filtre-par-etat');
      await page.keyboard.press('Escape');
      await page.mouse.click(700, 120);
      const hits = await page.locator('tr', { hasText: /voiture|CarPlay|Android Auto/i }).count();
      t.note(`Champs de recherche : ${fields}. Le seul filtre est l’état. Décisions dont le titre parle de la voiture : ${hits}, à trouver à l’œil parmi 474.`);
      t.done(false);
    }

    // T8. Voir ce qu'un agent a changé dans la spec : le ticket ESC-733.
    {
      const t = new Task(page, 'B', 'T8', 'Voir ce que le ticket ESC-733 a changé dans la spec');
      const row = page.locator('tr', { hasText: 'Ticket ESC-733' }).first();
      const exists = await row.count();
      if (exists) {
        const n = await t.scrollTo(row);
        t.note(`Décision d’ESC-733 dans le registre : ${n} écrans de défilement.`);
        await t.click(row.locator('button.pick'));
        await t.read(page.locator('aside.detail'));
        await shot(page, 'B8-decision-esc-733', true);
      } else t.note('Aucune décision d’ESC-733 dans le registre.');
      await t.click(spaces.getByRole('button', { name: /Spécification/ }));
      const back = page.getByRole('button', { name: 'Carte des sujets' });
      if (await back.isVisible().catch(() => false)) await t.click(back);
      const moved = page.locator('[data-moved]');
      await t.scrollTo(moved);
      await t.read(moved);
      await shot(page, 'B8-ce-qui-a-bouge');
      t.done(exists > 0);
    }

    // T9. Les documents, et leur recherche par le sens.
    {
      const t = new Task(page, 'B', 'T9', 'Chercher dans les documents');
      await t.click(spaces.getByRole('button', { name: /Documents/ }));
      await page.waitForTimeout(800);
      await t.read(page.locator('.docs'));
      await shot(page, 'B9-documents', true);
      const search = page.getByPlaceholder('Un mot, une question…');
      if (await search.isVisible().catch(() => false)) {
        await t.type(search, 'mode voiture');
        await search.press('Enter');
        await page.waitForTimeout(2000);
        await shot(page, 'B9-recherche');
      } else t.note('Pas de champ de recherche tant qu’il n’y a aucun document.');
      t.done();
    }

    // T10. Partager : l'état de la synchronisation sur un vrai dépôt.
    {
      const t = new Task(page, 'B', 'T10', 'Lire l’état du partage des docs');
      await t.click(spaces.getByRole('button', { name: /Spécification/ }));
      const sync = page.locator('[data-docs-sync]').first();
      await t.read(sync);
      await shot(page, 'B10-synchronisation');
      t.done();
    }
  });
});

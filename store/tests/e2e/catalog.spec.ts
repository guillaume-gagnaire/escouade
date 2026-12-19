import { expect, test, type Page } from '@playwright/test';
import { seedCatalog } from '../fake/catalog.mjs';
import { e2eKeyId, FAKE_GITHUB } from '../fake/env';

// The public pages (STORE-4) on the built server, with plugins published straight into the base: the home page, the
// search, a plugin's page (its README rendered and cut down, its image copied, its permissions in words, its versions,
// where it comes from), « Signaler » without an account, an author's page and Escouade's own; compared to the
// validated preview (design/store/, #home, #search, #plugin) in both themes, at 1440, 1028 and 390 px.
const PREVIEW = new URL('../../../design/store/index.html', import.meta.url).href;
const SIZES = [
  [1440, 900],
  [1028, 779],
  [390, 844],
] as const;

test.skip(!process.env.DATABASE_URL, 'the public pages read the base of DATABASE_URL');
// One seed for the file: « Nouveaux » shows the newest of the base, which another worker's seed would be.
test.describe.configure({ mode: 'serial' });

let seeded: Awaited<ReturnType<typeof seedCatalog>>;
test.beforeAll(async () => {
  seeded = await seedCatalog({ own: true, keyId: e2eKeyId() });
});

/** What the eye compares between the store and the preview, by selector: sizes, weights, colors. */
async function measure(page: Page, sels: Record<string, string>) {
  return page.evaluate((sels) => {
    const out: Record<string, Record<string, string | number> | null> = {};
    for (const [k, sel] of Object.entries(sels)) {
      const el = document.querySelector(sel);
      if (!el) {
        out[k] = null;
        continue;
      }
      const s = getComputedStyle(el);
      out[k] = {
        size: s.fontSize,
        weight: s.fontWeight,
        color: s.color,
        bg: s.backgroundColor,
        border: s.borderTopColor,
        radius: s.borderTopLeftRadius,
        height: Math.round(el.getBoundingClientRect().height),
      };
    }
    return out;
  }, sels);
}

const LOOKS = {
  home: {
    path: '/',
    sels: {
      find: '.bigfind',
      chip: '.cats .chip',
      head: '.section-head .h2',
      rowName: '.row .name b',
      rowDesc: '.row .desc',
      rowMeta: '.row .meta',
      tile: '.row .tile',
      publish: '.publish',
    },
  },
  search: {
    path: '/search?cat=notifications&q=attend',
    sels: {
      opt: '.filters .opt',
      on: '.filters .opt.on',
      h3: '.filters h3',
      q: '.results-head .q',
      sort: '.sort',
      count: '.count',
      rowName: '.results .row .name b',
      side: '.results .row .side',
      mark: '.row mark',
    },
  },
  plugin: {
    path: '',
    sels: {
      title: '.plug-head h1',
      line: '.plug-head .line',
      desc: '.plug-head .desc',
      open: '.plug-head .act .btn.primary',
      tab: '.tabs a.on',
      perm: '.perm',
      strong: '.perm.strong',
      h3: '.aside h3',
      chain: '.chain .v',
      facts: '.facts dt',
      report: '.report',
    },
  },
} as const;

for (const scheme of ['dark', 'light'] as const)
  for (const [name, look] of Object.entries(LOOKS))
    test(`${name} looks like the preview (${scheme})`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await page.goto(`${PREVIEW}${scheme === 'light' ? '?theme=light' : ''}#${name}`);
      const preview = await measure(page, look.sels);
      const path = name === 'plugin' ? `/plugins/${seeded.ids.slack}` : look.path;
      await page.goto(path);
      const store = await measure(page, look.sels);
      for (const k of Object.keys(look.sels)) {
        expect(store[k], `${k} is on the page`).not.toBeNull();
        expect(preview[k], `${k} is in the preview`).not.toBeNull();
        // A tile's hue is drawn from its plugin's id: its colors are not the preview's plugin's.
        for (const p of ['size', 'weight', 'color', 'bg', 'border', 'radius'] as const)
          if (!(k === 'tile' && p !== 'size' && p !== 'radius' && p !== 'weight')) expect(store[k]![p], `${k} ${p}`).toBe(preview[k]![p]);
      }
    });

for (const [w, h] of SIZES)
  test(`the public pages hold in ${w} px, without scrolling sideways`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: h });
    for (const path of [
      '/',
      '/search?q=slack',
      `/plugins/${seeded.ids.slack}`,
      `/plugins/${seeded.ids.slack}?tab=versions`,
      `/authors/${seeded.login}`,
      '/plugins/dev.escouade.github',
      `/plugins/${seeded.ids.slack}/report`,
    ]) {
      await page.goto(path);
      const wide = await page.evaluate(() => document.documentElement.scrollWidth);
      expect(wide, path).toBeLessThanOrEqual(w);
    }
  });

test('the home page lists the categories, Escouade’s own among the verified, and the new plugins', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('.cats .chip').first()).toContainText('Harness');
  await expect(page.locator('.cats')).toContainText('Sources du Kanban');
  await expect(page.locator('.cats')).toContainText('Hébergeurs de code');
  // The verified first: signed by the review, Escouade's own as anyone's.
  await expect(page.locator('.rows .row').first()).toContainText('Vérifié par Escouade');
  await expect(page.locator('.rows')).toContainText('GitHub');
  // The new ones, newest first: the seeded plugins are dated a few minutes back, so a plugin another test publishes
  // meanwhile comes before them; the page is compared with what the store says is the newest.
  const fresh = ((await (await page.request.get('/api/catalog/home')).json()) as { fresh: { name: { fr: string } }[] }).fresh;
  await expect(page.locator('.mini').first().locator('b').first()).toHaveText(fresh[0]!.name.fr);
  // The search of the hero leads to the page of the search.
  await page.locator('.bigfind input').fill('téléphone');
  await page.locator('.bigfind input').press('Enter');
  await expect(page).toHaveURL(/\/search\?q=t%C3%A9l%C3%A9phone/);
  await expect(page.locator('.results')).toContainText(`ntfy ${seeded.run}`);
});

test('the search ignores accents and case, marks what it found, and filters by links', async ({ page }) => {
  await page.goto(`/search?q=TELEPHONE+${seeded.run}`);
  await expect(page.locator('.results .row')).toHaveCount(1);
  await expect(page.locator('.results .row mark', { hasText: 'téléphone' })).toHaveCount(1);
  await page.goto(`/search?q=${seeded.run}`);
  await expect(page.locator('.results .row')).toHaveCount(3);
  await page.locator('.filters .opt', { hasText: 'Sans programme' }).click();
  await expect(page).toHaveURL(/noprog=1/);
  await expect(page.locator('.results .row')).toHaveCount(2);
  await page.locator('.filters .opt', { hasText: 'Thèmes' }).click();
  await expect(page.locator('.results .row')).toHaveCount(1);
  await expect(page.locator('.results .row')).toContainText(`Nord ${seeded.run}`);
  await expect(page.locator('.filters .opt[aria-checked="true"]')).toHaveText('Sans programme');
  await page.locator('.filters .opt', { hasText: 'Vérifiés seulement' }).click();
  await expect(page.locator('.none')).toContainText('Aucun plugin ne répond');
  // « / » puts the cursor in the page's search.
  await page.goto('/search');
  // The shortcut is the header's, listened once it is mounted, when Nuxt has hydrated the page: some milliseconds
  // after `load`, where goto returns. A « / » pressed in between reaches no listener: the test raced the hydration
  // (it lost 3 times in 5 on Nuxt 4.6.4 too, measured), and lost it each time in the CI on Nuxt 4.7 (ESC-36).
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (document.querySelector('#__nuxt') as { __vue_app__?: { $nuxt?: { isHydrating?: boolean } } } | null)?.__vue_app__?.$nuxt
            ?.isHydrating === false,
      ),
    )
    .toBe(true);
  await page.keyboard.press('/');
  await expect(page.locator('.results-head input[name=q]')).toBeFocused();
});

test('a plugin’s page shows its README cut down, its copied image, its permissions in words and where it comes from', async ({
  page,
  request,
}) => {
  const violations: string[] = [];
  page.on('console', (m) => /Content Security Policy|Refused to/i.test(m.text()) && violations.push(m.text()));
  await page.goto(`/plugins/${seeded.ids.slack}`);
  await expect(page.locator('.plug-head h1')).toContainText(`Slack ${seeded.run}`);
  await expect(page.locator('.plug-head')).toContainText('En revue');
  await expect(page.locator('.plug-head .line')).toContainText(seeded.login);
  await expect(page.getByRole('link', { name: 'Ouvrir dans Escouade' })).toHaveAttribute('href', `escouade://plugin/${seeded.ids.slack}`);
  // Escouade open in a browser on a server (BC-4, ESC-715): the link does not reach it; the identifier, copied, finds it there.
  await expect(page.getByRole('button', { name: 'Copier l’identifiant' })).toBeVisible();
  await expect(page.locator('.plug-head .act')).toContainText('installe-le depuis sa vue Plugins (Store)');
  const md = page.locator('.readme .md');
  await expect(md).toContainText('Quand un ticket passe À tester');
  // The traps: nothing that runs, styles or tracks survived; the page is whole and nothing ran.
  expect(await md.locator('script, style, iframe, [onerror], [style]').count()).toBe(0);
  expect(await page.evaluate(() => (window as unknown as { __pwned?: unknown }).__pwned)).toBeUndefined();
  await expect(page.locator('body')).toBeVisible();
  expect(await md.locator('a[href^="javascript"]').count()).toBe(0);
  // A link to a page of its documentation opens its tab on the store (ESC-366).
  await expect(md.locator('a', { hasText: 'la doc' })).toHaveAttribute('href', '?tab=docs&page=docs%2Fsetup.md');
  // The image of the repository, copied on the store; the tracker's dropped.
  const img = md.locator('img');
  await expect(img).toHaveCount(1);
  const src = (await img.getAttribute('src'))!;
  expect(src).toMatch(/^\/files\/[0-9a-f]{64}\.png$/);
  const file = await request.get(src);
  expect(file.status()).toBe(200);
  expect(file.headers()['content-type']).toBe('image/png');
  expect(file.headers()['cache-control']).toContain('immutable');
  expect((await request.get('/files/..%2f..%2fpackage.json')).status()).toBe(404);
  expect(await page.locator('img[src*="tracker"]').count()).toBe(0);
  // Its permissions in words, the strongest first; where it comes from.
  await expect(page.locator('.perm').first()).toContainText('Lance un programme sur ton ordinateur, avec tes droits');
  await expect(page.locator('.aside')).toContainText('Se connecte à hooks.slack.com');
  await expect(page.locator('.aside')).toContainText('Garde un secret : Adresse du webhook');
  await expect(page.locator('.chain')).toContainText(`github.com/${seeded.login}/escouade-slack`);
  await expect(page.locator('.chain')).toContainText('v1.2.0 →');
  await expect(page.locator('.chain')).toContainText('Pas encore signée');
  await expect(page.locator('.facts')).toContainText(seeded.ids.slack);
  // The tabs: its documentation pages, its versions.
  await page.locator('.tabs a', { hasText: 'Documentation' }).click();
  await expect(page.locator('.readme .md')).toContainText('Le salon par projet.');
  await page.locator('.tabs a', { hasText: 'Versions' }).click();
  await expect(page.locator('.versions tbody tr')).toHaveCount(2);
  await expect(page.locator('.versions tbody tr').first()).toContainText('v1.2.0');
  expect(violations).toEqual([]);
});

test('the nonce marks Nuxt’s scripts only, never a tag in the page’s body', async ({ request }) => {
  const res = await request.get(`/plugins/${seeded.ids.slack}`);
  const html = await res.text();
  const nonce = /'nonce-([^']+)'/.exec(res.headers()['content-security-policy']!)![1]!;
  const app = html.slice(
    html.indexOf('<div id="__nuxt">'),
    html.indexOf('<div id="teleports">') > 0 ? html.indexOf('<div id="teleports">') : html.lastIndexOf('</div>'),
  );
  expect(app).toContain('Quand un ticket passe');
  expect(app).not.toContain('nonce=');
  expect(app).not.toMatch(/<script|<style/i);
  // Nuxt's own scripts carry it.
  expect(html).toContain(`<script nonce="${nonce}"`);
});

test('a README in the visitor’s language, the other one otherwise', async ({ page }) => {
  await page.goto(`/plugins/${seeded.ids.ntfy}`);
  await expect(page.locator('.readme .md')).toContainText('En français.');
  await page.goto(`/en/plugins/${seeded.ids.ntfy}`);
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page.locator('.readme .md')).toContainText('In English.');
  await expect(page.locator('.aside')).toContainText('Connects to ntfy.sh');
  await page.goto(`/en/plugins/${seeded.ids.nord}`);
  await expect(page.locator('.aside')).toContainText('Asks for nothing');
});

test('the documentation pages of docs/fr and docs/en in the visitor’s language, the other one otherwise (ESC-366)', async ({
  page,
  request,
}) => {
  const md = page.locator('.readme .md');
  const pages = page.locator('.doc-pages a');
  // In French: its two pages, in the order of their names, the second titled by its file's name.
  await page.goto(`/plugins/${seeded.ids.ntfy}?tab=docs`);
  await expect(page.locator('.tabs a.on')).toContainText('2');
  await expect(pages).toHaveText(['Installer', 'regler']);
  await expect(md).toContainText('Abonne-toi au sujet.');
  await expect(md).toHaveAttribute('lang', 'fr');
  const src = (await md.locator('img').getAttribute('src'))!;
  expect(src).toMatch(/^\/files\/[0-9a-f]{64}\.png$/);
  expect((await request.get(src)).status()).toBe(200);
  // A link to the other page stays on the store, in its tab.
  await md.getByRole('link', { name: 'règle-le' }).click();
  // The router writes the path's slashes as they are, a link encodes them: both name the same page.
  await expect(page).toHaveURL(/[?&]page=docs(?:%2F|\/)fr(?:%2F|\/)02-regler\.md/);
  await expect(md).toContainText('Le sujet par projet.');
  await expect(pages.nth(1)).toHaveClass(/on/);
  // In English: its one page, and the same image.
  await page.goto(`/en/plugins/${seeded.ids.ntfy}?tab=docs`);
  await expect(page.locator('.doc-pages')).toHaveCount(0);
  await expect(md).toContainText('Subscribe to the topic.');
  await expect(md).toHaveAttribute('lang', 'en');
  await expect(md.locator('img')).toHaveAttribute('src', src);
  // A page asked by its address shows with those of its language.
  await page.goto(`/en/plugins/${seeded.ids.ntfy}?tab=docs&page=${encodeURIComponent('docs/fr/02-regler.md')}`);
  await expect(md).toContainText('Le sujet par projet.');
  await expect(pages).toHaveText(['Installer', 'regler']);
  // A documentation without the visitor's language: the other one's, as a README.
  await page.goto(`/en/plugins/${seeded.ids.nord}?tab=docs`);
  await expect(md).toContainText('Seize couleurs.');
  await expect(md).toHaveAttribute('lang', 'fr');
  // A folder without languages, as before: its page, in both.
  await page.goto(`/en/plugins/${seeded.ids.slack}?tab=docs`);
  await expect(md).toContainText('Le salon par projet.');
});

test('« Signaler » takes a report without an account, and acknowledges it by e-mail', async ({ page, request }) => {
  await page.goto(`/plugins/${seeded.ids.slack}`);
  await page.getByRole('link', { name: 'Signaler ce plugin' }).click();
  await expect(page).toHaveURL(new RegExp(`/plugins/${seeded.ids.slack.replace(/\./g, '\\.')}/report$`));
  await page.getByLabel('Permissions trompeuses').check();
  await page.getByLabel('Version').selectOption('1.1.0');
  await page.getByLabel('Explique ce que tu as vu').fill('Le programme lit ~/.ssh alors que rien ne le dit dans ses permissions.');
  const email = `rapport-${seeded.run}@exemple.dev`;
  await page.getByLabel('Ton adresse e-mail').fill(email);
  await page.getByLabel(/bonne foi/).check();
  await page.getByRole('button', { name: 'Envoyer le signalement' }).click();
  await expect(page.locator('.notice.ok')).toContainText('reçu');
  await expect
    .poll(
      async () =>
        ((await (await fetch(`${FAKE_GITHUB}/_fake/state`)).json()) as { mails: { to: string[]; raw: string }[] }).mails.find((m) =>
          m.to.includes(email),
        )?.raw ?? '',
    )
    .toContain('Permissions trompeuses');
  // The acknowledgement goes to an address nobody verified: it holds nothing the plugin's author wrote (ESC-953).
  const ack = ((await (await fetch(`${FAKE_GITHUB}/_fake/state`)).json()) as { mails: { to: string[]; raw: string }[] }).mails
    .find((m) => m.to.includes(email))!
    .raw.replace(/=\r?\n/g, '');
  expect(ack).not.toContain(`Slack ${seeded.run}`);
  expect(ack).not.toContain(seeded.ids.slack);
  // The page says that a report is open, not who sent it.
  await page.goto(`/plugins/${seeded.ids.slack}`);
  await expect(page.locator('.aside')).toContainText('1 signalement ouvert');
  await expect(page.locator('body')).not.toContainText(email);
  // A report without the statement of good faith, or from another site, is refused.
  const form = { plugin: seeded.ids.slack, lang: 'fr', reason: 'other', details: 'x'.repeat(40), email };
  const noFaith = await request.post('/api/reports', { form, headers: { origin: new URL(page.url()).origin }, maxRedirects: 0 });
  expect(noFaith.headers().location).toContain('notice=faith');
  const elsewhere = await request.post('/api/reports', {
    form: { ...form, faith: 'yes' },
    headers: { origin: 'https://evil.example' },
    maxRedirects: 0,
  });
  expect(elsewhere.status()).toBe(403);
  // One address, a new e-mail each time: past its cap, the form says so, and no report is filed (ESC-953). An address
  // of its own, behind the proxy as the store reads it, so that nothing else of the run shares its window.
  const from = { origin: new URL(page.url()).origin, 'x-forwarded-for': `198.51.100.${1 + Math.floor(Math.random() * 250)}` };
  const notices: string[] = [];
  for (let i = 0; i < 11; i++) {
    const res = await request.post('/api/reports', {
      form: { ...form, email: `autre-${i}-${seeded.run}@exemple.dev` },
      headers: from,
      maxRedirects: 0,
    });
    notices.push(new URL(res.headers().location!, 'http://x').searchParams.get('notice')!);
  }
  expect(notices.slice(0, 10)).toEqual(Array(10).fill('faith'));
  expect(notices[10]).toBe('too-many');
});

test('an author’s page lists their plugins; Escouade’s own have theirs, with the mark « Escouade »', async ({ page }) => {
  await page.goto(`/authors/${seeded.login}`);
  await expect(page.locator('.page-title')).toContainText(seeded.login);
  await expect(page.locator('.rows .row')).toHaveCount(3);
  await expect(page.getByRole('link', { name: 'Son profil GitHub' })).toHaveAttribute('href', `https://github.com/${seeded.login}`);
  // Initials, never an image from GitHub: the only images are the plugins' icons, from the store itself.
  for (const src of await page.locator('img').evaluateAll((all) => all.map((i) => i.getAttribute('src'))))
    expect(src).toMatch(/^\/files\/[0-9a-f]{64}\.png$/);
  await page.goto('/plugins/dev.escouade.github');
  // A line of the store like any, its version and its seal, under the mark « Escouade » rather than its account.
  await expect(page.locator('.plug-head .line a.me')).toHaveText('Escouade');
  await expect(page.locator('.plug-head')).toContainText('Vérifié par Escouade');
  await expect(page.locator('.plug-head')).toContainText('v2.2.0');
  await expect(page.locator('.aside')).toContainText('api.github.com');
  await expect(page.getByRole('link', { name: 'Ouvrir dans Escouade' })).toHaveAttribute('href', 'escouade://plugin/dev.escouade.github');
  await page.locator('.plug-head .line a.me').click();
  await expect(page).toHaveURL(/\/authors\/escouade$/);
  await expect(page.locator('.rows .row', { hasText: 'Jira' })).toContainText('Escouade');
  expect((await page.goto('/plugins/dev.nobody.nothing'))?.status()).toBe(404);
  expect((await page.goto('/en/authors/nobody-at-all-here'))?.status()).toBe(404);
});

for (const scheme of ['dark', 'light'] as const)
  test(`a plugin’s icon takes its letters’ place on every page, from the store itself; without one, the letters (${scheme})`, async ({
    page,
  }) => {
    const violations: string[] = [];
    page.on('console', (m) => /Content Security Policy|Refused to/i.test(m.text()) && violations.push(m.text()));
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto(`${PREVIEW}${scheme === 'light' ? '?theme=light' : ''}#search`);
    const preview = await measure(page, { tile: '.row .tile' });
    const nord = `Nord ${seeded.run}`;
    const ntfy = `ntfy ${seeded.run}`;
    for (const path of [`/search?q=${seeded.run}`, `/authors/${seeded.login}`, `/en/search?q=${seeded.run}`]) {
      await page.goto(path);
      const row = page.locator('.row', { hasText: nord }).first();
      const img = row.locator('.tile img');
      await expect(img, path).toHaveAttribute('src', /^\/files\/[0-9a-f]{64}\.png$/);
      await expect.poll(() => img.evaluate((i: HTMLImageElement) => i.complete && i.naturalWidth), path).toBe(256);
      expect(await row.locator('.tile').textContent()).toBe('');
      // The same size and corners as a tile of letters, as the preview draws it.
      const tile = await row.locator('.tile').evaluate((el) => ({
        radius: getComputedStyle(el).borderTopLeftRadius,
        height: Math.round(el.getBoundingClientRect().height),
      }));
      expect(tile).toEqual({ radius: preview.tile!.radius, height: preview.tile!.height });
      // Without an icon, its two letters on its hue.
      const plain = page.locator('.row', { hasText: ntfy }).first().locator('.tile');
      await expect(plain).toHaveText('nt');
      expect(await plain.locator('img').count()).toBe(0);
    }
    // The plugin's page, its large tile at 256 px; the home page's small tiles at 64 px.
    await page.goto(`/plugins/${seeded.ids.nord}`);
    await expect(page.locator('.plug-head .tile img')).toHaveAttribute('src', /^\/files\/[0-9a-f]{64}\.png$/);
    await expect.poll(() => page.locator('.plug-head .tile img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(256);
    await page.goto(`/plugins/${seeded.ids.slack}`);
    expect(await page.locator('.plug-head .tile img').count()).toBe(0);
    await page.goto('/');
    const small = page.locator('a', { hasText: nord }).locator('.tile.sm img').first();
    if (await small.count()) await expect.poll(() => small.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(64);
    expect(violations).toEqual([]);
  });

test('an icon is served by the store under its SHA-256, immutable, as an image and nothing else', async ({ page, request }) => {
  await page.goto(`/plugins/${seeded.ids.nord}`);
  const src = (await page.locator('.plug-head .tile img').getAttribute('src'))!;
  const r = await request.get(src);
  expect(r.status()).toBe(200);
  expect(r.headers()['content-type']).toBe('image/png');
  expect(r.headers()['cache-control']).toBe('public, max-age=31536000, immutable');
  expect(r.headers()['content-security-policy']).toBe("default-src 'none'; sandbox");
  const { createHash } = await import('node:crypto');
  expect(
    `/files/${createHash('sha256')
      .update(await r.body())
      .digest('hex')}.png`,
  ).toBe(src);
});

for (const scheme of ['dark', 'light'] as const)
  test(`Escouade’s own show their brand where its rules allow it, else their category’s glyph (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/plugins/dev.escouade.github');
    const github = page.locator('.plug-head .tile.brand.github');
    await expect(github.locator('svg path')).toHaveCount(1);
    // GitHub's mark in white or in black only, never recoloured.
    expect(await github.evaluate((el) => getComputedStyle(el).color)).toBe(scheme === 'dark' ? 'rgb(255, 255, 255)' : 'rgb(0, 0, 0)');
    await page.goto('/plugins/dev.escouade.jira');
    await expect(page.locator('.plug-head .tile.glyph.source svg path')).toHaveCount(2);
    await page.goto('/plugins/dev.escouade.claude-code');
    await expect(page.locator('.plug-head .tile.glyph.harness')).toBeVisible();
    await page.goto('/authors/escouade');
    // Their tiles on their rows too: a brand's or a glyph's, drawn, never an image.
    await expect(page.locator('.rows .row', { hasText: 'GitHub' }).locator('.tile.brand')).toBeVisible();
    await expect(page.locator('.rows .row', { hasText: 'Jira' }).locator('.tile.glyph')).toBeVisible();
    await expect(page.locator('.rows .row', { hasText: 'Claude Code' }).locator('.tile.glyph')).toBeVisible();
  });

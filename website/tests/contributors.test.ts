import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { CATALOGS } from '../app/data/catalogs';
import {
  AVATAR_SIZE,
  CONTRIBUTORS,
  EXCLUDED,
  MAINTAINER,
  SET_ASIDE,
  avatarOf,
  contributorsPath,
  issueOf,
  profileOf,
  pullOf,
} from '../app/data/contributors';
import type { Lang } from '../app/data/language';
import { pagePath } from '../app/data/privacy';
import { REPO, SITE } from '../app/data/site';
import { escapeText, headOf, tags } from './helpers';

const OUT = new URL('../.output/public/', import.meta.url);
const PUBLIC = new URL('../public/', import.meta.url);
const BASE = '/';
const LANGS: Lang[] = ['fr', 'en'];

const read = (path: string) => {
  const file = new URL(`${path.replace(/^\//, '')}index.html`, OUT);
  if (!existsSync(file)) throw new Error(`${path}index.html : génère d’abord le site (npm run generate)`);
  return readFileSync(file, 'utf8');
};
const footerOf = (html: string) => html.match(/<footer class="foot[\s\S]*?<\/footer>/)?.[0] ?? '';

describe('the list of the contributors', () => {
  it('gives each one a login, a name, numbers and a sentence in each language', () => {
    expect(CONTRIBUTORS.length).toBeGreaterThanOrEqual(3);
    for (const c of CONTRIBUTORS) {
      expect(c.login, c.login).toMatch(/^[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?$/);
      expect(c.name.trim(), c.login).not.toBe('');
      expect(c.pulls.length + c.issues.length, c.login).toBeGreaterThan(0);
      for (const n of [...c.pulls, ...c.issues]) expect(Number.isInteger(n) && n > 0, `${c.login} #${n}`).toBe(true);
      for (const lang of LANGS) {
        const s = c.text[lang];
        expect(s.trim(), `${c.login} ${lang}`).not.toBe('');
        expect(s, `${c.login} ${lang}`).toMatch(/\.$/);
        // The site's typography: curly apostrophes, no straight quotes.
        expect(s, `${c.login} ${lang}`).not.toMatch(/['"]/);
      }
      expect(c.text.fr, c.login).not.toBe(c.text.en);
    }
  });

  it('names everyone once, and credits each number once', () => {
    const logins = CONTRIBUTORS.map((c) => c.login.toLowerCase());
    expect(new Set(logins).size).toBe(logins.length);
    const numbers = CONTRIBUTORS.flatMap((c) => [...c.pulls, ...c.issues]);
    expect(new Set(numbers).size).toBe(numbers.length);
    for (const n of SET_ASIDE) expect(numbers, `#${n}`).not.toContain(n);
  });

  it('leaves out the maintainer, the bots and the AI co-authors', () => {
    expect(EXCLUDED).toContain(MAINTAINER);
    expect(EXCLUDED).toContain('claude');
    const excluded = EXCLUDED.map((e) => e.toLowerCase());
    for (const c of CONTRIBUTORS) {
      expect(excluded, c.login).not.toContain(c.login.toLowerCase());
      expect(c.login, c.login).not.toMatch(/\[bot\]$/i);
    }
  });

  it('has a photo of each, served by the site: a small WebP file', () => {
    for (const c of CONTRIBUTORS) {
      const file = new URL(avatarOf(c.login), PUBLIC);
      expect(existsSync(file), avatarOf(c.login)).toBe(true);
      const bytes = readFileSync(file);
      expect(bytes.subarray(0, 4).toString('latin1'), c.login).toBe('RIFF');
      expect(bytes.subarray(8, 12).toString('latin1'), c.login).toBe('WEBP');
      expect(bytes.length, c.login).toBeLessThan(40_000);
    }
    // No photo of someone who is no longer on the list.
    const files = readdirSync(new URL('contributors/', PUBLIC)).sort();
    expect(files).toEqual(CONTRIBUTORS.map((c) => avatarOf(c.login).replace('contributors/', '')).sort());
    expect(AVATAR_SIZE).toBeGreaterThanOrEqual(96);
    expect(AVATAR_SIZE).toBeLessThanOrEqual(160);
  });

  it('lives at the address the site gives its pages', () => {
    for (const lang of LANGS) expect(contributorsPath(lang)).toBe(pagePath('contributors', lang));
  });
});

describe.each(LANGS)('the page of the contributors (%s)', (lang) => {
  const path = contributorsPath(lang);
  const t = CATALOGS[lang].contributors;
  let html = '';
  let main = '';
  beforeAll(() => {
    html = read(path);
    main = html.match(/<main[\s\S]*<\/main>/)?.[0] ?? '';
  });

  it('is titled and described in its language, and points to its version in the other one', () => {
    expect(html).toContain(`<title>${escapeText(`${t.title} · Escouade`)}</title>`);
    expect(html).toMatch(new RegExp(`<html[^>]*lang="${lang}"`));
    expect(html.match(/<h1[^>]*>([\s\S]*?)<\/h1>/)?.[1]).toBe(escapeText(t.title));
    const links = tags(headOf(html), 'link').filter((l) => l.rel === 'alternate');
    expect(Object.fromEntries(links.map((l) => [l.hreflang, l.href]))).toEqual({
      fr: `${SITE}contributors/`,
      en: `${SITE}en/contributors/`,
      'x-default': `${SITE}contributors/`,
    });
  });

  it('shows a card for each: their photo, their name, their GitHub profile, their sentence and their numbers', () => {
    const imgs = tags(main, 'img');
    const hrefs = tags(main, 'a').map((a) => a.href);
    for (const c of CONTRIBUTORS) {
      const img = imgs.find((i) => i.src === `${BASE}${avatarOf(c.login)}`);
      expect(img, c.login).toBeDefined();
      expect(img!.alt, c.login).toBe(c.name);
      expect(Number(img!.width), c.login).toBeGreaterThan(0);
      expect(Number(img!.height), c.login).toBe(Number(img!.width));
      expect(main, c.login).toContain(escapeText(c.name));
      expect(main, c.login).toContain(`id="${c.login.toLowerCase()}"`);
      expect(hrefs, c.login).toContain(profileOf(c.login));
      expect(main, c.login).toContain(escapeText(c.text[lang]));
      for (const n of c.pulls) expect(hrefs, `${c.login} #${n}`).toContain(pullOf(n));
      for (const n of c.issues) expect(hrefs, `${c.login} #${n}`).toContain(issueOf(n));
    }
  });

  it('asks quietly to contribute, with the repository and its issues', () => {
    const hrefs = tags(main, 'a').map((a) => a.href);
    expect(main).toContain(escapeText(t.join.text));
    expect(hrefs).toContain(REPO);
    expect(hrefs).toContain(`${REPO}/issues`);
  });

  it('switches language to the same page', () => {
    const nav = html.match(/<nav[^>]*class="lang"[^>]*>[\s\S]*?<\/nav>/)?.[0] ?? '';
    expect(tags(nav, 'a').map((l) => l.href)).toEqual([`${BASE}contributors/?lang=fr`, `${BASE}en/contributors/`]);
  });

  it('is linked from the footer, of its own page, the home page and the documentation', () => {
    for (const page of [path, lang === 'en' ? '/en/' : '/', lang === 'en' ? '/en/docs/' : '/docs/']) {
      const links = tags(footerOf(read(page)), 'a');
      const link = links.find((a) => a.href === path);
      expect(link, page).toBeDefined();
    }
    expect(footerOf(html)).toContain(`>${escapeText(CATALOGS[lang].footer.contributors)}</a>`);
  });
});

describe.each(LANGS)('the row of the home page (%s)', (lang) => {
  let row = '';
  beforeAll(() => {
    const html = read(lang === 'en' ? '/en/' : '/');
    row = html.match(/<section[^>]*class="row"[\s\S]*?<\/section>/)?.[0] ?? '';
  });

  it('shows the photo of each, leading to their card on the page, and a link to the page', () => {
    const imgs = tags(row, 'img');
    const hrefs = tags(row, 'a').map((a) => a.href);
    expect(imgs).toHaveLength(CONTRIBUTORS.length);
    for (const c of CONTRIBUTORS) {
      const img = imgs.find((i) => i.src === `${BASE}${avatarOf(c.login)}`);
      expect(img, c.login).toMatchObject({ alt: c.name, width: '40', height: '40' });
      expect(hrefs, c.login).toContain(`${contributorsPath(lang)}#${c.login.toLowerCase()}`);
    }
    expect(hrefs).toContain(contributorsPath(lang));
    expect(row).toContain(escapeText(CATALOGS[lang].contributors.home.all));
  });
});

describe('the images of the site', () => {
  /** Every page the site generated. */
  const pages = (dir: URL): URL[] =>
    readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
      e.isDirectory()
        ? e.name === '_nuxt'
          ? []
          : pages(new URL(`${e.name}/`, dir))
        : e.name.endsWith('.html')
          ? [new URL(e.name, dir)]
          : [],
    );

  it('are all the site’s own files, with their text, width and height: no visitor’s request goes elsewhere', () => {
    const all = pages(OUT);
    expect(all.length).toBeGreaterThan(50);
    for (const file of all) {
      const html = readFileSync(file, 'utf8');
      for (const img of tags(html, 'img')) {
        const where = `${file.pathname}: ${img.src}`;
        expect(img.src, where).toMatch(/^\/(?!\/)/);
        expect(existsSync(new URL(decodeURI(img.src.slice(1)), OUT)), where).toBe(true);
        expect(img.alt, where).toBeDefined();
      }
      // Nor a picture drawn from GitHub's servers, by any other way.
      expect(html, file.pathname).not.toMatch(/avatars\.githubusercontent\.com|github\.com\/[\w-]+\.png/);
    }
    for (const lang of LANGS) {
      for (const img of tags(read(contributorsPath(lang)), 'img').filter((i) => i.src.includes('/contributors/'))) {
        expect(img.width && img.height, img.src).toBeTruthy();
      }
    }
    // Every page of the site, read while the other files run theirs.
  }, 30_000);
});

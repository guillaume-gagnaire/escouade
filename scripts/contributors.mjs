#!/usr/bin/env node
// The contributors of Escouade (website/app/data/contributors.ts), checked against GitHub at each release:
//
//   node scripts/contributors.mjs            reads GitHub, reports who or what is new, downloads the photos and
//                                            writes the README's section
//   node scripts/contributors.mjs --check    the same, writing nothing: fails when something is to add or to write
//   node scripts/contributors.mjs --no-photos
//
// Reads only: `gh api` (the pull requests, the issues and the commit authors of the repository), and each
// contributor's photo from github.com. Nothing is written on GitHub. A newcomer is reported, never added: their
// sentence, in French and in English, is written by hand in the data file.
// Exit code: 0 when the list is up to date, 1 when something is to add (or, with --check, to write).

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DATA = path.join(ROOT, 'website', 'app', 'data', 'contributors.ts');
const PUBLIC = path.join(ROOT, 'website', 'public');
/** The READMEs and their language: README.en.md only when it exists. */
const READMES = [
  { file: 'README.md', lang: 'fr' },
  { file: 'README.en.md', lang: 'en' },
];

export const START = '<!-- contributors:start: written by scripts/contributors.mjs from website/app/data/contributors.ts -->';
export const END = '<!-- contributors:end -->';

/** Whether an account is never credited: a bot, or one of the excluded (maintainer, AI co-authors). */
export function isExcluded(login, type, excluded) {
  const lower = login.toLowerCase();
  return type === 'Bot' || /\[bot\]$/i.test(login) || excluded.some((e) => e.toLowerCase() === lower);
}

/**
 * The pull requests and issues of each author who may be credited, from the items of GitHub's issues API (a pull
 * request is an issue there, with `pull_request`): `{ number, login, type, pull }`.
 */
export function tally(items, excluded) {
  const out = new Map();
  for (const it of items) {
    if (isExcluded(it.login, it.type, excluded)) continue;
    const e = out.get(it.login) ?? { login: it.login, pulls: [], issues: [] };
    (it.pull ? e.pulls : e.issues).push(it.number);
    out.set(it.login, e);
  }
  for (const e of out.values()) {
    e.pulls.sort((a, b) => a - b);
    e.issues.sort((a, b) => a - b);
  }
  return out;
}

/**
 * What GitHub shows that the list does not: authors absent from it (`newcomers`), numbers of known contributors it
 * does not credit (`missing`), commit authors with neither (`committers`), and contributors GitHub no longer shows
 * (`gone`). The numbers set aside are never reported.
 */
export function compare(tallied, contributors, setAside, commitAuthors = []) {
  const known = new Map(contributors.map((c) => [c.login.toLowerCase(), c]));
  const aside = new Set(setAside);
  const newcomers = [];
  const missing = [];
  for (const t of tallied.values()) {
    const pulls = t.pulls.filter((n) => !aside.has(n));
    const issues = t.issues.filter((n) => !aside.has(n));
    const c = known.get(t.login.toLowerCase());
    if (!c) {
      if (pulls.length || issues.length) newcomers.push({ login: t.login, pulls, issues });
      continue;
    }
    const credited = new Set([...c.pulls, ...c.issues]);
    const numbers = [...pulls, ...issues].filter((n) => !credited.has(n)).sort((a, b) => a - b);
    if (numbers.length) missing.push({ login: c.login, numbers });
  }
  const seen = new Set([...tallied.keys()].map((l) => l.toLowerCase()));
  const committers = commitAuthors.filter((l) => !known.has(l.toLowerCase()) && !seen.has(l.toLowerCase()));
  const gone = contributors.filter((c) => !seen.has(c.login.toLowerCase())).map((c) => c.login);
  return { newcomers, missing, committers, gone };
}

const WORDS = {
  fr: { pulls: 'PR', issues: 'issues', issue: 'issue', thanks: 'Merci à eux.', and: 'et' },
  en: { pulls: 'PRs', issues: 'issues', issue: 'issue', thanks: 'Thanks to them.', and: 'and' },
};

const escapeHtml = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** The README's section in `lang`, between its markers: the photos in a row, then one line per contributor. */
export function readmeSection(contributors, lang, repo) {
  const w = WORDS[lang];
  const photos = contributors.map(
    (c) =>
      `<a href="https://github.com/${c.login}" title="${escapeHtml(c.name)}"><img src="https://github.com/${c.login}.png?size=128" width="56" height="56" alt="${escapeHtml(`${c.name} (@${c.login})`)}"></a>`,
  );
  const refs = (kind, ns) => ns.map((n) => `[#${n}](https://github.com/${repo}/${kind}/${n})`).join(', ');
  const lines = contributors.map((c) => {
    const parts = [];
    if (c.pulls.length) parts.push(`${c.pulls.length > 1 ? w.pulls : 'PR'} ${refs('pull', c.pulls)}`);
    if (c.issues.length) parts.push(`${c.issues.length > 1 ? w.issues : w.issue} ${refs('issues', c.issues)}`);
    const name =
      c.name === c.login ? `[@${c.login}](https://github.com/${c.login})` : `[${c.name}](https://github.com/${c.login}) (@${c.login})`;
    return `- **${name}**${lang === 'fr' ? ' :' : ':'} ${c.text[lang]} (${parts.join(` ${w.and} `)})`;
  });
  return [START, '', '<p>', ...photos, '</p>', '', ...lines, '', END].join('\n');
}

/** `readme` with its section between the markers replaced by `section`; the markers must be there. */
export function withSection(readme, section) {
  const a = readme.indexOf(START);
  const b = readme.indexOf(END);
  if (a < 0 || b < a) throw new Error(`les marqueurs ${START} … ${END} manquent`);
  return readme.slice(0, a) + section + readme.slice(b + END.length);
}

/** Every item of a paginated `gh api` list, through its `--jq` filter (one JSON value per line). */
function ghLines(route, jq) {
  const out = execFileSync('gh', ['api', '--paginate', route, '--jq', jq], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  return out
    .split('\n')
    .filter((l) => l.trim())
    .map((l) => JSON.parse(l));
}

/** The photo of `login`, `size` pixels square, as WebP: drawn by Chromium (Playwright, from the root's packages). */
async function photos(logins, size) {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    const out = new Map();
    for (const login of logins) {
      const res = await fetch(`https://github.com/${login}.png?size=${size * 2}`);
      if (!res.ok) throw new Error(`photo de ${login} : HTTP ${res.status}`);
      const bytes = Buffer.from(await res.arrayBuffer()).toString('base64');
      const webp = await page.evaluate(
        async ({ bytes, size }) => {
          const raw = Uint8Array.from(atob(bytes), (c) => c.charCodeAt(0));
          const bitmap = await createImageBitmap(new Blob([raw]));
          const canvas = document.createElement('canvas');
          canvas.width = canvas.height = size;
          const g = canvas.getContext('2d');
          g.imageSmoothingQuality = 'high';
          // Square from the middle, should GitHub ever give a photo that is not.
          const side = Math.min(bitmap.width, bitmap.height);
          g.drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, size, size);
          return canvas.toDataURL('image/webp', 0.86).split(',')[1];
        },
        { bytes, size },
      );
      out.set(login, Buffer.from(webp, 'base64'));
    }
    return out;
  } finally {
    await browser.close();
  }
}

async function main(args) {
  const check = args.includes('--check');
  const withPhotos = !args.includes('--no-photos');
  const data = await import(pathToFileURL(DATA).href);
  const { CONTRIBUTORS, EXCLUDED, SET_ASIDE, REPO_SLUG, AVATAR_SIZE, avatarOf } = data;
  let todo = 0;

  // 1. GitHub: the pull requests and issues, and the commit authors.
  const items = ghLines(
    `repos/${REPO_SLUG}/issues?state=all&per_page=100`,
    '.[] | {number, login: .user.login, type: .user.type, pull: (.pull_request != null)}',
  );
  const commitAuthors = ghLines(`repos/${REPO_SLUG}/contributors?per_page=100`, '.[] | select(.type != "Bot") | {login}')
    .map((c) => c.login)
    .filter((l) => !isExcluded(l, 'User', EXCLUDED));
  const report = compare(tally(items, EXCLUDED), CONTRIBUTORS, SET_ASIDE, commitAuthors);
  for (const n of report.newcomers) {
    todo++;
    console.log(
      `Nouveau contributeur : ${n.login} (PR ${n.pulls.join(', ') || '—'} ; issues ${n.issues.join(', ') || '—'}) : à ajouter à ${path.relative(ROOT, DATA)}, ou ses numéros à SET_ASIDE.`,
    );
  }
  for (const m of report.missing) {
    todo++;
    console.log(`${m.login} : #${m.numbers.join(', #')} pas encore crédités (à ajouter, ou à SET_ASIDE).`);
  }
  for (const l of report.committers) {
    todo++;
    console.log(`${l} : auteur de commits sans PR ni issue : à créditer, ou à ajouter à EXCLUDED (un bot, une IA).`);
  }
  for (const l of report.gone) console.log(`${l} : n'apparaît plus sur GitHub (compte renommé ou supprimé ?).`);

  // The names their profiles show.
  for (const c of CONTRIBUTORS) {
    const name = JSON.parse(execFileSync('gh', ['api', `users/${c.login}`, '--jq', '.name // .login | tojson'], { encoding: 'utf8' }));
    if (name !== c.name) console.log(`${c.login} : son profil dit « ${name} », la liste « ${c.name} ».`);
  }

  // 2. The photos, served by the site itself.
  if (withPhotos) {
    const got = await photos(
      CONTRIBUTORS.map((c) => c.login),
      AVATAR_SIZE,
    );
    for (const c of CONTRIBUTORS) {
      const file = path.join(PUBLIC, avatarOf(c.login));
      const bytes = got.get(c.login);
      if (existsSync(file) && readFileSync(file).equals(bytes)) continue;
      if (check) {
        todo++;
        console.log(`Photo à ${existsSync(file) ? 'mettre à jour' : 'télécharger'} : ${path.relative(ROOT, file)}`);
      } else {
        mkdirSync(path.dirname(file), { recursive: true });
        writeFileSync(file, bytes);
        console.log(`Photo écrite : ${path.relative(ROOT, file)}`);
      }
    }
  }

  // 3. The READMEs' section.
  for (const { file, lang } of READMES) {
    const full = path.join(ROOT, file);
    if (!existsSync(full)) continue;
    const before = readFileSync(full, 'utf8');
    const after = withSection(before, readmeSection(CONTRIBUTORS, lang, REPO_SLUG));
    if (after === before) continue;
    if (check) {
      todo++;
      console.log(`${file} : section des contributeurs à réécrire.`);
    } else {
      writeFileSync(full, after);
      console.log(`${file} : section des contributeurs réécrite.`);
    }
  }

  if (!todo) console.log(`${CONTRIBUTORS.length} contributeurs, à jour.`);
  return todo ? 1 : 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main(process.argv.slice(2)).then(
    (code) => process.exit(code),
    (e) => {
      console.error(e instanceof Error ? e.message : e);
      process.exit(2);
    },
  );
}

#!/usr/bin/env node
// Prints the release notes of a version: its section of the changelog, without its heading.
//   node scripts/changelog.mjs v1.3.0 (or 1.3.0) → the section of 1.3.0 in CHANGELOG.md (French), or a fallback sentence
//   node scripts/changelog.mjs v1.3.0 --lang en  → the same from CHANGELOG.en.md (English: the GitHub release's notes)
//   node scripts/changelog.mjs v2.2.0-beta.1    → its own section, else « ## [Non publié] » (« ## [Unreleased] » in English)

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/** The changelog of each language: French, the in-app update's and the French Discord's; English, GitHub's and the English Discord's. */
export const CHANGELOGS = { fr: 'CHANGELOG.md', en: 'CHANGELOG.en.md' };

export const FALLBACKS = {
  fr: 'Voir les commits depuis la version précédente.',
  en: 'See the commits since the previous version.',
};
export const FALLBACK = FALLBACKS.fr;

/** The headings of what is not out yet, in each changelog: « [Non publié] », « [Unreleased] ». */
export const UNRELEASED = ['Non publié', 'Unreleased'];

/** Whether `version` is a pre-release (`2.2.0-beta.1`): a suffix after a dash, as semver has it. */
export function isPrerelease(version) {
  return /^\d+\.\d+\.\d+-/.test(String(version).replace(/^v/, ''));
}

/**
 * The body of `## [<version>] …` in `text`, up to the next `## ` heading; `fallback` without one. A pre-release
 * (`v2.2.0-beta.1`) without a section of its own takes that of what is not out yet: a beta goes out without the
 * section being renamed.
 */
export function releaseNotes(text, tag, fallback = FALLBACK) {
  const version = String(tag).replace(/^v/, '');
  const lines = text.replace(/\r\n/g, '\n').split('\n');
  let start = lines.findIndex((l) => l.startsWith(`## [${version}]`));
  if (start < 0 && isPrerelease(version)) {
    start = lines.findIndex((l) => UNRELEASED.some((u) => l.startsWith(`## [${u}]`)));
  }
  if (start < 0) return fallback;
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((l) => l.startsWith('## '));
  const body = (end < 0 ? rest : rest.slice(0, end)).join('\n').trim();
  return body || fallback;
}

/** The language a command line asks for (`--lang en`), French by default; any other is refused. */
export function langOf(args) {
  const at = args.indexOf('--lang');
  const lang = at < 0 ? 'fr' : args[at + 1];
  if (!Object.hasOwn(CHANGELOGS, lang)) throw new Error(`Langue inconnue : ${lang} (fr ou en).`);
  return lang;
}

/** The text of the changelog of `lang` in the repository at `root`; empty when it is not there. */
export function changelogText(root, lang) {
  const file = path.join(root, CHANGELOGS[lang]);
  return fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '';
}

/** What a section says when nothing visible came with it (a beta that only fixes its own release). */
export const NOTHING = {
  fr: 'Aucun changement visible depuis la version précédente.',
  en: 'No visible change since the previous version.',
};

const HEADING = /^## \[([^\]]+)\]/;

/**
 * The blocks of a section's body, grouped under their `### ` subheadings (`null` before the first): an entry is a
 * `- ` line and the indented lines that follow it; any other line of text is a block of its own.
 */
function groupsOf(lines) {
  const groups = [{ title: null, blocks: [] }];
  let entry = null;
  for (const line of lines) {
    if (line.startsWith('### ')) {
      groups.push({ title: line.trimEnd(), blocks: [] });
      entry = null;
    } else if (entry && /^\s+\S/.test(line)) {
      entry.push(line);
    } else if (line.trim()) {
      entry = [line];
      groups.at(-1).blocks.push(entry);
      if (!line.startsWith('- ')) entry = null;
    } else {
      entry = null;
    }
  }
  return groups.map((g) => ({ title: g.title, blocks: g.blocks.map((b) => b.join('\n')) }));
}

/** The groups of several sections in one, each subheading once and each block once, in the order they come. */
function mergeGroups(all, drop) {
  const merged = [];
  const seen = new Set(drop);
  for (const groups of all) {
    for (const { title, blocks } of groups) {
      let into = merged.find((g) => g.title === title);
      if (!into) merged.push((into = { title, blocks: [] }));
      for (const b of blocks) {
        if (seen.has(b)) continue;
        seen.add(b);
        into.blocks.push(b);
      }
    }
  }
  return merged.filter((g) => g.blocks.length);
}

/** The lines of a body made of `groups`: the entries without a subheading, then each subheading and its own. */
function bodyLines(groups) {
  const parts = groups.map((g) => (g.title ? [g.title, '', ...g.blocks] : g.blocks));
  return parts.flatMap((p, i) => (i ? ['', ...p] : p)).flatMap((b) => b.split('\n'));
}

/** How many entries (`- ` blocks) a section's body holds. */
export function countEntries(body) {
  return groupsOf(String(body).replace(/\r\n/g, '\n').split('\n')).reduce(
    (n, g) => n + g.blocks.filter((b) => b.startsWith('- ')).length,
    0,
  );
}

/**
 * The changelog once `tag` is out (scripts/version.mjs, ESC-69). A pre-release (`2.3.0-beta.2`) takes the entries of
 * « Non publié » (« Unreleased ») under `## [2.3.0-beta.2] — <date>`; a version (`2.3.0`) gathers those of « Non
 * publié » and of its pre-releases' sections (`2.3.0-*`, then removed) under `## [2.3.0] — <date>`, each entry once.
 * The new section goes just under « Non publié », left empty above it; a section without an entry says `NOTHING`.
 * Subheadings (`### …`) are kept with their entries. A version that has its section already changes nothing: the
 * Release runs this again on the tag, and a version long out keeps its notes.
 */
export function cutChangelog(text, tag, { date, lang } = {}) {
  const version = String(tag).replace(/^v/, '');
  if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version)) throw new Error(`"${tag}" is not a semver version (e.g. 1.2.0)`);
  if (!/^\d{4}-\d{2}-\d{2}$/.test(String(date))) throw new Error(`"${date}" is not a date (AAAA-MM-JJ)`);
  const eol = text.includes('\r\n') ? '\r\n' : '\n';
  const lines = text.replace(/\r\n/g, '\n').split('\n');
  const starts = lines.flatMap((l, i) => (l.startsWith('## ') ? [i] : []));
  const preamble = lines.slice(0, starts[0] ?? lines.length);
  const sections = starts.map((s, i) => {
    const raw = lines.slice(s, starts[i + 1] ?? lines.length);
    return { name: raw[0].match(HEADING)?.[1], raw };
  });
  if (sections.some((s) => s.name === version)) return text;

  let at = sections.findIndex((s) => UNRELEASED.includes(s.name));
  const language = lang ?? (sections[at]?.name === 'Unreleased' ? 'en' : 'fr');
  if (at < 0) {
    if (preamble.at(-1) !== '') preamble.push('');
    sections.unshift({ name: UNRELEASED[language === 'en' ? 1 : 0], raw: [`## [${UNRELEASED[language === 'en' ? 1 : 0]}]`, ''] });
    at = 0;
  }
  const unreleased = sections[at];
  const base = version.split('-')[0];
  const gathered = isPrerelease(version) ? [] : sections.filter((s) => s.name?.startsWith(`${base}-`));
  const groups = mergeGroups(
    [unreleased, ...gathered].map((s) => groupsOf(s.raw.slice(1))),
    Object.values(NOTHING),
  );
  const body = groups.length ? bodyLines(groups) : [NOTHING[language]];
  const kept = (list) => list.filter((s) => !gathered.includes(s));
  const all = [
    ...kept(sections.slice(0, at)),
    { raw: [unreleased.raw[0], ''] },
    { raw: [`## [${version}] — ${date}`, '', ...body, ''] },
    ...kept(sections.slice(at + 1)),
  ];
  const last = all.at(-1).raw;
  if (last.at(-1) !== '') last.push('');
  return [...preamble, ...all.flatMap((s) => s.raw)].join(eol);
}

/** `cutChangelog` on both changelogs of `root`: the files written, with the entries of the new section. */
export function cutChangelogs(root, tag, date) {
  const version = String(tag).replace(/^v/, '');
  const done = [];
  for (const [lang, name] of Object.entries(CHANGELOGS)) {
    const file = path.join(root, name);
    if (!fs.existsSync(file)) continue;
    const text = fs.readFileSync(file, 'utf8');
    const cut = cutChangelog(text, version, { date, lang });
    if (cut === text) continue;
    fs.writeFileSync(file, cut);
    done.push({ file: name, entries: countEntries(releaseNotes(cut, version, '')) });
  }
  return done;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const args = process.argv.slice(2);
  const lang = langOf(args);
  const tag = args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--lang') ?? '';
  process.stdout.write(releaseNotes(changelogText(root, lang), tag, FALLBACKS[lang]) + '\n');
}

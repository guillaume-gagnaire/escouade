// @vitest-environment node
import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import os from 'node:os';
import { execFileSync } from 'node:child_process';
import {
  CHANGELOGS,
  FALLBACK,
  FALLBACKS,
  NOTHING,
  changelogText,
  countEntries,
  cutChangelog,
  cutChangelogs,
  langOf,
  releaseNotes,
} from './changelog.mjs';

const ROOT = path.resolve(__dirname, '..');

const CHANGELOG = `# Journal des versions

Intro.

## [1.3.0] — 2026-10-04

### Ajouts

- Le tableau.

### Corrections

- Les liens.

## [1.1.0] — 2026-10-03

- L'éditeur.
`;

describe('release notes', () => {
  it('takes the section of the tag’s version, without its heading, up to the next version', () => {
    expect(releaseNotes(CHANGELOG, 'v1.3.0')).toBe('### Ajouts\n\n- Le tableau.\n\n### Corrections\n\n- Les liens.');
    expect(releaseNotes(CHANGELOG, '1.1.0')).toBe("- L'éditeur.");
  });

  it('falls back to the commits sentence when the version has no section', () => {
    expect(releaseNotes(CHANGELOG, 'v9.9.9')).toBe(FALLBACK);
    expect(releaseNotes('', 'v1.3.0')).toBe(FALLBACK);
  });

  it('does not take a version for another that starts the same way', () => {
    const text = '## [1.3.10]\n\n- Dix.\n\n## [1.3.1]\n\n- Un.\n';
    expect(releaseNotes(text, 'v1.3.1')).toBe('- Un.');
  });

  it('reads a file written with Windows line endings', () => {
    expect(releaseNotes(CHANGELOG.replace(/\n/g, '\r\n'), 'v1.1.0')).toBe("- L'éditeur.");
  });
});

describe('a pre-release', () => {
  const WITH_UNRELEASED = `# Journal

## [Non publié]

### Nouveautés

- Les bêtas.

## [2.1.3] — 2026-11-06

- Les quotas.
`;

  it('takes the section of what is not out yet when it has none of its own, in French and in English', () => {
    expect(releaseNotes(WITH_UNRELEASED, 'v2.2.0-beta.1')).toBe('### Nouveautés\n\n- Les bêtas.');
    const en = WITH_UNRELEASED.replace('[Non publié]', '[Unreleased]').replace('Nouveautés', 'New');
    expect(releaseNotes(en, 'v2.2.0-beta.1', FALLBACKS.en)).toBe('### New\n\n- Les bêtas.');
  });

  it('takes its own section when it has one', () => {
    const own = WITH_UNRELEASED.replace('## [Non publié]', '## [2.2.0-beta.1] — 2026-11-08\n\n- La bêta.\n\n## [Non publié]');
    expect(releaseNotes(own, 'v2.2.0-beta.1')).toBe('- La bêta.');
  });

  it('falls back to the commits sentence without either, and a stable version never takes what is not out', () => {
    expect(releaseNotes(CHANGELOG, 'v2.2.0-beta.1')).toBe(FALLBACK);
    expect(releaseNotes(WITH_UNRELEASED, 'v2.2.0')).toBe(FALLBACK);
  });
});

describe('the two changelogs', () => {
  it('reads the language of the command line, French by default, and refuses another', () => {
    expect(langOf(['v1.8.7'])).toBe('fr');
    expect(langOf(['v1.8.7', '--lang', 'en'])).toBe('en');
    expect(() => langOf(['v1.8.7', '--lang', 'de'])).toThrow('de');
  });

  it('falls back to a sentence in the changelog’s own language', () => {
    expect(releaseNotes('', 'v9.9.9', FALLBACKS.en)).toBe('See the commits since the previous version.');
    expect(FALLBACKS.fr).toBe(FALLBACK);
  });

  // The GitHub release and the English Discord channel take the English section: a version without one would
  // go out with the fallback sentence. Checked here, by the CI that comes before the tag.
  it('has, in English, every version of CHANGELOG.md from 1.8.2 on, and what is not out yet', () => {
    const versions = (text: string) => [...text.matchAll(/^## \[([^\]]+)\]/gm)].map((m) => m[1]);
    // What is not out yet: « [Non publié] » in French, « [Unreleased] » in English.
    const fr = versions(changelogText(ROOT, 'fr')).map((v) => (v === 'Non publié' ? 'Unreleased' : v));
    const en = versions(changelogText(ROOT, 'en'));
    const since = fr.slice(0, fr.indexOf('1.8.2') + 1);
    expect(since.length).toBeGreaterThan(0);
    expect(since.filter((v) => !en.includes(v))).toEqual([]);
    // What is not out yet is empty right after a version (scripts/version.mjs): its parity is checked below, entry
    // by entry.
    for (const v of since.filter((v) => v !== 'Unreleased')) expect(releaseNotes(changelogText(ROOT, 'en'), v, '')).not.toBe('');
  });

  // ESC-69: a beta has its own section (scripts/version.mjs), in both languages, until its version gathers them.
  it('keeps the betas’ sections only until their version, with as many entries in English as in French', () => {
    const versions = (text: string) => [...text.matchAll(/^## \[([^\]]+)\]/gm)].map((m) => m[1]);
    const fr = changelogText(ROOT, 'fr');
    const en = changelogText(ROOT, 'en');
    const betas = versions(fr).filter((v) => /^\d+\.\d+\.\d+-/.test(v));
    expect(betas.filter((v) => versions(fr).includes(v.split('-')[0]))).toEqual([]);
    // A pre-release without a section of its own (9.9.9-next) reads « Non publié » and « Unreleased ».
    for (const v of [...betas, '9.9.9-next']) {
      expect([v, countEntries(releaseNotes(en, v, ''))]).toEqual([v, countEntries(releaseNotes(fr, v, ''))]);
    }
  });

  it('names the two files the scripts read', () => {
    for (const file of Object.values(CHANGELOGS)) expect(fs.existsSync(path.join(ROOT, file))).toBe(true);
  });
});

// ESC-69: each beta announces only what came since the one before it; the version gathers them all.
describe('the cut of a release', () => {
  const FR = `# Journal des versions

Intro.

## [Non publié]

- Le fil de l’équipe.
- Une entrée
  sur deux lignes.

## [2.3.0-beta.1] — 2026-11-28

- Le serveur d’équipe.
- Une entrée
  sur deux lignes.

## [2.2.21] — 2026-12-03

- Un correctif de la 2.2.
`;
  const EN = FR.replace('[Non publié]', '[Unreleased]')
    .replace('Le fil de l’équipe.', 'The team feed.')
    .replace('Le serveur d’équipe.', 'The team server.')
    .replace(/Une entrée\n  sur deux lignes\./g, 'An entry\n  on two lines.');

  it('moves « Non publié » under the beta’s own section and leaves it empty above, entries on several lines kept whole', () => {
    const cut = cutChangelog(FR, 'v2.3.0-beta.2', { date: '2026-12-04', lang: 'fr' });
    expect(cut).toBe(
      FR.replace(
        '## [Non publié]\n\n- Le fil de l’équipe.\n- Une entrée\n  sur deux lignes.\n',
        '## [Non publié]\n\n## [2.3.0-beta.2] — 2026-12-04\n\n- Le fil de l’équipe.\n- Une entrée\n  sur deux lignes.\n',
      ),
    );
    // Its notes are what came since the beta before it, and nothing of what that one announced.
    expect(releaseNotes(cut, 'v2.3.0-beta.2')).toBe('- Le fil de l’équipe.\n- Une entrée\n  sur deux lignes.');
    expect(releaseNotes(cut, 'v2.3.0-beta.1')).toBe('- Le serveur d’équipe.\n- Une entrée\n  sur deux lignes.');
  });

  it('does the same in English, under « Unreleased »', () => {
    const cut = cutChangelog(EN, '2.3.0-beta.2', { date: '2026-12-04', lang: 'en' });
    expect(cut).toContain(
      '## [Unreleased]\n\n## [2.3.0-beta.2] — 2026-12-04\n\n- The team feed.\n- An entry\n  on two lines.\n\n## [2.3.0-beta.1]',
    );
  });

  it('writes the sentence of no change under a beta that has no entry, which its notes then say', () => {
    const empty = FR.replace('- Le fil de l’équipe.\n- Une entrée\n  sur deux lignes.\n\n## [2.3.0-beta.1]', '## [2.3.0-beta.1]');
    const cut = cutChangelog(empty, '2.3.0-beta.2', { date: '2026-12-04', lang: 'fr' });
    expect(cut).toContain(
      '## [Non publié]\n\n## [2.3.0-beta.2] — 2026-12-04\n\nAucun changement visible depuis la version précédente.\n\n## [2.3.0-beta.1]',
    );
    expect(releaseNotes(cut, '2.3.0-beta.2')).toBe(NOTHING.fr);
    expect(countEntries(releaseNotes(cut, '2.3.0-beta.2'))).toBe(0);
  });

  it('gathers « Non publié » and the betas into the version, each entry once, the betas’ sections removed', () => {
    const twice = cutChangelog(
      cutChangelog(FR, '2.3.0-beta.2', { date: '2026-12-04', lang: 'fr' }).replace(
        '## [Non publié]\n',
        '## [Non publié]\n\n- La finale.\n',
      ),
      '2.3.0-beta.3',
      { date: '2026-12-05', lang: 'fr' },
    ).replace('- La finale.', 'Aucun changement visible depuis la version précédente.');
    const final = cutChangelog(twice.replace('## [Non publié]\n', '## [Non publié]\n\n- Le dernier.\n'), '2.3.0', {
      date: '2026-12-06',
      lang: 'fr',
    });
    expect(final).toBe(`# Journal des versions

Intro.

## [Non publié]

## [2.3.0] — 2026-12-06

- Le dernier.
- Le fil de l’équipe.
- Une entrée
  sur deux lignes.
- Le serveur d’équipe.

## [2.2.21] — 2026-12-03

- Un correctif de la 2.2.
`);
    expect(countEntries(releaseNotes(final, '2.3.0'))).toBe(4);
  });

  it('gathers in English too, and a version without betas takes « Unreleased » alone', () => {
    const final = cutChangelog(EN, '2.3.0', { date: '2026-12-06', lang: 'en' });
    expect(releaseNotes(final, '2.3.0', '')).toBe('- The team feed.\n- An entry\n  on two lines.\n- The team server.');
    expect(final).not.toContain('2.3.0-beta.1');
    const patch = cutChangelog(EN.replace(/## \[2\.3\.0-beta\.1\][\s\S]*?(?=## \[2\.2\.21\])/, ''), '2.2.22', {
      date: '2026-12-06',
      lang: 'en',
    });
    expect(patch).toContain('## [Unreleased]\n\n## [2.2.22] — 2026-12-06\n\n- The team feed.\n- An entry\n  on two lines.\n\n## [2.2.21]');
  });

  it('keeps the subheadings with their entries, merged by name', () => {
    const text = `## [Non publié]

- Sans titre.

### Corrections

- Un correctif.

## [2.3.0-beta.1] — 2026-11-28

### Nouveautés

- Une nouveauté.

### Corrections

- Un correctif.
- Un autre.
`;
    expect(releaseNotes(cutChangelog(text, '2.3.0', { date: '2026-12-06', lang: 'fr' }), '2.3.0')).toBe(
      '- Sans titre.\n\n### Corrections\n\n- Un correctif.\n- Un autre.\n\n### Nouveautés\n\n- Une nouveauté.',
    );
  });

  it('changes nothing for a version that has its section already (the Release runs it again on the tag)', () => {
    const cut = cutChangelog(FR, '2.3.0-beta.1', { date: '2026-12-04', lang: 'fr' });
    expect(cut).toBe(FR);
    expect(cutChangelog(FR, '2.2.21', { date: '2026-12-04' })).toBe(FR);
    const crlf = FR.replace(/\n/g, '\r\n');
    expect(cutChangelog(crlf, '2.3.0-beta.2', { date: '2026-12-04' })).toBe(
      cutChangelog(FR, '2.3.0-beta.2', { date: '2026-12-04' }).replace(/\n/g, '\r\n'),
    );
  });

  it('refuses what is not a version or a date', () => {
    expect(() => cutChangelog(FR, 'latest', { date: '2026-12-04' })).toThrow(/semver/);
    expect(() => cutChangelog(FR, '2.3.0', { date: '4/12' })).toThrow(/date/);
  });

  it('cuts the two files of a folder together, by scripts/version.mjs and its --date', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ccm-changelog-'));
    fs.writeFileSync(path.join(root, CHANGELOGS.fr), FR);
    fs.writeFileSync(path.join(root, CHANGELOGS.en), EN);
    expect(cutChangelogs(root, 'v2.3.0-beta.2', '2026-12-04')).toEqual([
      { file: 'CHANGELOG.md', entries: 2 },
      { file: 'CHANGELOG.en.md', entries: 2 },
    ]);
    expect(cutChangelogs(root, 'v2.3.0-beta.2', '2026-12-05')).toEqual([]);
    expect(releaseNotes(changelogText(root, 'en'), '2.3.0-beta.2')).toBe('- The team feed.\n- An entry\n  on two lines.');

    // The script itself, on a copy of the repository’s manifests.
    for (const file of ['package.json', 'src-tauri/tauri.conf.json', 'src-tauri/Cargo.toml']) {
      fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
      fs.copyFileSync(path.join(ROOT, file), path.join(root, file));
    }
    fs.mkdirSync(path.join(root, 'scripts'));
    for (const file of ['version.mjs', 'changelog.mjs'])
      fs.copyFileSync(path.join(ROOT, 'scripts', file), path.join(root, 'scripts', file));
    const out = execFileSync(process.execPath, [path.join(root, 'scripts', 'version.mjs'), 'v2.3.0', '--date', '2026-12-06'], {
      encoding: 'utf8',
    });
    expect(out).toContain('CHANGELOG.md: 3 entries under [2.3.0]');
    expect(changelogText(root, 'fr')).toContain('## [Non publié]\n\n## [2.3.0] — 2026-12-06\n\n- Le fil de l’équipe.\n');
    expect(changelogText(root, 'en')).not.toContain('2.3.0-beta');
  });
});

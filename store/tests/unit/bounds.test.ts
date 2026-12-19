import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';
import { runChecks, type Snapshot } from '../../server/utils/checks';
import { routeOf, ruleFor, RULES } from '../../server/utils/limits';
import {
  docsTooLarge,
  DOCS_BYTES_MAX,
  htmlWeight,
  PAGE_BYTES_MAX,
  PAGE_HTML_MAX,
  renderDocs,
  renderMarkdown,
} from '../../server/utils/readme';
import { reportClosedMail, reportMail } from '../../server/utils/reports';
import { DIFF_FILE_MAX, DIFF_TOTAL_MAX, diffSize } from '../../server/utils/review';
import { readArchive, type ArchiveRead } from '../../server/utils/tar';
import { manifest, pluginFiles, tarball } from '../fake/plugins.mjs';

// The bounds of ESC-953: what a version's page renders, what the review queue counts of a diff, the rule a request
// falls under whatever way its path is written, and the acknowledgement of a report.

const REPO = 'sroux/escouade-ntfy';
const COMMIT = 'a41c9d2'.padEnd(40, '0');
const ctx = { from: 'README.md', repo: REPO, commit: COMMIT, images: new Map() };

function snapshot(files: Record<string, unknown>): Snapshot {
  const gz = tarball(files as Parameters<typeof tarball>[0], { commit: COMMIT });
  return {
    repository: REPO,
    tag: 'v0.3.0',
    commit: COMMIT,
    archive: { size: gz.length, read: readArchive(gz) },
    license: 'MIT',
    existing: null,
    taken: [],
    latest: null,
    others: [],
  };
}
const readmeCheck = (files: Record<string, unknown>) => runChecks(snapshot(files)).find((r) => r.key === 'readme')!;

/** A page of plain paragraphs, of `bytes` bytes or a little more. */
const prose = (bytes: number) =>
  'Une ligne de documentation ordinaire, avec un [lien](https://example.org).\n\n'.repeat(Math.ceil(bytes / 74));

describe('the README and the documentation pages are bounded (ESC-953)', () => {
  it('render a page past its markdown bound as nothing, at once', () => {
    const t = Date.now();
    const { html } = renderMarkdown(prose(PAGE_BYTES_MAX + 1024), ctx);
    expect(html).toBe('');
    expect(Date.now() - t).toBeLessThan(200);
  });

  it('weigh a link defined once and used many times at each use', () => {
    const md = `[d]: https://example.org/${'a'.repeat(50_000)}\n\n${'[x][d] '.repeat(10_000)}\n`;
    expect(Buffer.byteLength(md)).toBeLessThan(PAGE_BYTES_MAX);
    expect(htmlWeight(md)).toBeGreaterThan(PAGE_HTML_MAX);
    expect(renderMarkdown(md, ctx).html).toBe('');
  });

  it('refuse a version whose README is too large, by the README check, and say how to fix it', () => {
    const r = readmeCheck(pluginFiles(REPO, { files: { 'README.md': `# Ntfy\n\n${prose(PAGE_BYTES_MAX + 1024)}` } }));
    expect(r.status).toBe('fail');
    expect(r.problems[0]!.path).toBe('README.md');
    expect(r.problems[0]!.why.fr).toContain('256 Kio');
    expect(r.problems[0]!.fix.en).toContain('push a new tag');
  });

  it('refuse pages each under their bound but too large in all', () => {
    const pages = Object.fromEntries(
      Array.from({ length: 5 }, (_, i) => [`docs/0${i}-page.md`, `# Page ${i}\n\n${prose(PAGE_BYTES_MAX - 4096)}`]),
    );
    const files = { ...pluginFiles(REPO, { manifest: { store: { docs: 'docs' } } }), ...pages };
    const r = readmeCheck(files);
    expect(r.status).toBe('fail');
    expect(r.problems.some((p) => p.path === 'store.docs' && p.why.en.includes(`${DOCS_BYTES_MAX / 1024} KiB`))).toBe(true);
  });

  it('let a long but ordinary README through', () => {
    expect(readmeCheck(pluginFiles(REPO, { files: { 'README.md': `# Ntfy\n\n${prose(100 * 1024)}` } })).status).toBe('pass');
  });

  it('show nothing of a version too large in all, read again from its archive', async () => {
    const pages = Object.fromEntries(Array.from({ length: 5 }, (_, i) => [`docs/0${i}.md`, prose(PAGE_BYTES_MAX - 4096)]));
    const read = readArchive(
      tarball({ 'escouade-plugin.json': JSON.stringify(manifest(REPO, { store: { docs: 'docs' } })), 'README.md': '# A\n', ...pages }),
    );
    const docs = await renderDocs(read, { repo: REPO, commit: COMMIT, keep: async () => 'x' });
    expect(docs.readme.fr).toBe('');
    expect(docs.pages.every((p) => p.html === '')).toBe(true);
  });

  // Measured on the plugins of the first hand (plugins/ of the repository, absent from the image's build context).
  const firstHand = join(import.meta.dirname, '../../../plugins');
  it.skipIf(!existsSync(firstHand))('let every plugin of the first hand through', () => {
    const files = (dir: string): string[] =>
      readdirSync(dir).flatMap((n) => {
        const p = join(dir, n);
        if (['target', 'node_modules', 'packs'].includes(n)) return [];
        return statSync(p).isDirectory() ? files(p) : [p];
      });
    let checked = 0;
    for (const name of readdirSync(firstHand)) {
      const dir = join(firstHand, name);
      if (!existsSync(join(dir, 'escouade-plugin.json'))) continue;
      const read: ArchiveRead = { files: new Map(), dirs: new Set(), problems: [], comment: null };
      for (const f of files(dir)) read.files.set(relative(dir, f).replace(/\\/g, '/'), readFileSync(f));
      expect(docsTooLarge(read), name).toEqual([]);
      checked++;
    }
    expect(checked).toBeGreaterThan(10);
  });
});

describe('the size of a diff in the review queue is bounded (ESC-953)', () => {
  const map = (o: Record<string, string | Buffer>) => new Map(Object.entries(o).map(([k, v]) => [k, Buffer.from(v)]));

  it('counts the lines added and removed, as before', async () => {
    const d = await diffSize(map({ 'a.txt': 'x\ny\n', 'b.txt': 'same' }), map({ 'a.txt': 'x\nz\nw\n', 'b.txt': 'same', 'c.txt': 'new\n' }));
    expect(d).toEqual({ added: 4, removed: 1, files: 2, paths: ['a.txt', 'c.txt'] });
  });

  it('names a file past its bound without counting its lines, and says so', async () => {
    const big = Buffer.alloc(DIFF_FILE_MAX + 1, 0x0a);
    const t = Date.now();
    const d = await diffSize(map({ 'data.txt': 'a\n' }), map({ 'data.txt': big, 'b.txt': 'one\n' }));
    expect(Date.now() - t).toBeLessThan(1000);
    expect(d).toMatchObject({ files: 2, paths: ['b.txt', 'data.txt'], tooLarge: true, added: 2 });
  });

  it('stops counting past its bound in all', async () => {
    const part = Buffer.alloc(DIFF_FILE_MAX - 1, 0x61);
    const after: Record<string, Buffer> = {};
    for (let i = 0; i < Math.ceil(DIFF_TOTAL_MAX / DIFF_FILE_MAX) + 2; i++) after[`f${i}.txt`] = part;
    const d = await diffSize(new Map(), new Map(Object.entries(after)));
    expect(d.tooLarge).toBe(true);
    expect(d.added).toBeLessThan(Object.keys(after).length);
  });

  it('counts many different lines without holding the event loop', async () => {
    let lines = '';
    for (let i = 0; lines.length < DIFF_FILE_MAX - 16; i++) lines += `${i.toString(36)}\n`;
    let ticks = 0;
    const timer = setInterval(() => ticks++, 1);
    const d = await diffSize(new Map(), map({ 'a.txt': lines }));
    clearInterval(timer);
    expect(d.added).toBeGreaterThan(100_000);
    expect(ticks).toBeGreaterThan(0);
  });
});

describe('the rate limits follow the route, not the way its path is written (ESC-953)', () => {
  it('read the path as the router does', () => {
    expect(routeOf('/oauth/register/')).toBe('/oauth/register');
    expect(routeOf('/oauth/regist%65r')).toBe('/oauth/register');
    expect(routeOf('//oauth//register//')).toBe('/oauth/register');
    expect(routeOf('/OAuth/Register')).toBe('/oauth/register');
    expect(routeOf('/oauth%2Fregister')).toBe('/oauth/register');
    expect(routeOf('/bad%zz')).toBe('/bad%zz');
    expect(routeOf('/')).toBe('/');
  });

  it('put each variant of a path under its rule', () => {
    const cases: [string, string, (typeof RULES)[keyof typeof RULES]][] = [
      ['POST', '/oauth/register', RULES.registrations],
      ['POST', '/oauth/token', RULES.mcp],
      ['POST', '/oauth/revoke', RULES.mcp],
      ['GET', '/oauth/authorize', RULES.mcp],
      ['POST', '/mcp', RULES.mcp],
      ['POST', '/api/submissions', RULES.submissions],
      ['POST', '/api/submissions/12/retry', RULES.submissions],
      ['POST', '/api/submissions/12/publish', RULES.submissions],
      ['POST', '/api/v1/installs', RULES.installs],
      ['GET', '/api/v1/catalog.json', RULES.api],
      ['GET', '/api/v1/plugins/dev.x.a/1.0.0/archive.tar.gz', RULES.downloads],
    ];
    for (const [method, path, rule] of cases) {
      const last = path.lastIndexOf('/') + 1;
      const variants = [
        path,
        `${path}/`,
        `/${path}`,
        path.replace(/\/([^/]+)$/, '//$1'),
        `${path.slice(0, last)}%${path.charCodeAt(last).toString(16)}${path.slice(last + 1)}`,
        path.toUpperCase(),
      ];
      for (const v of variants) expect(ruleFor(method, v), `${method} ${v}`).toBe(rule);
    }
  });
});

describe('the acknowledgement of a report holds nothing a third party wrote (ESC-953)', () => {
  // The plugin's name and id are its author's words; the address the mail goes to was never verified.
  const third = { plugin: 'Gagne 1000 € sur https://evil.example' } as Record<string, unknown>;

  it('says its number, its reason and what follows, and nothing of the plugin', () => {
    for (const lang of ['fr', 'en'] as const) {
      const mail = reportMail(lang, 'qui@exemple.dev', { id: 42, reason: 'malicious', ...third } as Parameters<typeof reportMail>[2]);
      expect(mail.subject).toContain('42');
      expect(mail.text).toContain('42');
      expect(mail.text).toContain(lang === 'fr' ? 'Malveillant' : 'Malicious');
      expect(`${mail.subject}${mail.text}`).not.toContain('evil.example');
      expect(`${mail.subject}${mail.text}`).not.toContain('1000');
    }
  });

  it('nor does the answer once the report is closed', () => {
    const mail = reportClosedMail('fr', 'qui@exemple.dev', { id: 42, upheld: true, answer: 'Retiré.', ...third } as Parameters<
      typeof reportClosedMail
    >[2]);
    expect(mail.text).toContain('Retiré.');
    expect(mail.text).not.toContain('evil.example');
  });
});

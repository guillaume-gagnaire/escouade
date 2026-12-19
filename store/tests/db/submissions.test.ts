import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import pg from 'pg';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { applyWebhook, signIn, tagOfWebhook, type Account } from '../../server/utils/accounts';
import { migrateDb, openDb, type Db } from '../../server/utils/db';
import { GithubError, type GithubInstallation } from '../../server/utils/github';
import { imageInfo } from '../../server/utils/images';
import { TooBig, type Asset, type Source } from '../../server/utils/source';
import {
  checkVersion,
  onTag,
  publishVersion,
  rereadTags,
  retrySubmission,
  startSubmission,
  SUBMISSIONS_PER_HOUR,
  versionView,
  type Deps,
} from '../../server/utils/submissions';
import { sha256 } from '../../server/utils/versions';
import { sandboxedCompiler } from '../../server/utils/compile';
import { readArchive } from '../../server/utils/tar';
import { authorPage, catalog, pluginPage, search } from '../../server/utils/listing';
import { buildCatalog } from '../../server/utils/catalog';
import { authorPlugins } from '../../server/utils/author';
import { fileReport } from '../../server/utils/reports';
import { TRAPPED } from '../fake/catalog.mjs';
import { monorepoFiles, pluginFiles, png, tarball, treeOf } from '../fake/plugins.mjs';

// The submission against a real PostgreSQL (TEST_DATABASE_URL alone, emptied first; skipped without it), with a
// fake GitHub in memory: a tag resolved once, the archive kept as it came and fingerprinted, the eleven checks, the
// rejections, publishing, the new tags of the webhooks and the tags moved (docs/STORE.md §3).
const url = process.env.TEST_DATABASE_URL;
const FAKE = join(import.meta.dirname, '../fake/fake-escouade-plugin.mjs');
const SECRET = 's'.repeat(64);
const T0 = new Date('2026-10-29T10:00:00Z');

interface FakeRepo {
  id: number;
  private: boolean;
  tags: Record<string, string>;
  archives: Record<string, Buffer>;
  trees: Record<string, ReturnType<typeof treeOf>>;
  licenses: Record<string, string | null>;
  releases: Record<string, (Asset & { bytes: Buffer })[]>;
}

/** A GitHub in memory: repositories, their tags, archives, licenses, releases and attestations. */
function fakeGithub() {
  const repos = new Map<string, FakeRepo>();
  const attestations = new Map<string, unknown[]>();
  const calls: string[] = [];
  // Who is who on GitHub (filled at sign-in), and who administers what besides a repository's owner (ESC-952).
  const ids = new Map<string, number>();
  const admins = new Set<string>();
  const revoked = new Set<string>();
  let failing = false;
  const repo = (name: string) => {
    const r = repos.get(name);
    if (!r) throw new GithubError('404', 404);
    return r;
  };
  const source: Source = {
    async repo(name) {
      return { id: repo(name).id, fullName: name, private: repo(name).private };
    },
    async permission(name, login) {
      const id = ids.get(login);
      if (id === undefined) return null;
      const admin = (name.split('/')[0] === login || admins.has(`${name} ${login}`)) && !revoked.has(`${name} ${login}`);
      return { id, access: true, admin };
    },
    async tags(name) {
      return Object.entries(repo(name).tags).map(([t, commit]) => ({ name: t, commit, release: !!repo(name).releases[t], date: null }));
    },
    async resolve(name, tag) {
      const commit = repo(name).tags[tag];
      if (!commit) throw new GithubError('404', 404);
      return { commit, date: '2026-10-25T09:00:00Z' };
    },
    async tarball(name, commit, max) {
      calls.push(`tarball ${name}@${commit}`);
      if (failing) throw new GithubError('GitHub answered 502 to the archive', 502);
      const b = repo(name).archives[commit]!;
      if (b.length > max) throw new TooBig(b.length);
      return b;
    },
    async tree(name, commit) {
      calls.push(`tree ${name}@${commit}`);
      if (failing) throw new GithubError('GitHub answered 502 to the tree', 502);
      return { entries: repo(name).trees[commit]!.entries, truncated: false };
    },
    async blob(name, sha, max) {
      for (const t of Object.values(repo(name).trees)) {
        const b = t.blobs.get(sha);
        if (b) {
          if (b.length > max) throw new TooBig(b.length);
          return b;
        }
      }
      throw new GithubError('404', 404);
    },
    async license(name, commit) {
      return repo(name).licenses[commit] ?? null;
    },
    async release(name, tag) {
      calls.push(`release ${name} ${tag}`);
      return repo(name).releases[tag] ?? null;
    },
    async asset(asset, max) {
      if (asset.size > max) throw new TooBig(asset.size);
      for (const r of repos.values())
        for (const list of Object.values(r.releases)) for (const a of list) if (a.url === asset.url) return a.bytes;
      throw new GithubError('404', 404);
    },
    async attestations(_name, digest) {
      return attestations.get(digest) ?? [];
    },
  };
  /** Pushes `tag` on `name` at a new commit made of `files`. */
  const push = (name: string, tag: string, files: Record<string, unknown>, license = 'MIT') => {
    const r = repo(name);
    const commit = sha256(`${name}${tag}${JSON.stringify(Object.keys(files))}${Math.random()}`).slice(0, 40);
    r.tags[tag] = commit;
    r.archives[commit] = tarball(files as Parameters<typeof tarball>[0], {
      commit,
      top: `${name.replace('/', '-')}-${commit.slice(0, 7)}`,
    });
    r.trees[commit] = treeOf(files as Parameters<typeof treeOf>[0]);
    r.licenses[commit] = license;
    return commit;
  };
  const add = (name: string, id: number, isPrivate = false) =>
    repos.set(name, { id, private: isPrivate, tags: {}, archives: {}, trees: {}, licenses: {}, releases: {} });
  return { source, repos, attestations, calls, ids, admins, revoked, push, add, fail: (on: boolean) => (failing = on) };
}

describe.skipIf(!url)('the submission', () => {
  let pool: pg.Pool;
  let db: Db;
  let dir: string;
  let gh: ReturnType<typeof fakeGithub>;
  let deps: Deps;
  let sam: Account;
  const q = async (sql: string, params: unknown[] = []) => (await pool.query(sql, params)).rows;
  const REPO = 'sroux/escouade-ntfy';

  const signInAs = async (login: string, id: number, repos: { id: number; full_name: string; private: boolean }[]) => {
    gh.ids.set(login, id);
    const installation: GithubInstallation = { id: id * 10, account: { id, login, type: 'User' }, repository_selection: 'selected' };
    const { account } = await signIn(
      db,
      {
        user: { id, login, name: login, avatar_url: null },
        token: { token: `ghu_${login}`, expiresAt: null },
        installations: [{ installation, repos }],
      },
      SECRET,
      T0,
    );
    return account;
  };

  /** Submits `tag` of `repo` as `who`, then works its job; gives the version's id and where it stands. */
  const submit = async (who: Account, repo: string, tag: string, path?: string) => {
    const started = await startSubmission(db, deps, who, { repo, tag, path }, T0);
    if ('error' in started) return { error: started.error };
    return { id: started.id, state: await checkVersion(db, deps, started.id) };
  };

  beforeAll(async () => {
    const admin = new pg.Client({ connectionString: url });
    await admin.connect();
    await admin.query(
      'drop schema if exists drizzle cascade; drop schema if exists pgboss cascade; drop schema public cascade; create schema public;',
    );
    await admin.end();
    ({ pool, db } = openDb(url!));
    await migrateDb(db, './server/db/migrations');
    dir = await mkdtemp(join(tmpdir(), 'store-archives-'));
  });
  beforeEach(async () => {
    await pool.query(
      'truncate accounts, sessions, installations, installation_repos, account_installations, audit, plugins, versions, reports, installs_daily, revocation_lists cascade',
    );
    gh = fakeGithub();
    gh.add(REPO, 77);
    gh.add('sroux/secret', 78, true);
    deps = { source: () => gh.source, archives: dir, env: {}, site: 'https://store.test' };
    sam = await signInAs('sroux', 4242, [
      { id: 77, full_name: REPO, private: false },
      { id: 78, full_name: 'sroux/secret', private: true },
    ]);
  });
  afterAll(async () => {
    await pool?.end();
    if (dir) await rm(dir, { recursive: true, force: true });
  });

  it('freezes a version: the tag resolved once, the archive kept as it came, its version.json and fingerprint', async () => {
    const commit = gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    const { id, state } = await submit(sam, REPO, 'v0.3.0');
    expect(state).toBe('ready');
    const [v] = await q('select * from versions where id = $1', [id]);
    expect(v).toMatchObject({
      commit,
      tag: 'v0.3.0',
      version: '0.3.0',
      plugin_id: 'io.github.sroux.escouade-ntfy',
      state: 'ready',
      origin: 'author',
    });
    expect(v.checks.map((c: { status: string }) => c.status)).toEqual(Array(11).fill('pass'));

    // The archive on disk is GitHub's, byte for byte, under its SHA-256.
    const archive = gh.repos.get(REPO)!.archives[commit]!;
    expect(v.archive_sha256).toBe(sha256(archive));
    const kept = await readFile(join(dir, 'sha256', v.archive_sha256.slice(0, 2), `${v.archive_sha256}.tar.gz`));
    expect(kept.equals(archive)).toBe(true);

    // version.json: canonical, its keys sorted, its fingerprint its own SHA-256.
    const file = JSON.parse(v.version_json);
    expect(file).toEqual({
      archive: { sha256: v.archive_sha256, size: archive.length },
      binaries: {},
      commit,
      escouade: { api: '1', min: '2.1.0' },
      format: 1,
      id: 'io.github.sroux.escouade-ntfy',
      manifest_sha256: v.manifest_sha256,
      path: '',
      repository: `https://github.com/${REPO}`,
      tag: 'v0.3.0',
      version: '0.3.0',
    });
    expect(v.version_sha256).toBe(sha256(v.version_json));

    // The screenshot, re-encoded without its metadata.
    expect(v.screenshots).toHaveLength(1);
    const shot = await readFile(join(dir, 'sha256', v.screenshots[0].sha256.slice(0, 2), `${v.screenshots[0].sha256}.png`));
    expect(imageInfo(shot)).toEqual({ format: 'png', width: 320, height: 200 });
    expect(shot.includes(Buffer.from('Somebody at'))).toBe(false);

    // The same tag again gives the same version back, without downloading again.
    const again = await startSubmission(db, deps, sam, { repo: REPO, tag: 'v0.3.0' }, T0);
    expect(again).toEqual({ id, again: true });
    expect(gh.calls.filter((c) => c.startsWith('tarball'))).toHaveLength(1);
  });

  it('compiles a run.js plugin twice, keeps its module and names it in version.json and the catalogue (ESC-323)', async () => {
    const files = pluginFiles(REPO, {
      manifest: { run: { js: 'dist/plugin.mjs' } },
      files: { 'dist/plugin.mjs': 'console.log("ntfy");\n' },
    });
    gh.push(REPO, 'v0.3.0', files);
    const seen: string[] = [];
    const one = sandboxedCompiler({ command: [process.execPath, FAKE], isolation: 'none' });
    deps.compile = async (i) => {
      seen.push('bundle' in i ? i.bundle.toString() : '');
      return one(i);
    };
    const { id, state } = await submit(sam, REPO, 'v0.3.0');
    expect(state).toBe('ready');
    // Twice, from the archive's bundle: never an npm install, never the author's build.
    expect(seen).toEqual(['console.log("ntfy");\n', 'console.log("ntfy");\n']);
    const [v] = await q('select * from versions where id = $1', [id]);
    expect(v.checks.map((c: { status: string }) => c.status)).toEqual(Array(11).fill('pass'));
    const file = JSON.parse(v.version_json);
    expect(file.wasm).toMatchObject({ size: expect.any(Number), compiler: { javy: '9.1.0', engine: 'e'.repeat(64), prelude: '2.2.0' } });
    expect(file.binaries).toEqual({});
    const kept = await readFile(join(dir, 'sha256', file.wasm.sha256.slice(0, 2), `${file.wasm.sha256}.wasm`));
    expect(sha256(kept)).toBe(file.wasm.sha256);
    expect(kept.length).toBe(file.wasm.size);
    // The fingerprint of the version covers the module.
    expect(v.version_sha256).toBe(sha256(v.version_json));
    await publishVersion(db, deps, sam, id!, { categories: ['notifications'], review: 'on' });
    const entry = (await buildCatalog(db)).plugins[0]!.versions[0]!;
    expect(entry.files.wasm).toBe('/api/v1/plugins/io.github.sroux.escouade-ntfy/0.3.0/plugin.wasm');
  });

  it('refuses a run.js plugin whose compiler is not deterministic, with the reason, and keeps no module (ESC-323)', async () => {
    gh.push(
      REPO,
      'v0.3.0',
      pluginFiles(REPO, { manifest: { run: { js: 'dist/plugin.mjs' } }, files: { 'dist/plugin.mjs': 'console.log(1);' } }),
    );
    deps.compile = sandboxedCompiler({ command: [process.execPath, FAKE, '--random'], isolation: 'none' });
    const { id, state } = await submit(sam, REPO, 'v0.3.0');
    expect(state).toBe('rejected');
    const [v] = await q('select checks, version_json from versions where id = $1', [id]);
    const compile = v.checks.find((c: { key: string }) => c.key === 'compile');
    expect(compile).toMatchObject({ status: 'fail', detail: { fr: 'la compilation n’est pas reproductible' } });
    expect(v.version_json).toBeNull();
  });

  describe('a run.wasm plugin (ESC-336)', () => {
    const SOURCES = { 'Cargo.toml': '[package]\nname = "ntfy"\n', 'Cargo.lock': 'version = 4\n', 'src/lib.rs': '' };
    const wasm = (files: Record<string, unknown> = SOURCES) => pluginFiles(REPO, { manifest: { run: { wasm: 'Cargo.toml' } }, files });
    const compile = () => sandboxedCompiler({ command: [process.execPath, FAKE], rust: 'none' });
    const checkOf = async (id: number | undefined, key: string) => {
      const [v] = await q('select checks, version_json from versions where id = $1', [id]);
      return { check: v.checks.find((c: { key: string }) => c.key === key), json: v.version_json };
    };

    it('is compiled twice to the same fingerprint, its module kept, named and served as a run.js’s', async () => {
      gh.push(REPO, 'v0.3.0', wasm());
      const seen: Record<string, string>[] = [];
      const one = compile();
      deps.compile = async (i) => {
        if ('files' in i) seen.push(Object.fromEntries([...i.files].map(([k, v]) => [k, v.toString()])));
        return one(i);
      };
      const { id, state } = await submit(sam, REPO, 'v0.3.0');
      expect(state).toBe('ready');
      expect(seen).toHaveLength(2);
      expect(seen[0]).toEqual(seen[1]);
      expect(seen[0]).toMatchObject(SOURCES);
      const [v] = await q('select * from versions where id = $1', [id]);
      expect(v.checks.map((c: { status: string }) => c.status)).toEqual(Array(11).fill('pass'));
      const file = JSON.parse(v.version_json);
      expect(file.wasm).toMatchObject({
        size: expect.any(Number),
        compiler: { rust: '1.98.0', target: 'wasm32-wasip1', canon: 'c'.repeat(64), lock: sha256('version = 4\n') },
      });
      expect(file.binaries).toEqual({});
      const kept = await readFile(join(dir, 'sha256', file.wasm.sha256.slice(0, 2), `${file.wasm.sha256}.wasm`));
      expect(sha256(kept)).toBe(file.wasm.sha256);
      expect(v.version_sha256).toBe(sha256(v.version_json));
      await publishVersion(db, deps, sam, id!, { categories: ['notifications'], review: 'on' });
      const entry = (await buildCatalog(db)).plugins[0]!.versions[0]!;
      expect(entry.files.wasm).toBe('/api/v1/plugins/io.github.sroux.escouade-ntfy/0.3.0/plugin.wasm');
    });

    it('a Cargo.lock that does not match is refused, with the reason, and no module is kept', async () => {
      gh.push(REPO, 'v0.3.0', wasm({ ...SOURCES, 'Cargo.lock': 'STALE' }));
      deps.compile = compile();
      const { id, state } = await submit(sam, REPO, 'v0.3.0');
      expect(state).toBe('rejected');
      const { check, json } = await checkOf(id, 'compile');
      expect(check.status).toBe('fail');
      expect(check.problems[0].why.en).toContain('Cargo.lock does not match Cargo.toml or crates.io');
      expect(json).toBeNull();
    });

    it('a build.rs off the list is refused, with the reason', async () => {
      gh.push(REPO, 'v0.3.0', wasm({ ...SOURCES, 'build.rs': 'fn main() {}' }));
      deps.compile = compile();
      const { id, state } = await submit(sam, REPO, 'v0.3.0');
      expect(state).toBe('rejected');
      expect((await checkOf(id, 'compile')).check.problems[0].why.en).toContain('has a build.rs');
    });

    it('two modules that differ are refused', async () => {
      gh.push(REPO, 'v0.3.0', wasm());
      deps.compile = sandboxedCompiler({ command: [process.execPath, FAKE, '--random'], rust: 'none' });
      const { id, state } = await submit(sam, REPO, 'v0.3.0');
      expect(state).toBe('rejected');
      expect((await checkOf(id, 'compile')).check.detail.fr).toBe('la compilation n’est pas reproductible');
    });

    it('is not compiled when another check has already failed: a link in the archive costs no download', async () => {
      gh.push(REPO, 'v0.3.0', wasm({ ...SOURCES, 'src/key.rs': { symlink: '/home/me/.ssh/id_ed25519' } }));
      let asked = 0;
      deps.compile = async () => {
        asked++;
        throw new Error('not to be asked');
      };
      const { state } = await submit(sam, REPO, 'v0.3.0');
      expect(state).toBe('rejected');
      expect(asked).toBe(0);
    });

    it('waits in error, to retry, without a sandbox here or with a network that fails', async () => {
      gh.push(REPO, 'v0.3.0', wasm());
      deps.compile = sandboxedCompiler({ command: [process.execPath, FAKE] });
      const { id, state } = await submit(sam, REPO, 'v0.3.0');
      expect(state).toBe('error');
      const [v] = await q('select error from versions where id = $1', [id]);
      expect(v.error).toMatch(/no sandbox for a run\.wasm plugin/);
    });
  });

  it('leaves a run.js version in error, to retry, while the store has no compiler (ESC-323)', async () => {
    gh.push(
      REPO,
      'v0.3.0',
      pluginFiles(REPO, { manifest: { run: { js: 'dist/plugin.mjs' } }, files: { 'dist/plugin.mjs': 'console.log(1);' } }),
    );
    const { id, state } = await submit(sam, REPO, 'v0.3.0');
    expect(state).toBe('error');
    const [v] = await q('select error from versions where id = $1', [id]);
    expect(v.error).toMatch(/STORE_ESCOUADE_PLUGIN/);
  });

  it('keeps the icon re-encoded at 256 and 64 px without its metadata, in version.json, the catalogue and the pages (PLG-13)', async () => {
    const icon = png(512, 512, { text: 'Comment\0drawn at 48.85,2.35' });
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO, { manifest: { icon: 'store/icon.png' }, files: { 'store/icon.png': icon } }));
    const { id, state } = await submit(sam, REPO, 'v0.3.0');
    expect(state).toBe('ready');
    const [v] = await q('select icon, version_json from versions where id = $1', [id]);
    expect(Object.keys(v.icon).sort()).toEqual(['256', '64']);
    for (const [side, hash] of Object.entries(v.icon as Record<string, string>)) {
      const kept = await readFile(join(dir, 'sha256', hash.slice(0, 2), `${hash}.png`));
      expect(sha256(kept)).toBe(hash);
      expect(imageInfo(kept)).toEqual({ format: 'png', width: Number(side), height: Number(side) });
      expect(kept.includes(Buffer.from('drawn at'))).toBe(false);
    }
    expect(JSON.parse(v.version_json).icon).toEqual(v.icon);

    await publishVersion(db, deps, sam, id!, { categories: ['notifications'], review: 'on' });
    const c = await buildCatalog(db);
    const entry = c.plugins[0]!.versions[0]!;
    expect(entry.icon).toEqual(v.icon);
    expect(entry.files.icon).toEqual({ '256': `/files/${v.icon['256']}.png`, '64': `/files/${v.icon['64']}.png` });
    // The tiles of every page: home and search, the plugin's page, its author's.
    expect((await catalog(db)).find((e) => e.id === 'io.github.sroux.escouade-ntfy')!.icon).toEqual(v.icon);
    expect((await pluginPage(db, dir, 'io.github.sroux.escouade-ntfy'))!.entry.icon).toEqual(v.icon);
    expect((await authorPage(db, 'sroux'))!.plugins[0]!.icon).toEqual(v.icon);
    expect((await authorPlugins(db, sam))[0]!.icon).toEqual(v.icon);

    // Without an icon: none anywhere, the letters stay; version.json says nothing of it.
    gh.push(REPO, 'v0.4.0', pluginFiles(REPO, { manifest: { version: '0.4.0' } }));
    const plain = await submit(sam, REPO, 'v0.4.0');
    const [w] = await q('select icon, version_json from versions where id = $1', [plain.id]);
    expect(w.icon).toBeNull();
    expect('icon' in JSON.parse(w.version_json)).toBe(false);
  });

  it('refuses a version whose icon does not hold, with the reason, and keeps none of its files (PLG-13)', async () => {
    const tries: [string, Record<string, unknown>, Record<string, unknown>, RegExp][] = [
      ['not square', { icon: 'icon.png' }, { 'icon.png': png(300, 256) }, /n'est pas carrée/],
      ['too small', { icon: 'icon.png' }, { 'icon.png': png(128, 128) }, /moins de 256 px/],
      ['an SVG', { icon: 'icon.svg' }, { 'icon.svg': '<svg><script>alert(1)</script></svg>' }, /n'est pas un PNG/],
      ['missing', { icon: 'icon.png' }, {}, /n'est pas un fichier du dossier/],
    ];
    // A PNG whose header holds but whose pixels do not decode: its data cut short.
    const broken = png(512, 512);
    tries.push(['undecodable', { icon: 'icon.png' }, { 'icon.png': broken.subarray(0, broken.length - 30) }, /ne se décode pas/]);
    let n = 0;
    for (const [what, manifest, files, why] of tries) {
      const tag = `v0.${++n}.0`;
      gh.push(REPO, tag, pluginFiles(REPO, { manifest: { version: `0.${n}.0`, ...manifest }, files }));
      const { id, state } = await submit(sam, REPO, tag);
      expect(state, what).toBe('rejected');
      const view = (await versionView(db, sam, id!))!;
      const failed = view.checks.filter((c) => c.status !== 'pass');
      expect(
        failed.map((c) => c.key),
        what,
      ).toEqual(['manifest']);
      expect(failed[0]!.problems.map((p) => p.path)).toEqual(['icon']);
      expect(failed[0]!.problems[0]!.why.fr, what).toMatch(why);
      const [v] = await q('select icon, version_json from versions where id = $1', [id]);
      expect(v).toEqual({ icon: null, version_json: null });
    }
  });

  it('publishes on the author’s click: the plugin made with its categories, unverified, in the review queue', async () => {
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    const { id } = await submit(sam, REPO, 'v0.3.0');
    expect(await publishVersion(db, deps, sam, id!, { categories: [], review: 'on' })).toEqual({ error: 'categories' });
    expect(
      await publishVersion(db, deps, sam, id!, { categories: ['notifications', 'nope'], keywords: 'Phone, ntfy, , <b>', review: 'on' }),
    ).toEqual({ ok: true });
    const [p] = await q('select * from plugins');
    expect(p).toMatchObject({
      id: 'io.github.sroux.escouade-ntfy',
      repo_full_name: REPO,
      categories: ['notifications'],
      keywords: ['phone', 'ntfy'],
      auto_publish: false,
    });
    const [v] = await q('select state, review, published_at from versions where id = $1', [id]);
    expect(v).toMatchObject({ state: 'published', review: true });
    expect(await publishVersion(db, deps, sam, id!, {})).toEqual({ error: 'not-ready' });
    const journal = (await q('select action from audit order by id')).map((r) => r.action);
    expect(journal).toEqual(['account.signed_in', 'version.submitted', 'version.ready', 'version.published']);
  });

  it('refuses a private repository, one it does not manage, a tag that is not there, and too many submissions', async () => {
    expect(await startSubmission(db, deps, sam, { repo: 'sroux/secret', tag: 'v1' }, T0)).toEqual({ error: 'private' });
    expect(await startSubmission(db, deps, sam, { repo: 'other/repo', tag: 'v1' }, T0)).toEqual({ error: 'not-yours' });
    expect(await startSubmission(db, deps, sam, { repo: REPO, tag: 'v9.9.9' }, T0)).toEqual({ error: 'no-tag' });
    // A repository made private since the last webhook: GitHub's word wins.
    gh.repos.get(REPO)!.private = true;
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    expect(await startSubmission(db, deps, sam, { repo: REPO, tag: 'v0.3.0' }, T0)).toEqual({ error: 'private' });
    gh.repos.get(REPO)!.private = false;
    for (let i = 0; i < SUBMISSIONS_PER_HOUR; i++) {
      gh.push(REPO, `v0.3.${i + 1}`, pluginFiles(REPO));
      expect(await startSubmission(db, deps, sam, { repo: REPO, tag: `v0.3.${i + 1}` }, T0)).toMatchObject({ again: false });
    }
    gh.push(REPO, 'v0.4.0', pluginFiles(REPO));
    expect(await startSubmission(db, deps, sam, { repo: REPO, tag: 'v0.4.0' }, T0)).toEqual({ error: 'too-many' });
  });

  it('rejects a booby-trapped version, says why, and keeps none of its files', async () => {
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO, { files: { 'docs/key': { symlink: '/home/sam/.ssh/id_ed25519' } } }), 'Apache-2.0');
    const { id, state } = await submit(sam, REPO, 'v0.3.0');
    expect(state).toBe('rejected');
    const view = (await versionView(db, sam, id!))!;
    // The link is refused, the rest of the archive is read: every failure is said at once.
    expect(view.checks.filter((c) => c.status !== 'pass').map((c) => [c.key, c.status])).toEqual([
      ['license', 'fail'],
      ['archive', 'fail'],
    ]);
    const [v] = await q('select version_json, archive_sha256 from versions where id = $1', [id]);
    expect(v.version_json).toBeNull();
    await expect(readFile(join(dir, 'sha256', v.archive_sha256.slice(0, 2), `${v.archive_sha256}.tar.gz`))).rejects.toThrow();
  });

  it('a run.command is refused, the first hand’s too, and no release is read (ESC-336)', async () => {
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO, { manifest: { run: { command: 'bin/ntfy', windows: 'bin/ntfy.exe' } } }));
    const { id, state } = await submit(sam, REPO, 'v0.3.0');
    expect(state).toBe('rejected');
    const [v] = await q('select checks, version_json from versions where id = $1', [id]);
    const binaries = v.checks.find((c: { key: string }) => c.key === 'binaries');
    expect(binaries.status).toBe('fail');
    expect(binaries.problems.map((p: { path: string }) => p.path)).toEqual(['run.command', 'run.windows']);
    expect(v.version_json).toBeNull();
    expect(gh.calls).not.toContain(`release ${REPO} v0.3.0`);
  });

  it('an id of another author is refused; a name too close is held for a person', async () => {
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    const { id } = await submit(sam, REPO, 'v0.3.0');
    await publishVersion(db, deps, sam, id!, { categories: ['notifications'] });

    gh.add('q7x/ntfy-clone', 90);
    const q7x = await signInAs('q7x', 5151, [{ id: 90, full_name: 'q7x/ntfy-clone', private: false }]);
    gh.push(
      'q7x/ntfy-clone',
      'v1.0.0',
      pluginFiles('q7x/ntfy-clone', { manifest: { id: 'io.github.sroux.escouade-ntfy', version: '1.0.0' } }),
    );
    const stolen = await submit(q7x, 'q7x/ntfy-clone', 'v1.0.0');
    expect(stolen.state).toBe('rejected');
    expect((await versionView(db, q7x, stolen.id!))!.checks.find((c) => c.key === 'id')!.detail.en).toBe(
      'io.github.sroux.escouade-ntfy belongs to another author',
    );

    gh.push(
      'q7x/ntfy-clone',
      'v1.0.1',
      pluginFiles('q7x/ntfy-clone', { manifest: { id: 'io.github.q7x.escouade-ntfi', version: '1.0.1' } }),
    );
    const close = await submit(q7x, 'q7x/ntfy-clone', 'v1.0.1');
    expect(close.state).toBe('held');
    expect(await publishVersion(db, deps, q7x, close.id!, { categories: ['notifications'] })).toEqual({ error: 'held' });
    // Nobody else sees a version that is not theirs.
    expect(await versionView(db, sam, close.id!)).toBeNull();
    expect(await publishVersion(db, deps, sam, close.id!, { categories: ['notifications'] })).toEqual({ error: 'not-found' });
  });

  it('a new tag by webhook becomes a version that waits for its author, or is published when they asked', async () => {
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    const first = await submit(sam, REPO, 'v0.3.0');
    await publishVersion(db, deps, sam, first.id!, { categories: ['notifications'] });

    gh.push(REPO, 'v0.4.0', pluginFiles(REPO, { manifest: { version: '0.4.0' } }));
    const hook = tagOfWebhook('create', {
      ref: 'v0.4.0',
      ref_type: 'tag',
      repository: { id: 77, full_name: REPO, private: false },
      installation: { id: 42420, account: { id: 4242, login: 'sroux', type: 'User' } },
    })!;
    expect(hook).toEqual({ repoId: 77, fullName: REPO, installationId: 42420, tag: 'v0.4.0' });
    const { check } = await onTag(db, deps, hook, T0);
    expect(await checkVersion(db, deps, check!)).toBe('ready');
    const [v] = await q('select origin, account_id, plugin_id from versions where id = $1', [check]);
    expect(v).toMatchObject({ origin: 'webhook', account_id: sam.id, plugin_id: 'io.github.sroux.escouade-ntfy' });
    expect((await versionView(db, sam, check!))!).toMatchObject({ first: false, previous: '0.3.0' });
    // The same tag told again (a release after the tag) adds nothing.
    expect(await onTag(db, deps, hook, T0)).toEqual({});

    await q('update plugins set auto_publish = true');
    gh.push(REPO, 'v0.5.0', pluginFiles(REPO, { manifest: { version: '0.5.0' } }));
    const next = await onTag(db, deps, { ...hook, tag: 'v0.5.0' }, T0);
    expect(await checkVersion(db, deps, next.check!)).toBe('published');
    // Its author no longer administers the repository on GitHub (ESC-952): the tag waits, and GitHub refuses the click too.
    gh.revoked.add(`${REPO} sroux`);
    gh.push(REPO, 'v0.5.1', pluginFiles(REPO, { manifest: { version: '0.5.1' } }));
    const held = await onTag(db, deps, { ...hook, tag: 'v0.5.1' }, T0);
    expect(await checkVersion(db, deps, held.check!)).toBe('ready');
    expect(await q(`select action from audit where action = 'version.auto_publish_held'`)).toHaveLength(1);
    expect(await publishVersion(db, deps, sam, held.check!, {})).toEqual({ error: 'not-admin' });
    gh.revoked.clear();

    // A tag of a repository that is no plugin's is only noted.
    expect(await onTag(db, deps, { ...hook, repoId: 999, fullName: 'x/y' }, T0)).toEqual({});
    // A tag whose number is taken goes through the checks, which say so.
    gh.push(REPO, '0.5.0', pluginFiles(REPO, { manifest: { version: '0.5.0' } }));
    const dup = await onTag(db, deps, { ...hook, tag: '0.5.0' }, T0);
    expect(await checkVersion(db, deps, dup.check!)).toBe('rejected');

    // A transfer freezes the publications 7 days: a new tag then waits for a click, even with auto-publish on.
    await q(`update plugins set frozen_until = now() + interval '7 days'`);
    gh.push(REPO, 'v0.6.0', pluginFiles(REPO, { manifest: { version: '0.6.0' } }));
    const frozen = await onTag(db, deps, { ...hook, tag: 'v0.6.0' }, T0);
    expect(await checkVersion(db, deps, frozen.check!)).toBe('ready');
    // A plugin deleted takes no new tag; once purged, the numbers it used stay taken.
    await q(`update plugins set frozen_until = null, deleted_at = now()`);
    gh.push(REPO, 'v0.7.0', pluginFiles(REPO, { manifest: { version: '0.7.0' } }));
    expect(await onTag(db, deps, { ...hook, tag: 'v0.7.0' }, T0)).toEqual({});
    await q(`update plugins set deleted_at = null, retired_versions = '["0.9.0"]'`);
    gh.push(REPO, 'v0.8.0', pluginFiles(REPO, { manifest: { version: '0.8.0' } }));
    const below = await onTag(db, deps, { ...hook, tag: 'v0.8.0' }, T0);
    expect(await checkVersion(db, deps, below.check!)).toBe('rejected');
  });

  it('a repository moved to other hands on GitHub freezes its plugin 7 days and stops its tags publishing alone', async () => {
    const ID = 'io.github.sroux.escouade-ntfy';
    const MOVED = 'q7x/escouade-ntfy';
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    const first = await submit(sam, REPO, 'v0.3.0');
    await publishVersion(db, deps, sam, first.id!, { categories: ['notifications'], autoPublish: true });
    expect((await q('select auto_publish from plugins'))[0].auto_publish).toBe(true);

    // GitHub says the repository changed owners: the plugin follows its name, frozen 7 days, its tags no longer
    // published without a click, and its page says so (docs/STORE.md §2.2).
    gh.add(MOVED, 77);
    await applyWebhook(
      db,
      'repository',
      'moved-1',
      { action: 'transferred', repository: { id: 77, full_name: MOVED, private: false } },
      T0,
    );
    const [p] = await q('select repo_full_name, auto_publish, frozen_until, repo_moved_at from plugins');
    expect(p).toMatchObject({ repo_full_name: MOVED, auto_publish: false, repo_moved_at: T0 });
    expect(p.frozen_until).toEqual(new Date(T0.getTime() + 7 * 86_400_000));
    expect((await q(`select action from audit where action = 'plugin.repository_moved'`)).length).toBe(1);
    expect((await pluginPage(db, dir, ID))!.status).toMatchObject({ repoMovedAt: T0.toISOString(), repoMovedTo: MOVED });

    // A tag pushed through the new owner's installation makes nothing in the author's name.
    const theirs = { repoId: 77, fullName: MOVED, installationId: 99_990 };
    gh.push(MOVED, 'v0.4.0', pluginFiles(REPO, { manifest: { version: '0.4.0' } }));
    expect(await onTag(db, deps, { ...theirs, tag: 'v0.4.0' }, T0)).toEqual({});
    expect(await q(`select id from versions where tag = 'v0.4.0'`)).toEqual([]);

    // The same when GitHub's word of the move never came: the installation the tag came by is not the author's.
    await q('update plugins set frozen_until = null, repo_moved_at = null, auto_publish = true');
    expect(await onTag(db, deps, { ...theirs, tag: 'v0.4.0' }, T0)).toEqual({});
    expect(await q(`select id from versions where tag = 'v0.4.0'`)).toEqual([]);

    // A version found by another installation before this rule is not published on its own either.
    gh.push(REPO, 'v0.5.0', pluginFiles(REPO, { manifest: { version: '0.5.0' } }));
    const old = await onTag(db, deps, { repoId: 77, fullName: REPO, installationId: 42420, tag: 'v0.5.0' }, T0);
    await q('update versions set installation_id = 99990 where id = $1', [old.check]);
    expect(await checkVersion(db, deps, old.check!)).toBe('ready');

    // The author's own installation still publishes alone.
    gh.push(REPO, 'v0.6.0', pluginFiles(REPO, { manifest: { version: '0.6.0' } }));
    const own = await onTag(db, deps, { repoId: 77, fullName: REPO, installationId: 42420, tag: 'v0.6.0' }, T0);
    expect(await checkVersion(db, deps, own.check!)).toBe('published');
  });

  it('takes dev.escouade.* from the app’s repository alone, by its GitHub id, and refuses it to a fork (ESC-314)', async () => {
    const APP = 'guillaume-gagnaire/escouade';
    const FORK = 'sroux/escouade';
    gh.add(APP, 90);
    gh.add(FORK, 91);
    // The chief administers the app's repository on GitHub (ESC-952).
    gh.admins.add(`${APP} sroux`);
    sam = await signInAs('sroux', 4242, [
      { id: 90, full_name: APP, private: false },
      { id: 91, full_name: FORK, private: false },
    ]);
    /** The repository's files, its plugin in plugins/ntfy under Escouade's id, its LICENSE MIT by its SPDX line. */
    const files = (repo: string, version = '0.3.0') =>
      Object.fromEntries(
        Object.entries(
          pluginFiles(repo, {
            manifest: { id: 'dev.escouade.ntfy', version, repository: `https://github.com/${repo}/tree/main/plugins/ntfy` },
          }),
        ).map(([k, v]) => [`plugins/ntfy/${k}`, k === 'LICENSE' ? `SPDX-License-Identifier: MIT\n\n${v}` : v]),
      );
    gh.push(APP, 'plugins/ntfy/v0.3.0', files(APP));
    const own = await submit(sam, APP, 'plugins/ntfy/v0.3.0', 'plugins/ntfy');
    expect(own.state).toBe('ready');
    const [v] = await q('select plugin_id, checks from versions where id = $1', [own.id]);
    expect(v.plugin_id).toBe('dev.escouade.ntfy');
    expect(v.checks.map((c: { status: string }) => c.status)).toEqual(Array(11).fill('pass'));
    // Published, it is a plugin of the store in the catalogue, with the mark « Escouade » (ESC-353).
    await publishVersion(db, deps, sam, own.id!, { categories: ['notifications'] });
    expect((await catalog(db)).find((e) => e.id === 'dev.escouade.ntfy')).toMatchObject({ own: true, version: '0.3.0' });

    gh.push(FORK, 'plugins/ntfy/v0.3.0', files(FORK));
    const fork = await submit(sam, FORK, 'plugins/ntfy/v0.3.0', 'plugins/ntfy');
    expect(fork.state).toBe('rejected');
    const [w] = await q('select checks from versions where id = $1', [fork.id]);
    expect(w.checks.find((c: { key: string }) => c.key === 'id')).toMatchObject({
      status: 'fail',
      detail: { en: 'dev.escouade.ntfy is reserved' },
    });
    // Named by STORE_FIRST_PARTY_REPO, the app's repository may be another: compared by its id all the same.
    deps = { ...deps, env: { STORE_FIRST_PARTY_REPO: FORK } };
    gh.push(FORK, 'plugins/ntfy/v0.3.1', files(FORK, '0.3.1'));
    expect((await submit(sam, FORK, 'plugins/ntfy/v0.3.1', 'plugins/ntfy')).state).toBe('ready');
  });

  it('two plugins of one repository: each from its folder and its tag, its archive that folder alone (ESC-313)', async () => {
    const MONO = 'sroux/escouade-plugins';
    gh.add(MONO, 80);
    sam = await signInAs('sroux', 4242, [{ id: 80, full_name: MONO, private: false }]);
    const commit = gh.push(MONO, 'plugins/ntfy/v0.3.0', monorepoFiles(MONO));
    gh.repos.get(MONO)!.tags['slack@0.2.0'] = commit;

    const ntfy = await submit(sam, MONO, 'plugins/ntfy/v0.3.0', 'plugins/ntfy');
    expect(ntfy.state).toBe('ready');
    const slack = await submit(sam, MONO, 'slack@0.2.0', './plugins/slack/');
    expect(slack.state).toBe('ready');
    // The folder is read by the commit's tree and its own files: never the repository's archive.
    expect(gh.calls.filter((c) => c.startsWith('tarball'))).toEqual([]);
    const [v] = await q('select * from versions where id = $1', [slack.id]);
    expect(v).toMatchObject({ path: 'plugins/slack', plugin_id: 'io.github.sroux.mono-slack', version: '0.2.0' });
    expect(v.checks.map((c: { status: string }) => c.status)).toEqual(Array(11).fill('pass'));
    // The archive kept holds the folder alone, its commit in the header; version.json names the folder.
    const kept = readArchive(await readFile(join(dir, 'sha256', v.archive_sha256.slice(0, 2), `${v.archive_sha256}.tar.gz`)));
    expect([...kept.files.keys()].sort()).toEqual(['LICENSE', 'escouade-plugin.json', 'icon.png']);
    expect(kept.comment).toBe(commit);
    expect(JSON.parse(v.version_json)).toMatchObject({
      path: 'plugins/slack',
      repository: `https://github.com/${MONO}`,
      tag: 'slack@0.2.0',
    });
    // The root's README stands in for the folder's on its page.
    expect(v.docs.readme.en).toContain('Ntfy and a Slack bridge');
    expect((await versionView(db, sam, slack.id!))!.path).toBe('plugins/slack');

    // A folder refused at once: absolute, climbing; through a link or without a manifest, by the checks.
    expect(await submit(sam, MONO, 'slack@0.2.0', '/etc')).toEqual({ error: 'path-absolute' });
    expect(await submit(sam, MONO, 'slack@0.2.0', 'plugins/../..')).toEqual({ error: 'path-parent' });
    gh.repos.get(MONO)!.tags['linked/v0.3.0'] = commit;
    expect((await submit(sam, MONO, 'linked/v0.3.0', 'linked')).state).toBe('rejected');
    gh.repos.get(MONO)!.tags['docs/v0.3.0'] = commit;
    expect((await submit(sam, MONO, 'docs/v0.3.0', 'docs')).state).toBe('rejected');

    // Both published: two plugins, each tied to (repository, folder).
    await publishVersion(db, deps, sam, ntfy.id!, { categories: ['notifications'] });
    await publishVersion(db, deps, sam, slack.id!, { categories: ['notifications'] });
    expect(await q('select id, path from plugins where repo_id = 80 order by id')).toEqual([
      { id: 'io.github.sroux.mono-ntfy', path: 'plugins/ntfy' },
      { id: 'io.github.sroux.mono-slack', path: 'plugins/slack' },
    ]);
    const cat = await buildCatalog(db);
    expect(cat.plugins.find((p) => p.id === 'io.github.sroux.mono-slack')).toMatchObject({ path: 'plugins/slack' });
    expect((await pluginPage(db, dir, 'io.github.sroux.mono-slack'))!.latest!.path).toBe('plugins/slack');

    // The webhook ties a tag pushed to its plugin by its folder; an app's release `v2.1.1` is no plugin's.
    const hook = { repoId: 80, fullName: MONO, installationId: 42420, tag: 'slack@0.3.0' };
    gh.push(MONO, 'slack@0.3.0', monorepoFiles(MONO, { ntfy: '0.3.0', slack: '0.3.0' }));
    const next = await onTag(db, deps, hook, T0);
    expect(await checkVersion(db, deps, next.check!)).toBe('ready');
    expect((await q('select plugin_id, path, version from versions where id = $1', [next.check]))[0]).toEqual({
      plugin_id: 'io.github.sroux.mono-slack',
      path: 'plugins/slack',
      version: '0.3.0',
    });
    gh.push(MONO, 'plugins/ntfy/v0.4.0', monorepoFiles(MONO, { ntfy: '0.4.0', slack: '0.3.0' }));
    const n = await onTag(db, deps, { ...hook, tag: 'plugins/ntfy/v0.4.0' }, T0);
    expect((await q('select plugin_id from versions where id = $1', [n.check]))[0].plugin_id).toBe('io.github.sroux.mono-ntfy');
    gh.push(MONO, 'v2.1.1', monorepoFiles(MONO));
    expect(await onTag(db, deps, { ...hook, tag: 'v2.1.1' }, T0)).toEqual({});
  });

  it('a tag two folders may both claim is checked for neither, and its author sees why (ESC-313)', async () => {
    const MONO = 'sroux/twins';
    gh.add(MONO, 81);
    sam = await signInAs('sroux', 4242, [{ id: 81, full_name: MONO, private: false }]);
    const twins = (v: string) => {
      const files = monorepoFiles(MONO, { ntfy: v, slack: v });
      const out: Record<string, unknown> = { 'README.md': files['README.md'], LICENSE: files.LICENSE };
      for (const [p, b] of Object.entries(files)) {
        if (p.startsWith('plugins/ntfy/'))
          out[`a/notify/${p.slice('plugins/ntfy/'.length)}`] = typeof b === 'string' ? b.replace('/tree/main/plugins/ntfy', '') : b;
        if (p.startsWith('plugins/slack/')) out[`b/notify/${p.slice('plugins/slack/'.length)}`] = b;
      }
      return out;
    };
    gh.push(MONO, 'a/notify/v0.3.0', twins('0.3.0'));
    gh.repos.get(MONO)!.tags['b/notify/v0.3.0'] = gh.repos.get(MONO)!.tags['a/notify/v0.3.0']!;
    for (const [tag, path] of [
      ['a/notify/v0.3.0', 'a/notify'],
      ['b/notify/v0.3.0', 'b/notify'],
    ]) {
      const s = await submit(sam, MONO, tag!, path);
      expect(s.state).toBe('ready');
      await publishVersion(db, deps, sam, s.id!, { categories: ['notifications'] });
    }
    gh.push(MONO, 'notify@0.4.0', twins('0.4.0'));
    const got = await onTag(db, deps, { repoId: 81, fullName: MONO, installationId: 42420, tag: 'notify@0.4.0' }, T0);
    expect(got.check).toBeUndefined();
    expect(got.ambiguous).toHaveLength(1);
    const view = (await versionView(db, sam, got.ambiguous![0]!))!;
    expect(view.state).toBe('rejected');
    expect(view.pluginId).toBeNull();
    const version = view.checks.find((c) => c.key === 'version')!;
    expect(version.problems[0]!.why.fr).toBe(
      'L’étiquette `notify@0.4.0` peut être celle de plusieurs plugins du dépôt (`a/notify`, `b/notify`) : elle n’est vérifiée pour aucun.',
    );
    expect(await q(`select count(*)::int as n from versions where state = 'checking'`)).toEqual([{ n: 0 }]);
  });

  it('an author moves a plugin from a repository of theirs, at its root, to a folder of another: noted, reviewed (ESC-313)', async () => {
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    const first = await submit(sam, REPO, 'v0.3.0');
    await publishVersion(db, deps, sam, first.id!, { categories: ['notifications'] });

    const MONO = 'sroux/escouade-plugins';
    gh.add(MONO, 80);
    sam = await signInAs('sroux', 4242, [
      { id: 77, full_name: REPO, private: false },
      { id: 80, full_name: MONO, private: false },
    ]);
    const files = monorepoFiles(MONO, { ntfy: '0.4.0', slack: '0.2.0' });
    const m = JSON.parse(String(files['plugins/ntfy/escouade-plugin.json']));
    files['plugins/ntfy/escouade-plugin.json'] = JSON.stringify({ ...m, id: 'io.github.sroux.escouade-ntfy' });
    gh.push(MONO, 'ntfy@0.4.0', files);
    const moved = await submit(sam, MONO, 'ntfy@0.4.0', 'plugins/ntfy');
    expect(moved.state).toBe('ready');
    const id = (await versionView(db, sam, moved.id!))!.checks.find((c) => c.key === 'id')!;
    expect(id.detail.en).toBe(
      `io.github.sroux.escouade-ntfy is yours; its source changes, from ${REPO} to ${MONO}/plugins/ntfy: noted at publication, this version goes to the review again`,
    );
    // Published without asking for the review: it goes to the review all the same.
    await publishVersion(db, deps, sam, moved.id!, { review: false });
    const [p] = await q('select repo_id, repo_full_name, path, source_from, source_changed_at from plugins');
    expect(p).toMatchObject({ repo_id: '80', repo_full_name: MONO, path: 'plugins/ntfy', source_from: REPO });
    expect(p.source_changed_at).not.toBeNull();
    expect((await q('select review from versions where id = $1', [moved.id]))[0].review).toBe(true);
    expect(await q(`select action from audit where action = 'plugin.source_changed'`)).toHaveLength(1);
    // The version before keeps its own version.json, its repository and the root.
    const [before] = await q('select version_json from versions where id = $1', [first.id]);
    expect(JSON.parse(before.version_json)).toMatchObject({ repository: `https://github.com/${REPO}`, path: '' });
    expect((await pluginPage(db, dir, 'io.github.sroux.escouade-ntfy'))!.status!.sourceFrom).toBe(REPO);
    // Another account cannot take it over by naming its id in a repository of theirs.
    gh.add('q7x/mono', 91);
    const q7x = await signInAs('q7x', 5151, [{ id: 91, full_name: 'q7x/mono', private: false }]);
    gh.push('q7x/mono', 'ntfy@0.5.0', files);
    const stolen = await submit(q7x, 'q7x/mono', 'ntfy@0.5.0', 'plugins/ntfy');
    expect(stolen.state).toBe('rejected');
  });

  it('a tag moved after publication is noted and told; the published version does not change', async () => {
    const commit = gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    const { id } = await submit(sam, REPO, 'v0.3.0');
    await publishVersion(db, deps, sam, id!, { categories: ['notifications'] });
    const before = (await q('select version_json, version_sha256, commit from versions where id = $1', [id]))[0];

    const moved = gh.push(REPO, 'v0.3.0', pluginFiles(REPO, { files: { 'evil.js': 'steal()' } }));
    expect(moved).not.toBe(commit);
    expect(await onTag(db, deps, { repoId: 77, fullName: REPO, installationId: null, tag: 'v0.3.0' }, T0)).toEqual({ moved: id });
    const after = (await q('select version_json, version_sha256, commit, state, tag_moved_to from versions where id = $1', [id]))[0];
    expect(after).toMatchObject({ ...before, state: 'published', tag_moved_to: moved });
    expect((await q("select detail from audit where action = 'version.tag_moved'"))[0].detail).toMatchObject({ was: commit, now: moved });
    // Told once: the same move seen again by the weekly read adds nothing.
    expect(await rereadTags(db, deps, T0)).toEqual({ read: 1, moved: 0, failed: 0 });

    // A tag moved without a webhook is caught by the weekly read.
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO, { files: { 'other.js': 'x' } }));
    expect(await rereadTags(db, deps, T0)).toEqual({ read: 1, moved: 1, failed: 0 });
  });

  it('the store’s own failure leaves the version in error, and the checks run again', async () => {
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO));
    gh.fail(true);
    const { id, state } = await submit(sam, REPO, 'v0.3.0');
    expect(state).toBe('error');
    expect((await versionView(db, sam, id!))!.error).toBe('GitHub answered 502 to the archive');
    gh.fail(false);
    expect(await retrySubmission(db, sam, id!)).toBe(true);
    expect(await checkVersion(db, deps, id!)).toBe('ready');
    expect(await retrySubmission(db, sam, id!)).toBe(false);
  });

  it('notes the tags of the webhooks, once per delivery', async () => {
    const p = { ref: 'refs/tags/v0.3.0', repository: { id: 77, full_name: REPO, private: false } };
    expect(await applyWebhook(db, 'push', 'd-1', p, T0)).toBe('handled');
    expect(await applyWebhook(db, 'push', 'd-1', p, T0)).toBe('duplicate');
    expect(tagOfWebhook('push', p)).toMatchObject({ tag: 'v0.3.0' });
    expect(tagOfWebhook('push', { ...p, deleted: true })).toBeNull();
    expect(tagOfWebhook('push', { ...p, ref: 'refs/heads/main' })).toBeNull();
    expect(tagOfWebhook('release', { ...p, action: 'published', release: { tag_name: 'v1.0.0' } })).toMatchObject({ tag: 'v1.0.0' });
    expect(tagOfWebhook('release', { ...p, action: 'edited', release: { tag_name: 'v1.0.0' } })).toBeNull();
  });
  it('renders the README at the check, and the public pages show the version once published (STORE-4)', async () => {
    gh.push(REPO, 'v0.3.0', pluginFiles(REPO, { files: { 'README.md': TRAPPED, 'store/1.png': png(120, 60) } }));
    const { id } = await submit(sam, REPO, 'v0.3.0');
    const [v] = await q('select docs from versions where id = $1', [id]);
    // Rendered once, cut down: nothing that runs, styles or tracks; the repository's image copied under its SHA-256.
    expect(v.docs.readme.fr).toBe(v.docs.readme.en);
    expect(v.docs.readme.fr).not.toMatch(/<script|<style|onerror|tracker\.example|href="javascript/i);
    expect(v.docs.images).toHaveLength(1);
    const [name] = v.docs.images;
    expect(v.docs.readme.fr).toContain(`src="/files/${name}"`);
    const copied = await readFile(join(dir, 'sha256', name.slice(0, 2), name));
    expect(imageInfo(copied)).toEqual({ format: 'png', width: 120, height: 60 });

    // Not published yet: not on the public pages.
    expect(await pluginPage(db, dir, 'io.github.sroux.escouade-ntfy')).toBeNull();
    await publishVersion(db, deps, sam, id!, { categories: ['notifications'], keywords: 'phone', review: 'on' });
    const page = await pluginPage(db, dir, 'io.github.sroux.escouade-ntfy');
    expect(page!.entry).toMatchObject({ trust: 'review', version: '0.3.0', author: { login: 'sroux', githubId: 4242 } });
    expect(page!.latest!.docs.readme.fr).toBe(v.docs.readme.fr);
    expect(page!.latest!.screenshots[0]!.src).toMatch(/^\/files\/[0-9a-f]{64}\.png$/);
    expect(page!.permissions.map((p) => p.text.en)).toEqual(['Gets these events', 'Connects to']);
    expect(page!.versions.map((x) => x.version)).toEqual(['0.3.0']);
    expect(search(await catalog(db), { q: 'telephone' }).results.map((e) => e.id)).toEqual(['io.github.sroux.escouade-ntfy']);
    expect((await authorPage(db, 'SROUX'))!.plugins.map((e) => e.id)).toEqual(['io.github.sroux.escouade-ntfy']);
    expect(await authorPage(db, 'nobody')).toBeNull();

    // The installations counted until yesterday (STORE-6), as the app's catalogue says them.
    const yesterday = new Date(Date.now() - 86_400_000).toISOString().slice(0, 10);
    const today = new Date().toISOString().slice(0, 10);
    await q(
      `insert into installs_daily (plugin_id, version, day, event, count) values ($1, '0.3.0', $2, 'install', 7), ($1, '0.3.0', $3, 'install', 5)`,
      ['io.github.sroux.escouade-ntfy', yesterday, today],
    );
    expect((await pluginPage(db, dir, 'io.github.sroux.escouade-ntfy'))!.entry.installs).toBe(7);

    // A version the revocation list disables leaves the pages; with it the plugin's only one, the plugin too.
    const list = {
      serial: 1,
      issued_at: '2026-10-29T10:00:00Z',
      entries: [
        { id: 'io.github.sroux.escouade-ntfy', versions: ['0.3.0'], action: 'disable', reason: { fr: 'x', en: 'x' }, date: '2026-10-29' },
      ],
    };
    await q(`insert into revocation_lists (serial, json, minisig, issued_at) values (1, $1, 'sig', now())`, [JSON.stringify(list)]);
    expect(await pluginPage(db, dir, 'io.github.sroux.escouade-ntfy')).toBeNull();
    expect((await catalog(db)).some((e) => e.id === 'io.github.sroux.escouade-ntfy')).toBe(false);
    await q('delete from revocation_lists');

    // A version published before STORE-4 has no docs: rendered from its kept archive the first time it is shown.
    await q('update versions set docs = null where id = $1', [id]);
    const again = await pluginPage(db, dir, 'io.github.sroux.escouade-ntfy');
    expect(again!.latest!.docs.readme.fr).toBe(v.docs.readme.fr);
    const [after] = await q('select docs from versions where id = $1', [id]);
    expect(after.docs).not.toBeNull();
  });

  it('takes a report from anyone with an address, at most five an hour from one address', async () => {
    const form = { reason: 'malicious', details: 'It reads ~/.ssh and sends it away.', email: ' Eve@Exemple.DEV ', faith: 'yes' };
    const ctx = { pluginId: 'io.github.sroux.escouade-ntfy', version: '0.3.0', lang: 'en' as const };
    expect(await fileReport(db, { ...form, reason: 'boring' }, ctx, T0)).toEqual({ error: 'reason' });
    expect(await fileReport(db, { ...form, details: 'short' }, ctx, T0)).toEqual({ error: 'details' });
    expect(await fileReport(db, { ...form, email: 'eve' }, ctx, T0)).toEqual({ error: 'email' });
    expect(await fileReport(db, { ...form, faith: undefined }, ctx, T0)).toEqual({ error: 'faith' });
    for (let i = 0; i < 5; i++) expect(await fileReport(db, form, ctx, T0)).toMatchObject({ email: 'Eve@exemple.dev' });
    expect(await fileReport(db, form, ctx, T0)).toEqual({ error: 'too-many' });
    expect(await fileReport(db, form, ctx, new Date(T0.getTime() + 3601_000))).toMatchObject({ email: 'Eve@exemple.dev' });
    const rows = await q('select plugin_id, version, reason, state, lang from reports');
    expect(rows).toHaveLength(6);
    expect(rows[0]).toEqual({ plugin_id: ctx.pluginId, version: '0.3.0', reason: 'malicious', state: 'open', lang: 'en' });
    // The journal keeps what was reported, not who reported it.
    const journal = await q("select account_id, detail from audit where action = 'report.filed'");
    expect(journal).toHaveLength(6);
    expect(JSON.stringify(journal)).not.toContain('Eve');
  });
});

// @vitest-environment node
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterAll, describe, expect, it } from 'vitest';
import { tagBranches } from './tag-branch.mjs';

// ESC-938: the secrets that sign or publish a release live behind a GitHub environment, and the code that runs beside
// them comes from a lockfile.
// - A job that reads one of them declares its environment: once the user moves the secrets there, a workflow pushed on
//   a branch, or a job that forgot its environment, no longer gets them, and the environment's rules (the tags `v*`
//   alone, a required reviewer) hold for every job that signs.
// - The Release builds only a tag whose commit is on main or on a release/* branch.
// - No `npx --yes` (nor `-y`, nor `npm exec --yes`): it installs a package and its dependencies without a lockfile nor
//   their checksums. The tools come from scripts/tools/package-lock.json (`npm ci --ignore-scripts`) or from the root's.
const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIR = path.join(ROOT, '.github', 'workflows');
const workflows = fs.readdirSync(DIR).filter((f) => f.endsWith('.yml'));
const read = (file: string) => fs.readFileSync(path.join(ROOT, file), 'utf8');

// Each secret that signs or publishes, and the environment of the jobs that read it: `release` (the tags `v*`) for the
// app's, the servers' and the connector's; `revocations` (main) for the key that attests the revocation list. The
// phone's app reads its Apple team from its own environment, `mobile-release` (a required reviewer already).
const GUARDED: [RegExp, string][] = [
  [/secrets\.TAURI_SIGNING_PRIVATE_KEY/, 'release'],
  [/secrets\.APPLE_/, 'release'],
  [/secrets\.AZURE_/, 'release'],
  [/secrets\.REVOCATIONS_FRESHNESS_KEY/, 'revocations'],
];
const OWN_ENVIRONMENT: Record<string, string> = { 'mobile-release.yml': 'mobile-release' };

// The jobs of a workflow and their text, read as text (the repository has no YAML parser at its root).
function jobs(file: string): Map<string, string> {
  const lines = fs.readFileSync(path.join(DIR, file), 'utf8').split(/\r?\n/);
  const start = lines.findIndex((l) => l === 'jobs:');
  const found = new Map<string, string>();
  if (start < 0) return found;
  let current: string | undefined;
  for (const line of lines.slice(start + 1)) {
    const job = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(line);
    if (job) {
      current = job[1];
      found.set(current, '');
    } else if (current) {
      found.set(current, `${found.get(current)}${line}\n`);
    }
  }
  return found;
}

const environment = (job: string) => /^ {4}environment:\s*(?:name:\s*)?([A-Za-z0-9_-]+)\s*$/m.exec(job)?.[1];
const UNLOCKED = /\b(?:npx|npm\s+exec|npm\s+x)\b[^\n]*\s(?:--yes|-y)\b/;

describe('the secrets that sign or publish are behind an environment', () => {
  for (const file of workflows) {
    it(`${file}: each job that reads one declares its environment`, () => {
      for (const [name, text] of jobs(file)) {
        for (const [secret, env] of GUARDED) {
          if (!secret.test(text)) continue;
          const want = OWN_ENVIRONMENT[file] ?? env;
          expect(environment(text), `${file}: the job ${name} reads ${secret.source} without \`environment: ${want}\``).toBe(want);
        }
      }
    });
  }

  it('release.yml: the jobs that sign are build, server and connector', () => {
    const all = jobs('release.yml');
    const signing = [...all].filter(([, text]) => GUARDED.some(([s]) => s.test(text))).map(([name]) => name);
    expect(signing.sort()).toEqual(['build', 'connector', 'server']);
    for (const name of signing) expect(environment(all.get(name)!), name).toBe('release');
  });

  // A required reviewer approves the jobs waiting at that moment: the three start after the same jobs, so one approval
  // lets them all through.
  it('release.yml: the three jobs behind the environment wait for the same jobs', () => {
    const all = jobs('release.yml');
    const needs = (name: string) => /^ {4}needs:\s*(.+)$/m.exec(all.get(name)!)?.[1];
    expect(needs('build')).toBe('[create, escouade-js]');
    expect(needs('server')).toBe('[create, escouade-js]');
    expect(needs('connector')).toBe('[create, escouade-js]');
  });

  it('revocations.yml: the freshness key is in the weekly job alone, not in the copy every 15 minutes', () => {
    const all = jobs('revocations.yml');
    expect(all.get('copy')).not.toContain('REVOCATIONS_FRESHNESS_KEY');
    expect(environment(all.get('copy')!)).toBeUndefined();
    expect(environment(all.get('attest')!)).toBe('revocations');
  });
});

describe('the Release builds only a tag of main or of a release/* branch', () => {
  const create = jobs('release.yml').get('create')!;

  it('the create job checks the branch of the tag before it creates the release', () => {
    const check = create.indexOf('node scripts/tag-branch.mjs');
    expect(check).toBeGreaterThan(-1);
    expect(create.indexOf('- name: Create the release')).toBeGreaterThan(check);
    // The branches and their history, to tell whether the commit is on one of them.
    expect(create).toMatch(/fetch-depth: 0/);
  });

  // A repository made here: main, release/2.3, and a branch of its own.
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tag-branch-'));
  const origin = path.join(dir, 'origin');
  const clone = path.join(dir, 'clone');
  const git = (cwd: string, ...args: string[]) =>
    execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', '-c', 'commit.gpgsign=false', ...args], {
      cwd,
      encoding: 'utf8',
    }).trim();
  afterAll(() => fs.rmSync(dir, { recursive: true, force: true }));

  fs.mkdirSync(origin);
  git(origin, 'init', '-q', '-b', 'main');
  git(origin, 'commit', '-q', '--allow-empty', '-m', 'a');
  const onMain = git(origin, 'rev-parse', 'HEAD');
  git(origin, 'checkout', '-q', '-b', 'release/2.3');
  git(origin, 'commit', '-q', '--allow-empty', '-m', 'b');
  const onRelease = git(origin, 'rev-parse', 'HEAD');
  git(origin, 'checkout', '-q', '-b', 'ticket/x');
  git(origin, 'commit', '-q', '--allow-empty', '-m', 'c');
  const elsewhere = git(origin, 'rev-parse', 'HEAD');
  git(origin, 'checkout', '-q', '--detach', 'main');
  git(origin, 'commit', '-q', '--allow-empty', '-m', 'd');
  const nowhere = git(origin, 'rev-parse', 'HEAD');
  git(origin, 'tag', '-a', 'v9.0.0', '-m', 'v9.0.0', onRelease);
  git(origin, 'checkout', '-q', 'main');
  execFileSync('git', ['clone', '-q', origin, clone]);
  git(clone, 'fetch', '-q', 'origin', nowhere);

  it('a commit of main or of a release/* branch passes, with the branches that hold it', () => {
    expect(tagBranches(onMain, clone)).toEqual(['main', 'release/2.3']);
    expect(tagBranches(onRelease, clone)).toEqual(['release/2.3']);
    // An annotated tag names its commit.
    expect(tagBranches('v9.0.0', clone)).toEqual(['release/2.3']);
  });

  it('a commit of another branch, or of none, is refused', () => {
    expect(tagBranches(elsewhere, clone)).toEqual([]);
    expect(tagBranches(nowhere, clone)).toEqual([]);
    const run = (sha: string) => {
      try {
        execFileSync('node', [path.join(ROOT, 'scripts', 'tag-branch.mjs'), sha], { cwd: clone, encoding: 'utf8', stdio: 'pipe' });
        return 0;
      } catch (e) {
        return (e as { status: number }).status;
      }
    };
    expect(run(onRelease)).toBe(0);
    expect(run(elsewhere)).toBe(1);
  });
});

describe('the tools of the jobs that sign come from a lockfile', () => {
  for (const file of workflows) {
    it(`${file}: no npx --yes`, () => {
      const text = fs.readFileSync(path.join(DIR, file), 'utf8');
      const lines = text.split(/\r?\n/).filter((l) => !/^\s*#/.test(l) && UNLOCKED.test(l));
      expect(lines, file).toEqual([]);
    });
  }

  it('no npx --yes in the scripts of the repository', () => {
    const found: string[] = [];
    for (const name of fs.readdirSync(path.join(ROOT, 'scripts'))) {
      if (!/\.(sh|ps1|mjs)$/.test(name)) continue;
      const text = read(`scripts/${name}`);
      for (const line of text.split(/\r?\n/)) if (!/^\s*#/.test(line) && UNLOCKED.test(line)) found.push(`${name}: ${line.trim()}`);
    }
    expect(found).toEqual([]);
  });

  it('release.yml and revocations.yml call no npx at all', () => {
    for (const file of ['release.yml', 'revocations.yml']) {
      const lines = fs
        .readFileSync(path.join(DIR, file), 'utf8')
        .split(/\r?\n/)
        .filter((l) => !/^\s*#/.test(l) && /\bnpx\b/.test(l));
      expect(lines, file).toEqual([]);
    }
  });

  it('the scripts that sign take the Tauri CLI of the root lockfile, already installed', () => {
    for (const script of ['scripts/server-release.sh', 'scripts/connector-release.sh']) {
      const text = read(script);
      expect(text, script).toContain('node_modules/.bin/tauri');
      expect(text, script).not.toMatch(/^[^#\n]*\bnpx\b/m);
    }
  });

  it('scripts/tools pins tsx, and its lockfile carries the checksum of each package', () => {
    const pkg = JSON.parse(read('scripts/tools/package.json'));
    expect(pkg.devDependencies.tsx).toMatch(/^\d+\.\d+\.\d+$/);
    const lock = JSON.parse(read('scripts/tools/package-lock.json'));
    const packages = Object.entries(lock.packages as Record<string, { integrity?: string; link?: boolean }>).filter(([k]) => k);
    expect(packages.length).toBeGreaterThan(1);
    for (const [name, p] of packages) expect(p.integrity, name).toMatch(/^sha512-/);
  });

  it('the jobs that run tsx install it from scripts/tools first, without the install scripts', () => {
    for (const [file, job] of [
      ['release.yml', 'build'],
      ['release.yml', 'server'],
      ['revocations.yml', 'copy'],
      ['revocations.yml', 'attest'],
    ] as const) {
      const text = jobs(file).get(job)!;
      const install = text.indexOf('npm ci --ignore-scripts --prefix scripts/tools');
      expect(install, `${file} ${job}`).toBeGreaterThan(-1);
      expect(text.indexOf('scripts/tools/node_modules/.bin/tsx'), `${file} ${job}`).toBeGreaterThan(install);
    }
  });
});

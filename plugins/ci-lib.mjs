// What plugins/ci.mjs decides without running anything: the sort of a plugin, what its folder must hold, which plugins a
// change touches. Its tests are in scripts/plugins-ci.test.ts.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

export const MANIFEST = 'escouade-plugin.json';

/**
 * The plugins in `run.wasm` that stand on a version of a crate not on crates.io yet, and that version. Without it they
 * cannot have their Cargo.lock, so neither `escouade-plugin validate` nor `build` takes them: `ci.mjs` skips both and plays
 * the module of `scripts/plugins-wasm.sh`, compiled against `crates/`. Out of this list once the crate is published, their
 * Cargo.lock written again (`sh scripts/plugin-lock.sh <name>`). GitHub 2.3.0 (ESC-452: a pull request read whole) waits for
 * escouade-plugin-kit 0.1.3 and escouade-plugin-protocol 0.1.4 (0.1.3, published from main with the 2.2.3, lacks the types of the
 * pull requests); since ESC-494 (« Ta relecture »: a review's range, side and commit read), kit 0.1.5 and protocol 0.1.6.
 * Azure DevOps 2.3.0 (ESC-39: a pull request read whole, a line commented, a thread reopened) stands on the same kit. Both
 * left the list on 2026-12-03, kit 0.1.5 and protocol 0.1.7 published. Grok Build 2.3.0 (ESC-22) stands on the sign-in of
 * its harness by `authenticate` (ESC-20): escouade-acp 0.1.8 and escouade-plugin-protocol 0.1.8.
 */
export const AWAITING_PUBLICATION = { grok: 'escouade-acp 0.1.8 and escouade-plugin-protocol 0.1.8' };

/**
 * What judges or builds every plugin: a change there runs them all. `crates/` is the kit and the bench's library, the
 * rest the bench's other half, the manifests' schema, the SDK of the TypeScript ones, the Rust of all, and this script.
 */
const FOR_ALL = [
  'crates/',
  'schemas/',
  'sdk/plugin/',
  'src-tauri/src/bin/escouade-plugin.rs',
  'src-tauri/src/plugins/',
  'src-tauri/Cargo.lock',
  'src-tauri/rust-toolchain.toml',
  'plugins/ci.mjs',
  'plugins/ci-lib.mjs',
  'plugins/Cargo.toml',
  'plugins/Cargo.lock',
  'plugins/rust-toolchain.toml',
];

/** `name` and `version` of the [package] of a Cargo.toml, and the folders of its path dependencies under `plugins/`. */
export function readCargo(text) {
  const section = /^\[package\]\s*$([\s\S]*?)(?=^\[|(?![\s\S]))/m.exec(text)?.[1] ?? '';
  const field = (key) => new RegExp(`^${key}\\s*=\\s*"([^"]*)"`, 'm').exec(section)?.[1];
  const plugins = [...text.matchAll(/path\s*=\s*"\.\.\/([^"./]+)\/?"/g)].map((m) => m[1]);
  return { name: field('name'), version: field('version'), plugins };
}

/** The plugin in `folder`, as ci.mjs treats it. */
export function readPlugin(folder, name) {
  const manifest = JSON.parse(readFileSync(join(folder, MANIFEST), 'utf8'));
  const has = (file) => existsSync(join(folder, file));
  const cargo = has('Cargo.toml') ? readCargo(readFileSync(join(folder, 'Cargo.toml'), 'utf8')) : null;
  return {
    name,
    id: manifest.id,
    version: manifest.version,
    // The oldest Escouade it installs on (`escouade.min`).
    min: manifest.escouade?.min ?? null,
    wasm: typeof manifest.run?.wasm === 'string',
    node: has('package.json'),
    nodeTests: has('test'),
    cargo,
  };
}

/**
 * The version of Escouade a plugin is judged for: `since` (the one that serves its sort), or its own `escouade.min` when
 * it asks for a newer one (Prime Agent's 2.2.2, ESC-485): judged for an older app, it would be refused as too new.
 */
export function judgedFor(since, min) {
  const parts = (v) => String(v).replace(/-.*/, '').split('.').map(Number);
  if (!min) return since;
  const [a, b] = [parts(since), parts(min)];
  for (let i = 0; i < 3; i++) if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0) ? since : min;
  return since;
}

/** The plugins of `folder`, by the name of their subfolder. */
export function listPlugins(folder) {
  return readdirSync(folder, { withFileTypes: true })
    .filter((d) => d.isDirectory() && existsSync(join(folder, d.name, MANIFEST)))
    .map((d) => readPlugin(join(folder, d.name), d.name));
}

/** What is wrong with the folder of `plugin`, whatever its sort, in sentences. */
export function problemsOf(folder, plugin) {
  const problems = [];
  for (const file of ['LICENSE', 'CHANGELOG.md']) {
    const path = join(folder, file);
    if (!existsSync(path) || statSync(path).size === 0) problems.push(`${file} is missing or empty`);
  }
  const { cargo } = plugin;
  if (cargo) {
    if (!cargo.name || !cargo.version) problems.push('Cargo.toml has no [package] name and version');
    // A module's manifest says its own version, as the store reads it.
    if (cargo.version && cargo.version !== plugin.version) {
      problems.push(`${MANIFEST} says version ${plugin.version}, Cargo.toml ${cargo.version}`);
    }
  }
  return problems;
}

/**
 * Those of `plugins` that `files` (paths from the repository's root, in `/`) touch: their folder, or a plugin they
 * depend on by path, and all of them for a file of FOR_ALL.
 */
export function touchedBy(files, plugins) {
  if (files.some((f) => FOR_ALL.some((p) => (p.endsWith('/') ? f.startsWith(p) : f === p)))) return plugins;
  const touched = new Set(plugins.filter((p) => files.some((f) => f.startsWith(`plugins/${p.name}/`))).map((p) => p.name));
  // Until nothing is added: mistral stands on acp, and whatever stands on mistral on acp too.
  for (let grew = true; grew;) {
    grew = false;
    for (const p of plugins) {
      if (!touched.has(p.name) && p.cargo?.plugins.some((name) => touched.has(name))) {
        touched.add(p.name);
        grew = true;
      }
    }
  }
  return plugins.filter((p) => touched.has(p.name));
}

/** What the arguments ask: `--changed [<ref>]`, a Git revision to compare with, by default where `main` was left. */
export function parseArgs(args) {
  const [flag, base, ...rest] = args;
  if (flag === undefined) return { changed: false };
  if (flag !== '--changed' || base?.startsWith('-') || rest.length > 0) {
    throw new Error(`usage: node plugins/ci.mjs [--changed [<git revision>]], not: ${args.join(' ')}`);
  }
  return { changed: true, base };
}

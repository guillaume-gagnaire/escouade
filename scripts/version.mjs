#!/usr/bin/env node
// Keeps the app version identical in package.json, tauri.conf.json, Cargo.toml, the crate of `escouade-plugin` and the
// team server's (ESC-586: its archives and image are published with the app's version).
// Cuts the changelogs at the same time (ESC-69): each beta announces only what came since the one before it.
//   node scripts/version.mjs 1.2.0 (or v1.2.0, a tag) → sets the version everywhere; « Non publié » and the sections of
//                                                      1.2.0-* gathered under « ## [1.2.0] — <today, UTC> »
//   node scripts/version.mjs 1.2.0-beta.3             → the same; « Non publié » moved under « ## [1.2.0-beta.3] — … »
//   node scripts/version.mjs 1.2.0 --date 2026-12-04  → with that date
//   node scripts/version.mjs                         → prints the version of each manifest

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { cutChangelogs } from './changelog.mjs';

const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const CARGO_VERSION = /^(\[package\][\s\S]*?\nversion\s*=\s*")([^"]+)(")/;

const files = (root) => ({
  package: path.join(root, 'package.json'),
  tauri: path.join(root, 'src-tauri', 'tauri.conf.json'),
  cargo: path.join(root, 'src-tauri', 'Cargo.toml'),
  // The program the store's image builds says the same version as the app's (ESC-328).
  cli: path.join(root, 'crates', 'escouade-plugin-cli', 'Cargo.toml'),
  team: path.join(root, 'crates', 'escouade-team-server', 'Cargo.toml'),
  // The connector of a private network says the server's version: the server judges it by its own (ESC-599).
  connector: path.join(root, 'crates', 'escouade-connector', 'Cargo.toml'),
});

/** The crates beside the app's that carry its version, when the folder has them. */
const CRATES = ['cli', 'team', 'connector'];

export function readVersions(root) {
  const f = files(root);
  return {
    package: JSON.parse(fs.readFileSync(f.package, 'utf8')).version,
    tauri: JSON.parse(fs.readFileSync(f.tauri, 'utf8')).version,
    cargo: fs.readFileSync(f.cargo, 'utf8').match(CARGO_VERSION)?.[2],
    ...Object.fromEntries(
      CRATES.filter((k) => fs.existsSync(f[k])).map((k) => [k, fs.readFileSync(f[k], 'utf8').match(CARGO_VERSION)?.[2]]),
    ),
  };
}

export function setVersion(root, input) {
  const version = String(input).replace(/^v/, '');
  if (!SEMVER.test(version)) throw new Error(`"${input}" is not a semver version (e.g. 1.2.0)`);
  const f = files(root);
  for (const file of [f.package, f.tauri]) {
    const json = JSON.parse(fs.readFileSync(file, 'utf8'));
    json.version = version;
    fs.writeFileSync(file, JSON.stringify(json, null, 2) + '\n');
  }
  const cargo = fs.readFileSync(f.cargo, 'utf8');
  fs.writeFileSync(f.cargo, cargo.replace(CARGO_VERSION, `$1${version}$3`));
  const crates = CRATES.filter((k) => fs.existsSync(f[k])).map((k) => fs.readFileSync(f[k], 'utf8'));
  CRATES.filter((k) => fs.existsSync(f[k])).forEach((k, i) => fs.writeFileSync(f[k], crates[i].replace(CARGO_VERSION, `$1${version}$3`)));
  // The lockfiles record the app's own version too: keep them in step (dependencies untouched).
  const npmLock = path.join(root, 'package-lock.json');
  if (fs.existsSync(npmLock)) {
    const lock = JSON.parse(fs.readFileSync(npmLock, 'utf8'));
    lock.version = version;
    if (lock.packages?.['']) lock.packages[''].version = version;
    fs.writeFileSync(npmLock, JSON.stringify(lock, null, 2) + '\n');
  }
  const cargoLock = path.join(root, 'src-tauri', 'Cargo.lock');
  const names = [cargo, ...crates].map((t) => t?.match(/^\[package\][\s\S]*?\nname\s*=\s*"([^"]+)"/)?.[1]).filter(Boolean);
  if (names.length && fs.existsSync(cargoLock)) {
    let lock = fs.readFileSync(cargoLock, 'utf8');
    for (const name of names) {
      const entry = new RegExp(`(\nname = "${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}"\nversion = ")[^"]+(")`);
      lock = lock.replace(entry, `$1${version}$2`);
    }
    fs.writeFileSync(cargoLock, lock);
  }
  return version;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const args = process.argv.slice(2);
  const at = args.indexOf('--date');
  const date = at < 0 ? new Date().toISOString().slice(0, 10) : args[at + 1];
  const first = args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--date');
  if (first) {
    const version = setVersion(root, first);
    console.log(`version set to ${version}`);
    for (const { file, entries } of cutChangelogs(root, version, date)) {
      console.log(`${file}: ${entries} entr${entries > 1 ? 'ies' : 'y'} under [${version}]`);
    }
  } else {
    console.log(JSON.stringify(readVersions(root)));
  }
}

#!/usr/bin/env node
// What each signature of a release is signed for, before the release is published (ESC-936). The same updater key signs
// the app, escouade-server, escouade-team-server and escouade-connector; the app installs an update only when its
// signature names the version announced (`requireSignedVersion`, src-tauri/tauri.conf.json) and the file downloaded
// (src-tauri/src/updates.rs). So:
//   - every signature of latest.json or beta.json carries the version that file announces (the tag's for latest.json),
//     and names the file its link downloads;
//   - every `.sig` of the app in the release carries the tag's version;
//   - the `.sig` of the servers and of the connector never carry a version: signed with one, a server would pass for
//     the app of that version. They name their own file, which their own updates check.
// The trusted comment is read only once the key's global signature over it holds.
//
//   node scripts/release-signatures.mjs <latest.json> <folder of the release's .sig> <tag>
//   node scripts/release-signatures.mjs --channel <beta.json>
// Prints each problem as a workflow error and exits 1, or prints a summary and exits 0.

import { createPublicKey, verify } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { updaterKey } from './minisign-verify.mjs';

/** The app's name, as its files and its macOS archive are named. */
export function productName() {
  const conf = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'src-tauri', 'tauri.conf.json');
  return JSON.parse(fs.readFileSync(conf, 'utf8')).productName;
}

const b64 = (s) => Buffer.from(String(s).trim(), 'base64');

/**
 * The fields of the trusted comment of `sigB64` (a `.sig` in base64), once `keyB64`'s global signature over it holds:
 * `{ file, version }`, either undefined when absent. Throws otherwise.
 */
export function signedFor(sigB64, keyB64) {
  const key = b64(keyB64).toString('utf8').split('\n');
  const sig = b64(sigB64).toString('utf8').split('\n');
  const pk = b64(key[1] ?? '');
  const s = b64(sig[1] ?? '');
  if (pk.length !== 42 || pk.subarray(0, 2).toString() !== 'Ed') throw new Error('not a minisign public key');
  if (s.length !== 74 || s.subarray(0, 2).toString() !== 'ED') throw new Error('not a prehashed minisign signature');
  if (!pk.subarray(2, 10).equals(s.subarray(2, 10))) throw new Error('signed by another key');
  const publicKey = createPublicKey({
    key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), pk.subarray(10)]),
    format: 'der',
    type: 'spki',
  });
  const comment = (sig[2] ?? '').replace(/^trusted comment: /, '');
  if (!verify(null, Buffer.concat([s.subarray(10), Buffer.from(comment)]), publicKey, b64(sig[3] ?? ''))) {
    throw new Error('the trusted comment is not signed');
  }
  const field = (name) =>
    comment
      .split('\t')
      .find((f) => f.startsWith(`${name}:`))
      ?.slice(name.length + 1);
  return { file: field('file'), version: field('version') };
}

/** The file a link of latest.json downloads: the last part of its path, decoded. */
function downloaded(url) {
  try {
    return decodeURIComponent(new URL(url).pathname.split('/').pop() || '');
  } catch {
    return '';
  }
}

/**
 * The names the app's file `name` may be signed under: its own; for the macOS archive, also `<product>.app.tar.gz`,
 * the name the bundler signs before the release renames it (src-tauri/src/updates.rs accepts the same two).
 */
export function signedNames(name, product) {
  return name.endsWith('.app.tar.gz') ? [name, `${product}.app.tar.gz`] : [name];
}

/** What is wrong with the signatures of `manifest` (latest.json or beta.json) for `version`. */
export function manifestProblems(manifest, version, key, product, label = 'latest.json') {
  const found = [];
  const platforms = manifest?.platforms && typeof manifest.platforms === 'object' ? manifest.platforms : {};
  if (!Object.keys(platforms).length) found.push(`${label} names no platform`);
  for (const [platform, entry] of Object.entries(platforms)) {
    const name = downloaded(entry?.url);
    let signed;
    try {
      signed = signedFor(entry?.signature ?? '', key);
    } catch (error) {
      found.push(`${label} ${platform}: ${error.message}`);
      continue;
    }
    if (signed.version !== version) {
      found.push(`${label} ${platform}: signed for version ${signed.version ?? '(none)'}, not ${version}`);
    }
    if (!signedNames(name, product).includes(signed.file)) {
      found.push(`${label} ${platform}: signed as ${signed.file ?? '(no file)'}, but its link downloads ${name || '(nothing)'}`);
    }
  }
  return found;
}

/**
 * What is wrong with the release's `.sig` files (`sigs`: name → content) for `tag`, latest.json being `latest`: the
 * app's carry the tag's version, the others (servers, connector) none, and name their own file.
 */
export function releaseProblems(latest, sigs, tag, key, product) {
  const version = String(tag).replace(/^v/, '');
  const found = manifestProblems(latest, version, key, product);
  const named = new Set(Object.values(latest?.platforms ?? {}).map((entry) => downloaded(entry?.url)));
  for (const [sigName, content] of Object.entries(sigs)) {
    const name = sigName.replace(/\.sig$/, '');
    const app = named.has(name) || name.startsWith(`${product}_`);
    let signed;
    try {
      signed = signedFor(content, key);
    } catch (error) {
      found.push(`${sigName}: ${error.message}`);
      continue;
    }
    if (app) {
      if (signed.version !== version) {
        found.push(`${sigName}: the app's, signed for version ${signed.version ?? '(none)'}, not ${version}`);
      }
      if (!signedNames(name, product).includes(signed.file)) {
        found.push(`${sigName}: signed as ${signed.file ?? '(no file)'}, not ${name}`);
      }
    } else {
      if (signed.version !== undefined) {
        found.push(`${sigName}: not the app's, but signed for version ${signed.version}: it must carry none`);
      }
      if (signed.file !== name) found.push(`${sigName}: signed as ${signed.file ?? '(no file)'}, not ${name}`);
    }
  }
  return found;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const oneLine = (text) => String(text).replace(/\s*\r?\n\s*/g, ' ');
  const fail = (message) => {
    console.log(`::error::${oneLine(message)}`);
    process.exitCode = 1;
  };
  const args = process.argv.slice(2);
  const key = updaterKey();
  const product = productName();
  try {
    if (args[0] === '--channel' && args[1]) {
      const manifest = JSON.parse(fs.readFileSync(args[1], 'utf8'));
      const label = path.basename(args[1]);
      const found = manifestProblems(manifest, manifest.version, key, product, label);
      found.forEach(fail);
      if (!found.length) console.log(`${label}: every signature is the app's ${manifest.version}, under its file's name`);
    } else if (args.length === 3) {
      const [latestFile, dir, tag] = args;
      const latest = JSON.parse(fs.readFileSync(latestFile, 'utf8'));
      const sigs = Object.fromEntries(
        fs
          .readdirSync(dir)
          .filter((name) => name.endsWith('.sig'))
          .map((name) => [name, fs.readFileSync(path.join(dir, name), 'utf8')]),
      );
      if (!Object.keys(sigs).length) fail(`no .sig in ${dir}`);
      const found = releaseProblems(latest, sigs, tag, key, product);
      found.forEach(fail);
      if (!found.length && Object.keys(sigs).length) {
        console.log(`The signatures of ${tag} are each signed for what they are`);
        for (const name of Object.keys(sigs).sort()) {
          const { version } = signedFor(sigs[name], key);
          console.log(`  ${name}: ${version ? `version ${version}` : 'no version'}`);
        }
      }
    } else {
      fail('usage: node scripts/release-signatures.mjs <latest.json> <folder of .sig> <tag> | --channel <beta.json>');
    }
  } catch (error) {
    fail(error.message);
  }
}

// @vitest-environment node
import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { updaterKey } from './minisign-verify.mjs';
import { manifestProblems, productName, releaseProblems, signedFor } from './release-signatures.mjs';

// ESC-936: the same updater key signs the app, the two servers and the connector. The app takes an update only when
// its signature names the version announced and the file downloaded; the Release checks, before it publishes, that
// the app's signatures carry the tag's version and that the others carry none (signed with one, a server would pass
// for the app of that version).
const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (file: string) => fs.readFileSync(path.join(ROOT, file), 'utf8');

// A key made here, at each run: never a real one.
function testKey() {
  const { privateKey, publicKey } = generateKeyPairSync('ed25519');
  const id = randomBytes(8);
  const raw = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32);
  const pub = Buffer.from(
    `untrusted comment: minisign public key: test\n${Buffer.concat([Buffer.from('Ed'), id, raw]).toString('base64')}\n`,
  ).toString('base64');
  const signFile = (data: string, file: string, version?: string) => {
    const signature = sign(null, createHash('blake2b512').update(data).digest(), privateKey);
    const comment = `timestamp:1797000000\tfile:${file}${version ? `\tversion:${version}` : ''}`;
    const global = sign(null, Buffer.concat([signature, Buffer.from(comment)]), privateKey);
    const text =
      'untrusted comment: signature from tauri secret key\n' +
      `${Buffer.concat([Buffer.from('ED'), id, signature]).toString('base64')}\n` +
      `trusted comment: ${comment}\n${global.toString('base64')}\n`;
    return Buffer.from(text).toString('base64');
  };
  return { pub, signFile };
}

const TAG = 'v2.3.0';
const BASE = `https://github.com/guillaume-gagnaire/escouade/releases/download/${TAG}`;
const APP = {
  windows: 'Escouade_2.3.0_x64-setup.exe',
  linux: 'Escouade_2.3.0_amd64.AppImage',
  deb: 'Escouade_2.3.0_amd64.deb',
  macos: 'Escouade_2.3.0_universal.app.tar.gz',
};
const OTHERS = [
  'escouade-server-2.3.0-linux-x64.tar.gz',
  'escouade-team-server-2.3.0-linux-x64.tar.gz',
  'escouade-connector-2.3.0-windows-x64.exe',
  'escouade-connector-2.3.0-macos-arm64.tar.gz',
];

// A release as the Release makes it: the app's signed for its version (the macOS archive under the bundler's name),
// the others without a version, each under its own name.
function release(key = testKey()) {
  const signedAs = (name: string) => (name.endsWith('.app.tar.gz') ? 'Escouade.app.tar.gz' : name);
  const appSig = (name: string) => key.signFile(name, signedAs(name), '2.3.0');
  const latest = {
    version: '2.3.0',
    platforms: {
      'windows-x86_64': { url: `${BASE}/${APP.windows}`, signature: appSig(APP.windows) },
      'linux-x86_64': { url: `${BASE}/${APP.linux}`, signature: appSig(APP.linux) },
      'linux-x86_64-deb': { url: `${BASE}/${APP.deb}`, signature: appSig(APP.deb) },
      'darwin-aarch64': { url: `${BASE}/${APP.macos}`, signature: appSig(APP.macos) },
      'darwin-x86_64': { url: `${BASE}/${APP.macos}`, signature: appSig(APP.macos) },
    } as Record<string, { url: string; signature: string }>,
  };
  const sigs: Record<string, string> = {};
  for (const name of Object.values(APP)) sigs[`${name}.sig`] = appSig(name);
  for (const name of OTHERS) sigs[`${name}.sig`] = key.signFile(name, name);
  return { key, latest, sigs };
}

describe('the signatures of a release (scripts/release-signatures.mjs)', () => {
  it('a release signed as the Release signs it passes', () => {
    const { key, latest, sigs } = release();
    expect(releaseProblems(latest, sigs, TAG, key.pub, 'Escouade')).toEqual([]);
  });

  it('a server or the connector signed with a version is refused', () => {
    const { key, latest, sigs } = release();
    sigs['escouade-team-server-2.3.0-linux-x64.tar.gz.sig'] = key.signFile('x', 'escouade-team-server-2.3.0-linux-x64.tar.gz', '2.3.0');
    sigs['escouade-connector-2.3.0-windows-x64.exe.sig'] = key.signFile('x', 'escouade-connector-2.3.0-windows-x64.exe', '2.3.0');
    const found = releaseProblems(latest, sigs, TAG, key.pub, 'Escouade');
    expect(found).toHaveLength(2);
    expect(found.join('\n')).toContain('escouade-team-server-2.3.0-linux-x64.tar.gz.sig: not the app');
    expect(found.join('\n')).toContain('escouade-connector-2.3.0-windows-x64.exe.sig: not the app');
  });

  it("an app's signature without the tag's version is refused, in latest.json and among the files", () => {
    const { key, latest, sigs } = release();
    latest.platforms['windows-x86_64'].signature = key.signFile('x', APP.windows);
    sigs[`${APP.deb}.sig`] = key.signFile('x', APP.deb, '2.2.29');
    const found = releaseProblems(latest, sigs, TAG, key.pub, 'Escouade').join('\n');
    expect(found).toContain('windows-x86_64: signed for version (none), not 2.3.0');
    expect(found).toContain(`${APP.deb}.sig: the app's, signed for version 2.2.29, not 2.3.0`);
  });

  it("latest.json pointing at another program's file, with that program's signature, is refused", () => {
    const { key, latest, sigs } = release();
    const connector = 'escouade-connector-2.3.0-windows-x64.exe';
    latest.platforms['windows-x86_64'] = { url: `${BASE}/${connector}`, signature: sigs[`${connector}.sig`] };
    const found = releaseProblems(latest, sigs, TAG, key.pub, 'Escouade').join('\n');
    expect(found).toContain('windows-x86_64: signed for version (none), not 2.3.0');
  });

  it("a signature that names another file than its link's is refused", () => {
    const { key, latest, sigs } = release();
    latest.platforms['linux-x86_64'].signature = key.signFile('x', APP.deb, '2.3.0');
    expect(releaseProblems(latest, sigs, TAG, key.pub, 'Escouade').join('\n')).toContain(
      `linux-x86_64: signed as ${APP.deb}, but its link downloads ${APP.linux}`,
    );
  });

  it('a signature of another key, or whose trusted comment was changed, is refused', () => {
    const { key, latest, sigs } = release();
    const other = testKey();
    latest.platforms['linux-x86_64'].signature = other.signFile('x', APP.linux, '2.3.0');
    const forged = Buffer.from(sigs[`${APP.windows}.sig`], 'base64').toString().replace('version:2.3.0', 'version:9.9.9');
    sigs[`${APP.windows}.sig`] = Buffer.from(forged).toString('base64');
    const found = releaseProblems(latest, sigs, TAG, key.pub, 'Escouade').join('\n');
    expect(found).toContain('linux-x86_64: signed by another key');
    expect(found).toContain(`${APP.windows}.sig: the trusted comment is not signed`);
  });

  it("beta.json's signatures carry the version it announces", () => {
    const { key, latest } = release();
    expect(manifestProblems(latest, '2.3.0', key.pub, 'Escouade', 'beta.json')).toEqual([]);
    expect(manifestProblems(latest, '2.3.1-beta.1', key.pub, 'Escouade', 'beta.json')[0]).toContain(
      'beta.json windows-x86_64: signed for version 2.3.0, not 2.3.1-beta.1',
    );
  });

  // The files of a published release, read from GitHub once (scripts/fixtures): the real public key, no private one.
  it('the published 2.3.0-beta.24 passes, its latest.json and the beta.json that named it', () => {
    const real = JSON.parse(read('scripts/fixtures/release-v2.3.0-beta.24-signatures.json'));
    const key = updaterKey();
    expect(releaseProblems(real.latest, real.sigs, 'v2.3.0-beta.24', key, productName())).toEqual([]);
    expect(manifestProblems(real.beta, real.beta.version, key, productName(), 'beta.json')).toEqual([]);
    const servers = Object.keys(real.sigs).filter((n) => n.startsWith('escouade-'));
    expect(servers.length).toBeGreaterThan(0);
    for (const name of servers) expect(signedFor(real.sigs[name], key).version).toBeUndefined();
    // The same files under the next tag: the app's are not signed for it.
    expect(releaseProblems(real.latest, real.sigs, 'v2.3.0-beta.25', key, productName()).length).toBeGreaterThan(0);
  });
});

describe('release.yml checks the signatures before it publishes', () => {
  const workflow = read('.github/workflows/release.yml');
  const publish = workflow.slice(workflow.indexOf('\n  publish:'));

  it('the publish job checks every .sig of the draft against the tag, after latest.json', () => {
    const check = publish.indexOf('node scripts/release-check.mjs');
    const signatures = publish.indexOf('node scripts/release-signatures.mjs "$RUNNER_TEMP/latest.json" "$RUNNER_TEMP/sigs" "$TAG"');
    expect(check).toBeGreaterThan(-1);
    expect(signatures).toBeGreaterThan(check);
    expect(publish.indexOf('- name: Publish\n')).toBeGreaterThan(signatures);
  });

  it('each beta.json is checked before it is put in a release', () => {
    const picks = publish.split('node scripts/beta-channel.mjs pick').slice(1);
    expect(picks).toHaveLength(2);
    for (const after of picks) {
      const channel = after.indexOf('node scripts/release-signatures.mjs --channel "$RUNNER_TEMP/beta.json"');
      expect(channel).toBeGreaterThan(-1);
      expect(after.indexOf('put_beta "')).toBeGreaterThan(channel);
    }
  });

  it('the servers and the connector are signed without a version', () => {
    for (const script of ['scripts/server-release.sh', 'scripts/connector-release.sh']) {
      const text = read(script);
      expect(text, script).toContain('signer sign');
      expect(text, `${script} must not sign with the app's version`).not.toContain('--app-version');
    }
  });

  it('the app requires its updates to be signed for the version announced', () => {
    const conf = JSON.parse(read('src-tauri/tauri.conf.json'));
    expect(conf.plugins.updater.requireSignedVersion).toBe(true);
  });
});

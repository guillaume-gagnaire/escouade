// @vitest-environment node
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MIN_SERVER_PROTOCOL, PROTOCOL } from '../src/lib/protocol';
import { testKey } from '../store/tests/fake/minisign.mjs';
import { fetchServer } from './compat-server.mjs';

// The published servers the job « Compatibility with released servers (escouade-server) » runs today's client against
// (ESC-855): the list of tests/compat/servers.json, and an archive checked by its SHA-256 and its signature before it is
// unpacked, never after.

const ROOT = path.join(__dirname, '..');
const LIST = JSON.parse(fs.readFileSync(path.join(ROOT, 'tests', 'compat', 'servers.json'), 'utf8')).servers as {
  version: string;
  protocol: number;
  oldest?: boolean;
}[];

describe('the list of the published servers', () => {
  it('holds the oldest a client of today speaks to, then one server of each protocol since', () => {
    const versions = LIST.map((s) => s.version);
    expect(new Set(versions).size).toBe(versions.length);
    for (const s of LIST) {
      expect(s.version).toMatch(/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/);
      expect(s.protocol).toBeGreaterThanOrEqual(MIN_SERVER_PROTOCOL);
      expect(s.protocol).toBeLessThanOrEqual(PROTOCOL);
    }
    const oldest = LIST.filter((s) => s.oldest);
    expect(oldest).toHaveLength(1);
    expect(oldest[0].protocol).toBe(MIN_SERVER_PROTOCOL);
    // Each protocol before today's has its last published server; today's, once one is published.
    for (let p = MIN_SERVER_PROTOCOL; p < PROTOCOL; p++)
      expect(
        LIST.filter((s) => s.protocol === p && !s.oldest),
        `the last server of protocol ${p}`,
      ).toHaveLength(1);
    expect(LIST.filter((s) => s.protocol === PROTOCOL && !s.oldest).length).toBeLessThanOrEqual(1);
  });

  it('says the protocol each version’s tag says, where the tags are fetched', () => {
    for (const s of LIST) {
      let proto: string;
      try {
        proto = execFileSync('git', ['show', `v${s.version}:src-tauri/src/remoteapi/proto.rs`], {
          cwd: ROOT,
          encoding: 'utf8',
          stdio: ['ignore', 'pipe', 'ignore'],
        });
      } catch {
        continue; // A clone without its tags (a shallow checkout): nothing to compare.
      }
      expect(Number(/pub const PROTOCOL: u32 = (\d+);/.exec(proto)?.[1]), s.version).toBe(s.protocol);
    }
  });
});

describe('a published server fetched', () => {
  const key = testKey();
  // The updater's format: the minisign files in base64.
  const pub = Buffer.from(key.pub).toString('base64');
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'escouade-compat-'));
  const files = new Map<string, Buffer>();
  const asked: string[] = [];
  let server: http.Server;
  let base = '';

  /** A release of `version` whose archive holds `escouade-server/escouade-server`, signed by `signer`. */
  function release(version: string, { signer = key, tamper = false } = {}) {
    const src = fs.mkdtempSync(path.join(work, 'src-'));
    fs.mkdirSync(path.join(src, 'escouade-server'));
    fs.writeFileSync(path.join(src, 'escouade-server', 'escouade-server'), '#!/bin/sh\necho server\n');
    const name = `escouade-server-${version}-linux-x64.tar.gz`;
    execFileSync('tar', ['-czf', name, 'escouade-server'], { cwd: src });
    const bytes = fs.readFileSync(path.join(src, name));
    const sum = `${createHash('sha256').update(bytes).digest('hex')}  ${name}\n`;
    files.set(`/v${version}/${name}`, tamper ? Buffer.concat([bytes, Buffer.from('x')]) : bytes);
    files.set(`/v${version}/${name}.sha256`, Buffer.from(sum));
    files.set(`/v${version}/${name}.sig`, Buffer.from(Buffer.from(signer.sign(bytes, `timestamp:1 file:${name}`)).toString('base64')));
  }

  beforeAll(async () => {
    server = http.createServer((req, res) => {
      asked.push(req.url ?? '');
      const body = files.get(req.url ?? '');
      res.writeHead(body ? 200 : 404);
      res.end(body);
    });
    await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
    base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
    process.env.ESCOUADE_COMPAT_RELEASES = base;
  });
  afterAll(() => {
    server.close();
    delete process.env.ESCOUADE_COMPAT_RELEASES;
    fs.rmSync(work, { recursive: true, force: true });
  });

  it('is unpacked once its SHA-256 and its signature hold, and is taken again from the folder', async () => {
    release('2.3.0-beta.14');
    const folder = path.join(work, 'ok');
    const binary = await fetchServer('2.3.0-beta.14', folder, pub);
    expect(fs.readFileSync(binary, 'utf8')).toContain('echo server');
    expect(asked).toEqual([
      '/v2.3.0-beta.14/escouade-server-2.3.0-beta.14-linux-x64.tar.gz',
      '/v2.3.0-beta.14/escouade-server-2.3.0-beta.14-linux-x64.tar.gz.sha256',
      '/v2.3.0-beta.14/escouade-server-2.3.0-beta.14-linux-x64.tar.gz.sig',
    ]);
    asked.length = 0;
    await fetchServer('2.3.0-beta.14', folder, pub);
    expect(asked).toEqual([]);
  });

  it('is refused, never unpacked, when its bytes are not those of its SHA-256', async () => {
    release('2.3.0-beta.15', { tamper: true });
    const folder = path.join(work, 'tampered');
    await expect(fetchServer('2.3.0-beta.15', folder, pub)).rejects.toThrow(/SHA-256 [0-9a-f]{64}, its \.sha256 says/);
    expect(fs.existsSync(path.join(folder, 'unpacked'))).toBe(false);
  });

  it('is refused, never unpacked, when another key signed it', async () => {
    release('2.3.0-beta.18', { signer: testKey() });
    const folder = path.join(work, 'other-key');
    await expect(fetchServer('2.3.0-beta.18', folder, pub)).rejects.toThrow('signed by another key');
    expect(fs.existsSync(path.join(folder, 'unpacked'))).toBe(false);
  });

  it('takes a version alone, never a path', async () => {
    await expect(fetchServer('../../x', path.join(work, 'x'), pub)).rejects.toThrow('not a version');
  });
});

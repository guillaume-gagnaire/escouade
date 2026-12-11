// A published escouade-server, for the job « Compatibility with released servers (escouade-server) » (ESC-855,
// docs/REMOTE.md « Le protocole et ses versions »): today's client is run against it. Its archive for Linux x64 is
// downloaded from the GitHub release, checked by its SHA-256 (`.sha256`) and by its signature (`.sig`, the updater's
// key in src-tauri/tauri.conf.json, as `escouade-server update` checks it), then unpacked; nothing is run before both
// hold. An archive already there is checked again, never trusted for being there.
//
//   node scripts/compat-server.mjs --list                 the versions of tests/compat/servers.json, as JSON
//   node scripts/compat-server.mjs <version> <folder>     the server of <version> in <folder>; prints its binary's path
//
// ESCOUADE_COMPAT_RELEASES: where the releases are (`<base>/v<version>/<file>`), the repository's on GitHub by default.
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { check, updaterKey } from './minisign-verify.mjs';

const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
/** Where the releases are: `<base>/v<version>/<file>`. */
const releases = () => process.env.ESCOUADE_COMPAT_RELEASES ?? 'https://github.com/guillaume-gagnaire/escouade/releases/download';

/** The servers of tests/compat/servers.json. */
export function servers() {
  return JSON.parse(fs.readFileSync(path.join(ROOT, 'tests', 'compat', 'servers.json'), 'utf8')).servers;
}

/** The name of the archive of `version` for Linux x64. */
export const archiveName = (version) => `escouade-server-${version}-linux-x64.tar.gz`;

/** Throws unless `bytes` are those `sums` (the `.sha256`: `<hex>  <name>`) says for `name`. */
export function checkSum(bytes, sums, name) {
  const said = String(sums).trim().split(/\s+/)[0]?.toLowerCase() ?? '';
  const named = String(sums).trim().split(/\s+/)[1]?.replace(/^\*/, '');
  if (!/^[0-9a-f]{64}$/.test(said)) throw new Error(`${name}.sha256: no SHA-256 in it`);
  if (named && named !== name) throw new Error(`${name}.sha256 names another file: ${named}`);
  const real = createHash('sha256').update(bytes).digest('hex');
  if (real !== said) throw new Error(`${name}: SHA-256 ${real}, its .sha256 says ${said}`);
}

async function download(url, to) {
  const res = await fetch(url, { redirect: 'follow' });
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  fs.writeFileSync(to, Buffer.from(await res.arrayBuffer()));
}

/** The server of `version` in `folder`, checked then unpacked: the path of its binary. */
export async function fetchServer(version, folder, key = updaterKey()) {
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version)) throw new Error(`not a version: ${version}`);
  fs.mkdirSync(folder, { recursive: true });
  const name = archiveName(version);
  const archive = path.join(folder, name);
  for (const file of [name, `${name}.sha256`, `${name}.sig`]) {
    const at = path.join(folder, file);
    if (!fs.existsSync(at)) await download(`${releases()}/v${version}/${file}`, at);
  }
  const bytes = fs.readFileSync(archive);
  checkSum(bytes, fs.readFileSync(`${archive}.sha256`, 'utf8'), name);
  check(bytes, fs.readFileSync(`${archive}.sig`, 'utf8'), key);
  const unpacked = path.join(folder, 'unpacked');
  fs.rmSync(unpacked, { recursive: true, force: true });
  fs.mkdirSync(unpacked);
  execFileSync('tar', ['-xzf', name, '-C', 'unpacked'], { cwd: folder, stdio: 'inherit' });
  const binary = path.join(unpacked, 'escouade-server', 'escouade-server');
  if (!fs.existsSync(binary)) throw new Error(`${name}: no escouade-server/escouade-server in it`);
  fs.chmodSync(binary, 0o755);
  return binary;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  const [first, folder] = process.argv.slice(2);
  if (first === '--list') {
    console.log(JSON.stringify(servers().map((s) => s.version)));
  } else if (first && folder) {
    try {
      const binary = await fetchServer(first, path.resolve(folder));
      console.error(`${archiveName(first)}: SHA-256 and signature checked`);
      console.log(binary);
    } catch (e) {
      console.error(String(e?.message ?? e));
      process.exit(1);
    }
  } else {
    console.error('usage: compat-server.mjs --list | <version> <folder>');
    process.exit(2);
  }
}

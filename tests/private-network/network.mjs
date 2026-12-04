#!/usr/bin/env node
// The fake private network of Acme (RP-8, ESC-605, docs/PRIVATE-NETWORK.md § 1.1): the three cases' hosts on
// 127.0.0.1, under names in `*.acme.internal` that only the connector of the test resolves (its `--hosts` file); nothing
// of a real network, nothing written outside its folder, every key and certificate made at the start and gone with it.
//
//   - gitlab.acme.internal: a git host over SSH (C1, ./sshd.mjs), the repository acme/app.git, the user `git` and a key
//     of the test (ssh-keygen);
//   - npm.acme.internal: a registry of npm in HTTPS (C2), the package @acme/hello;
//   - api.acme.internal: an API in HTTPS (C3), GET /health;
//   - wiki.acme.internal (in the ceiling, never in the project's list) and metadata.acme.internal (resolved to
//     169.254.169.254, a cloud's metadata): the refusals' hosts, which nothing serves.
//
// The two certificates are signed by an authority of the test (openssl), which also signs the one of 127.0.0.1 for the
// server's entry of the connectors. The repository holds what an agent runs: `npm install` from the registry (.npmrc),
// `npm test` (test.mjs) that calls the API.
//
//   node tests/private-network/network.mjs up <folder> [--ports ssh,npm,api]   mounted in the background; network.json
//   node tests/private-network/network.mjs down <folder>                       stopped, its folder removed
//   node tests/private-network/network.mjs serve <folder> [--ports …]          in the foreground (what `up` starts)
//
// Ports: 0 (the default) takes free ones; a worktree passes its own (ESCOUADE_PORT_BASE + 5, 6, 7).

import { execFileSync, spawn } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import https from 'node:https';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';
import { blobOfLine, makeHostKey, startSshd } from './sshd.mjs';

export const NAMES = {
  git: 'gitlab.acme.internal',
  npm: 'npm.acme.internal',
  api: 'api.acme.internal',
  wiki: 'wiki.acme.internal',
  metadata: 'metadata.acme.internal',
};

/** What the connector of the test resolves, and to what: nothing else resolves (no DNS is asked). */
export const HOSTS = {
  [NAMES.git]: '127.0.0.1',
  [NAMES.npm]: '127.0.0.1',
  [NAMES.api]: '127.0.0.1',
  [NAMES.wiki]: '127.0.0.1',
  [NAMES.metadata]: '169.254.169.254',
};

/** An openssl of this machine: the PATH's, else Git for Windows'. */
export function openssl() {
  const candidates = [
    process.env.OPENSSL,
    'openssl',
    'C:\\Program Files\\Git\\usr\\bin\\openssl.exe',
    'C:\\Program Files\\Git\\mingw64\\bin\\openssl.exe',
    'C:\\Program Files\\OpenSSL\\bin\\openssl.exe',
  ].filter(Boolean);
  for (const c of candidates) {
    try {
      execFileSync(c, ['version'], { stdio: 'ignore' });
      return c;
    } catch {
      // the next one
    }
  }
  throw new Error('no openssl found: it makes the certificates of the fake network');
}

/** ssh-keygen of this machine: the PATH's, else Git for Windows' or Windows'. */
function sshKeygen() {
  const candidates = ['ssh-keygen', 'C:\\Program Files\\Git\\usr\\bin\\ssh-keygen.exe', 'C:\\Windows\\System32\\OpenSSH\\ssh-keygen.exe'];
  for (const c of candidates) {
    try {
      execFileSync(c, ['-?'], { stdio: 'ignore' });
      return c;
    } catch (e) {
      // `-?` exits 1 with its usage: there it is.
      if (e.status === 1) return c;
    }
  }
  throw new Error('no ssh-keygen found: it makes the key of the test for the git host');
}

/** The authority of the test, and a certificate it signs for each of `names` (a DNS name, or IP:a.b.c.d). */
export function certificates(dir, names) {
  const o = openssl();
  fs.mkdirSync(dir, { recursive: true });
  const f = (n) => path.join(dir, n);
  const ec = ['-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes'];
  const quiet = { stdio: 'ignore' };
  execFileSync(
    o,
    ['req', '-x509', ...ec, '-keyout', f('ca.key'), '-out', f('ca.pem'), '-subj', '/CN=Acme e2e authority', '-days', '2'],
    quiet,
  );
  const out = { ca: f('ca.pem') };
  for (const name of names) {
    const file = name.replace(/^IP:/, '').replace(/[^a-z0-9.]/gi, '_');
    const san = name.startsWith('IP:') ? name : `DNS:${name}`;
    execFileSync(
      o,
      ['req', ...ec, '-keyout', f(`${file}.key`), '-out', f(`${file}.csr`), '-subj', `/CN=${name.replace(/^IP:/, '')}`],
      quiet,
    );
    fs.writeFileSync(
      f(`${file}.cnf`),
      `basicConstraints=CA:FALSE\nkeyUsage=digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=${san}\n`,
    );
    execFileSync(
      o,
      [
        'x509',
        '-req',
        '-in',
        f(`${file}.csr`),
        '-CA',
        f('ca.pem'),
        '-CAkey',
        f('ca.key'),
        '-CAcreateserial',
        '-out',
        f(`${file}.pem`),
        '-days',
        '2',
        '-extfile',
        f(`${file}.cnf`),
      ],
      quiet,
    );
    out[name] = { cert: f(`${file}.pem`), key: f(`${file}.key`) };
  }
  return out;
}

// ---------- the package of the registry ----------

/** A ustar archive of `files` ({ name: content }), gzipped: what `npm pack` makes. */
function tgz(files) {
  const blocks = [];
  for (const [name, content] of Object.entries(files)) {
    const body = Buffer.from(content);
    const h = Buffer.alloc(512);
    h.write(name, 0, 100);
    h.write('0000644\0', 100);
    h.write('0000000\0', 108);
    h.write('0000000\0', 116);
    h.write(body.length.toString(8).padStart(11, '0') + '\0', 124);
    h.write('00000000000\0', 136);
    h.write('        ', 148);
    h.write('0', 156);
    h.write('ustar\0', 257);
    h.write('00', 263);
    let sum = 0;
    for (const b of h) sum += b;
    h.write(sum.toString(8).padStart(6, '0') + '\0 ', 148);
    blocks.push(h, body, Buffer.alloc((512 - (body.length % 512)) % 512));
  }
  blocks.push(Buffer.alloc(1024));
  return zlib.gzipSync(Buffer.concat(blocks));
}

function hello(base) {
  const pkg = { name: '@acme/hello', version: '1.0.0', main: 'index.js', license: 'UNLICENSED' };
  const tarball = tgz({
    'package/package.json': JSON.stringify(pkg, null, 2),
    'package/index.js': "module.exports = (who) => `Bonjour ${who}, de la part d'Acme`;\n",
  });
  const url = `${base}/@acme/hello/-/hello-1.0.0.tgz`;
  const packument = {
    _id: '@acme/hello',
    name: '@acme/hello',
    'dist-tags': { latest: '1.0.0' },
    versions: {
      '1.0.0': {
        ...pkg,
        _id: '@acme/hello@1.0.0',
        dist: {
          tarball: url,
          shasum: crypto.createHash('sha1').update(tarball).digest('hex'),
          integrity: `sha512-${crypto.createHash('sha512').update(tarball).digest('base64')}`,
        },
      },
    },
  };
  return { tarball, packument };
}

// ---------- the repository ----------

function git(cwd, args) {
  return execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
}

/** acme/app.git, bare, its branch main: a package that needs @acme/hello and a test that calls the API. */
function repository(root, ports) {
  const bare = path.join(root, 'repos', 'acme', 'app.git');
  fs.mkdirSync(bare, { recursive: true });
  git(bare, ['init', '-q', '--bare', '-b', 'main']);
  const work = path.join(root, 'repos', 'work');
  fs.mkdirSync(work, { recursive: true });
  git(work, ['init', '-q', '-b', 'main']);
  const files = {
    'package.json': JSON.stringify(
      {
        name: 'acme-app',
        version: '1.0.0',
        private: true,
        scripts: { test: 'node test.mjs' },
        dependencies: { '@acme/hello': '1.0.0' },
      },
      null,
      2,
    ),
    // The registry of the company; nothing asked of npmjs.org.
    '.npmrc': `registry=https://${NAMES.npm}:${ports.npm}/\naudit=false\nfund=false\nupdate-notifier=false\npackage-lock=false\n`,
    // C3: a test that calls the API of the company, through the proxy of the environment (NODE_USE_ENV_PROXY: the
    // `fetch` of Node follows HTTPS_PROXY only so, docs/PRIVATE-NETWORK.md § 4.3).
    'test.mjs': [
      "import { createRequire } from 'node:module';",
      "const hello = createRequire(import.meta.url)('@acme/hello');",
      `const res = await fetch('https://${NAMES.api}:${ports.api}/health');`,
      'const body = await res.json();',
      "if (!res.ok || body.ok !== true) { console.error('API KO', res.status, body); process.exit(1); }",
      "console.log(hello('agent'));",
      "console.log('API OK', body.service);",
      '',
    ].join('\n'),
    'README.md': '# acme/app\n',
    '.gitignore': 'node_modules/\n',
  };
  for (const [name, content] of Object.entries(files)) fs.writeFileSync(path.join(work, name), content);
  git(work, ['add', '-A']);
  git(work, ['-c', 'user.name=Acme', '-c', 'user.email=dev@acme.internal', 'commit', '-qm', 'Initial']);
  git(work, ['push', '-q', bare, 'main']);
  fs.rmSync(work, { recursive: true, force: true });
  return bare;
}

// ---------- the network ----------

function listen(server, port) {
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, '127.0.0.1', () => resolve(server.address().port));
  });
}

/**
 * Mounts the network in this process, in `dir` (made empty first, or new): its description (network.json, written
 * there too) and `close()`. `ports` = { ssh, npm, api }, 0 for a free one. `log(line)` gets every request served.
 */
export async function mountNetwork(dir, ports = {}, log = () => {}) {
  fs.mkdirSync(dir, { recursive: true });
  const tls = certificates(path.join(dir, 'tls'), [NAMES.npm, NAMES.api, 'IP:127.0.0.1']);
  const journal = path.join(dir, 'served.jsonl');
  const note = (o) => {
    const line = JSON.stringify({ at: new Date().toISOString(), ...o });
    fs.appendFileSync(journal, `${line}\n`);
    log(line);
  };

  // The client's key, made by ssh-keygen (OpenSSH's format, read by the `ssh` of the agent), and the host's.
  const sshDir = path.join(dir, 'ssh');
  fs.mkdirSync(sshDir, { recursive: true });
  const id = path.join(sshDir, 'id_ed25519');
  execFileSync(sshKeygen(), ['-q', '-t', 'ed25519', '-N', '', '-C', 'agent@escouade-e2e', '-f', id], { stdio: 'ignore' });
  const hostKey = makeHostKey();

  // The registry and the API: started first, their ports in what the repository says.
  const servers = [];
  let packageOf = null;
  const npm = https.createServer({ key: fs.readFileSync(tls[NAMES.npm].key), cert: fs.readFileSync(tls[NAMES.npm].cert) }, (req, res) => {
    const url = decodeURIComponent(req.url.split('?')[0]);
    note({ host: NAMES.npm, method: req.method, path: url });
    if (url === '/@acme/hello') {
      res.writeHead(200, { 'content-type': 'application/json' });
      return res.end(JSON.stringify(packageOf.packument));
    }
    if (url === '/@acme/hello/-/hello-1.0.0.tgz') {
      res.writeHead(200, { 'content-type': 'application/octet-stream' });
      return res.end(packageOf.tarball);
    }
    res.writeHead(404, { 'content-type': 'application/json' });
    res.end('{"error":"not found"}');
  });
  const api = https.createServer({ key: fs.readFileSync(tls[NAMES.api].key), cert: fs.readFileSync(tls[NAMES.api].cert) }, (req, res) => {
    note({ host: NAMES.api, method: req.method, path: req.url });
    if (req.url === '/health') {
      res.writeHead(200, { 'content-type': 'application/json' });
      return res.end(JSON.stringify({ ok: true, service: 'api-recette' }));
    }
    res.writeHead(404);
    res.end();
  });
  servers.push(npm, api);
  const got = { npm: await listen(npm, ports.npm ?? 0), api: await listen(api, ports.api ?? 0) };
  packageOf = hello(`https://${NAMES.npm}:${got.npm}`);
  const repos = path.join(dir, 'repos');
  const ssh = await startSshd({
    port: ports.ssh ?? 0,
    hostKey,
    authorized: blobOfLine(fs.readFileSync(`${id}.pub`, 'utf8')),
    root: repos,
    log: (e) => note({ host: NAMES.git, ...e }),
  });
  servers.push(ssh);
  got.ssh = ssh.address().port;
  const bare = repository(dir, got);

  // What the agent's ssh reads: the port of the git host (its URL stays git@gitlab.acme.internal:acme/app.git), the key,
  // the host's key known. Forward slashes: the ssh of Git for Windows reads them.
  const slash = (p) => p.replace(/\\/g, '/');
  const knownHosts = path.join(sshDir, 'known_hosts');
  fs.writeFileSync(knownHosts, `[${NAMES.git}]:${got.ssh} ${hostKey.line}\n`);
  const sshConfig = path.join(sshDir, 'config');
  fs.writeFileSync(
    sshConfig,
    [
      `Host ${NAMES.git}`,
      `  Port ${got.ssh}`,
      '  User git',
      `  IdentityFile ${slash(id)}`,
      '  IdentitiesOnly yes',
      `  UserKnownHostsFile ${slash(knownHosts)}`,
      '  StrictHostKeyChecking yes',
      '  BatchMode yes',
      '',
    ].join('\n'),
  );
  const hostsFile = path.join(dir, 'hosts.json');
  fs.writeFileSync(hostsFile, JSON.stringify(HOSTS, null, 2));

  const info = {
    pid: process.pid,
    names: NAMES,
    ports: got,
    // The ceiling's rules of the three cases, and of the refusals.
    rules: {
      git: `${NAMES.git}:${got.ssh}`,
      npm: `${NAMES.npm}:${got.npm}`,
      api: `${NAMES.api}:${got.api}`,
      wiki: `${NAMES.wiki}:${got.api}`,
      metadata: `${NAMES.metadata}:80`,
    },
    url: {
      git: `git@${NAMES.git}:acme/app.git`,
      npm: `https://${NAMES.npm}:${got.npm}/`,
      api: `https://${NAMES.api}:${got.api}/health`,
      wiki: `https://${NAMES.wiki}:${got.api}/`,
      metadata: `http://${NAMES.metadata}/latest/meta-data/`,
    },
    tls: { ca: tls.ca, entry: tls['IP:127.0.0.1'] },
    ssh: { config: sshConfig, key: id, knownHosts, command: `ssh -F ${slash(sshConfig)}` },
    hostsFile,
    repository: bare,
    journal,
  };
  fs.writeFileSync(path.join(dir, 'network.json'), JSON.stringify(info, null, 2));
  return {
    info,
    close: () =>
      Promise.all(
        servers.map(
          (s) =>
            new Promise((r) => {
              s.closeAllConnections?.();
              s.close(() => r());
            }),
        ),
      ),
  };
}

/** The repository's commits on main, newest first (what a push left). */
export function commitsOf(bare) {
  return git(bare, ['log', '--format=%s', 'main']).trim().split('\n');
}

// ---------- the script ----------

function portsOf(args) {
  const i = args.indexOf('--ports');
  if (i === -1) return {};
  const [ssh, npm, api] = args[i + 1].split(',').map(Number);
  return { ssh, npm, api };
}

async function main(argv) {
  const [command, folder, ...rest] = argv;
  if (!folder || !['up', 'down', 'serve'].includes(command)) {
    console.error('usage: network.mjs up|down|serve <folder> [--ports ssh,npm,api]');
    return 2;
  }
  const dir = path.resolve(folder);
  const described = path.join(dir, 'network.json');
  if (command === 'serve') {
    const { info, close } = await mountNetwork(dir, portsOf(rest), (l) => console.log(l));
    console.log(`ready ${JSON.stringify(info.ports)}`);
    const stop = () => close().then(() => process.exit(0));
    process.on('SIGINT', stop);
    process.on('SIGTERM', stop);
    return null;
  }
  if (command === 'up') {
    if (fs.existsSync(described)) {
      console.error(`${dir} holds a network already: down first`);
      return 1;
    }
    fs.mkdirSync(dir, { recursive: true });
    const out = fs.openSync(path.join(dir, 'network.log'), 'a');
    const child = spawn(process.execPath, [fileURLToPath(import.meta.url), 'serve', dir, ...rest], {
      detached: true,
      stdio: ['ignore', out, out],
      windowsHide: true,
    });
    child.unref();
    const until = Date.now() + 60_000;
    while (!fs.existsSync(described)) {
      if (child.exitCode !== null || Date.now() > until) {
        console.error(fs.readFileSync(path.join(dir, 'network.log'), 'utf8'));
        return 1;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    // Written at once: a console.log to a pipe may be lost by the exit that follows (Windows).
    fs.writeSync(1, fs.readFileSync(described, 'utf8'));
    return 0;
  }
  // down: the process stopped, the folder removed (only one that holds a network).
  if (!fs.existsSync(described)) {
    console.error(`${dir} holds no network`);
    return 1;
  }
  const { pid } = JSON.parse(fs.readFileSync(described, 'utf8'));
  try {
    process.kill(pid);
  } catch {
    // gone already
  }
  for (let i = 0; i < 50; i++) {
    try {
      process.kill(pid, 0);
      await new Promise((r) => setTimeout(r, 100));
    } catch {
      break;
    }
  }
  fs.rmSync(dir, { recursive: true, force: true });
  console.log(`the fake network of ${dir} is down`);
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const code = await main(process.argv.slice(2));
  if (code !== null) process.exit(code);
}

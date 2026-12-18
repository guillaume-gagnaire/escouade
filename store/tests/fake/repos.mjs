// The repositories of the fake GitHub (tests/fake/github.mjs), as the App reads them through an installation's
// token: their tags (v0.3.0 annotated, to unwrap), the archives of their commits (by a redirect, as codeload),
// the license GitHub detects, the releases, their files and their attestations. They hold the test plugins of
// tests/fake/plugins.mjs, by their name: `*-private` is private, `*-trap` is booby-trapped (a license that is not
// its file's, a symbolic link), `*-bin` runs a program built for each system, attested but for Linux, `*-js` is a
// run.js plugin (its bundle committed, ESC-323), `*-node` runs `node` (refused to a third party); the others are valid.
import { randomBytes } from 'node:crypto';
import { attestation, monorepoFiles, pluginFiles, sha256, tarball, treeOf } from './plugins.mjs';

const code = new Map(); // full_name -> { id, private, tags: { name: { sha, annotated } }, commits: { sha: { gz, license } }, releases: { tag: [asset] } }
const attestations = new Map(); // sha256 -> [attestation]
const appTokens = new Map(); // installation token -> installation id
let nextAsset = 1;

/** Pushes `tag` on `fullName` at a new commit of its plugin (`extra` files added); gives the commit. */
export function pushTag(fullName, tag, { extra = {}, manifest = {} } = {}) {
  const repo = code.get(fullName);
  const name = fullName.split('/')[1];
  if (name.endsWith('-mono') || name.endsWith('-app')) return pushMono(fullName, tag);
  const version = tag.replace(/^v/, '');
  const sha = sha256(`${fullName}@${tag}@${Date.now()}@${Math.random()}`).slice(0, 40);
  const trap = name.endsWith('-trap');
  const bin = name.endsWith('-bin');
  const js = name.endsWith('-js');
  const wasm = name.endsWith('-wasm');
  const node = name.endsWith('-node');
  const files = pluginFiles(fullName, {
    manifest: {
      version,
      name: { en: name, fr: name },
      ...(bin ? { run: { command: 'bin/plugin', windows: 'bin/plugin.exe' } } : {}),
      ...(js ? { run: { js: 'dist/plugin.mjs' } } : {}),
      ...(wasm ? { run: { wasm: 'Cargo.toml' } } : {}),
      ...(node ? { run: { command: 'node' } } : {}),
      ...manifest,
    },
    files: {
      ...(trap ? { 'docs/key': { symlink: '/home/me/.ssh/id_ed25519' } } : {}),
      ...(js ? { 'dist/plugin.mjs': `console.log(${JSON.stringify(fullName)});\n` } : {}),
      ...(wasm ? { 'Cargo.toml': `[package]\nname = "x"\n# ${fullName}\n`, 'Cargo.lock': 'version = 4\n', 'src/lib.rs': '' } : {}),
      ...extra,
    },
  });
  repo.commits[sha] = {
    files,
    gz: tarball(files, { commit: sha, top: `${fullName.replace('/', '-')}-${sha.slice(0, 7)}` }),
    license: trap ? 'Apache-2.0' : 'MIT',
  };
  repo.tags[tag] = { sha, annotated: tag === 'v0.3.0' };
  if (bin)
    repo.releases[tag] = ['windows-x64', 'macos-arm64', 'linux-x64'].map((p) => {
      const bytes = Buffer.from(`${p} binary of ${fullName} ${tag}`);
      if (p !== 'linux-x64') attestations.set(sha256(bytes), [attestation(sha256(bytes), { repo: fullName, commit: sha })]);
      return { id: nextAsset++, name: `${name}-${version}-${p}.tar.gz`, bytes };
    });
  return sha;
}

/**
 * A tag of a `*-mono` repository (ESC-313): two plugins, `plugins/ntfy` and `plugins/slack`, and the traps of
 * `monorepoFiles`; the tag gives its plugin's version (`plugins/ntfy/v0.4.0`, `slack@0.3.0`).
 */
function pushMono(fullName, tag) {
  const repo = code.get(fullName);
  const app = fullName.endsWith('-app');
  repo.versions ??= app ? { ntfy: '1.0.0', slack: '1.0.0' } : { ntfy: '0.3.0', slack: '0.2.0' };
  const m = /^(?:plugins\/(ntfy-moved|ntfy|slack)\/v|(ntfy|slack)@|(ntfy|slack)-v)(.+)$/.exec(tag);
  const which = m && (m[1] ?? m[2] ?? m[3]);
  if (m) repo.versions[which === 'ntfy-moved' ? 'moved' : which] = m[4];
  const sha = sha256(`${fullName}@${tag}@${Date.now()}@${Math.random()}`).slice(0, 40);
  const files = monorepoFiles(fullName, repo.versions, { firstParty: app });
  repo.commits[sha] = {
    gz: tarball(files, { commit: sha, top: `${fullName.replace('/', '-')}-${sha.slice(0, 7)}` }),
    files,
    license: 'MIT',
  };
  repo.tags[tag] = { sha, annotated: false };
  return sha;
}

/** A repository the App was installed on: two tags, v0.2.4 and v0.3.0 (`*-mono`: one of each plugin). */
export function seedRepo(r) {
  if (code.has(r.full_name)) return;
  code.set(r.full_name, { id: r.id, private: r.private, tags: {}, commits: {}, releases: {} });
  if (r.full_name.endsWith('-app')) {
    // The app's repository (ESC-317, as STORE_FIRST_PARTY_REPO names it in the e2e): its first-party plugins in
    // plugins/<name>/, their tags plugins/<name>/v1.0.0; v2.1.0 is the app's own release, no plugin's.
    const sha = pushMono(r.full_name, 'plugins/ntfy/v1.0.0');
    code.get(r.full_name).tags['plugins/slack/v1.0.0'] = { sha, annotated: false };
    code.get(r.full_name).tags['v2.1.0'] = { sha, annotated: false };
    return;
  }
  if (r.full_name.endsWith('-mono')) {
    const sha = pushMono(r.full_name, 'plugins/ntfy/v0.3.0');
    code.get(r.full_name).tags['slack@0.2.0'] = { sha, annotated: false };
    return;
  }
  pushTag(r.full_name, 'v0.2.4');
  pushTag(r.full_name, 'v0.3.0');
}

export const repoOf = (fullName) => code.get(fullName);

/** Moves a repository to another owner, as a transfer on GitHub does: same id, new name. */
export function moveRepo(from, to) {
  const r = code.get(from);
  if (!r) return null;
  code.delete(from);
  code.set(to, r);
  return r;
}

/** Answers what the App asks of the repositories; false if `path` is none of it. */
export function serveRepos(req, res, { path, q, port, installations, json, redirect, permissionOf }) {
  const access = path.match(/^\/app\/installations\/(\d+)\/access_tokens$/);
  if (access && req.method === 'POST') {
    // The App's JWT, as GitHub reads it: a token that is no JWT is refused.
    if (!(req.headers.authorization ?? '').startsWith('Bearer ey'))
      return (json(res, 401, { message: 'A JSON web token could not be decoded' }), true);
    if (!installations.has(Number(access[1]))) return (json(res, 404, { message: 'Not Found' }), true);
    const token = `ghs_${randomBytes(18).toString('hex')}`;
    appTokens.set(token, Number(access[1]));
    return (json(res, 201, { token, expires_at: new Date(Date.now() + 3600_000).toISOString() }), true);
  }
  const load = path.match(/^\/_codeload\/([^/]+)\/([0-9a-f]+)$/);
  if (load) {
    const c = code.get(decodeURIComponent(load[1]))?.commits[load[2]];
    if (!c) return (json(res, 404, { message: 'Not Found' }), true);
    res.writeHead(200, { 'content-type': 'application/x-gzip', 'content-length': c.gz.length });
    return (res.end(c.gz), true);
  }
  const r = path.match(/^\/repos\/([^/]+\/[^/]+?)(\/.*)?$/);
  if (!r) return false;
  const inst = installations.get(appTokens.get((req.headers.authorization ?? '').replace(/^Bearer /, '')));
  const fullName = decodeURIComponent(r[1]);
  const repo = code.get(fullName);
  if (!inst || !repo || !inst.repos.some((x) => x.full_name === fullName)) return (json(res, 404, { message: 'Not Found' }), true);
  const rest = r[2] ?? '';
  if (rest === '') return (json(res, 200, { id: repo.id, full_name: fullName, private: repo.private }), true);
  const asked = rest.match(/^\/collaborators\/([^/]+)\/permission$/);
  if (asked) {
    const found = permissionOf?.(inst, fullName, decodeURIComponent(asked[1]));
    return (found ? json(res, 200, found) : json(res, 404, { message: 'Not Found' }), true);
  }
  if (rest === '/tags')
    return (
      json(
        res,
        200,
        Object.entries(repo.tags).map(([name, t]) => ({ name, commit: { sha: t.sha } })),
      ),
      true
    );
  if (rest === '/releases')
    return (
      json(
        res,
        200,
        Object.keys(repo.releases).map((tag) => ({ tag_name: tag, draft: false, published_at: '2026-10-25T09:00:00Z' })),
      ),
      true
    );
  let m = rest.match(/^\/git\/ref\/tags\/(.+)$/);
  if (m) {
    const t = repo.tags[decodeURIComponent(m[1])];
    if (!t) return (json(res, 404, { message: 'Not Found' }), true);
    return (json(res, 200, { object: t.annotated ? { type: 'tag', sha: `tag-${t.sha}` } : { type: 'commit', sha: t.sha } }), true);
  }
  m = rest.match(/^\/git\/tags\/tag-([0-9a-f]+)$/);
  if (m) return (json(res, 200, { object: { type: 'commit', sha: m[1] }, tagger: { date: '2026-10-25T09:00:00Z' } }), true);
  m = rest.match(/^\/git\/trees\/([0-9a-f]+)$/);
  if (m && repo.commits[m[1]]) {
    const { entries } = treeOf(repo.commits[m[1]].files);
    return (json(res, 200, { sha: m[1], tree: entries, truncated: false }), true);
  }
  m = rest.match(/^\/git\/blobs\/([0-9a-f]+)$/);
  if (m) {
    for (const c of Object.values(repo.commits)) {
      const b = treeOf(c.files).blobs.get(m[1]);
      if (b) {
        res.writeHead(200, { 'content-type': 'application/octet-stream', 'content-length': b.length });
        return (res.end(b), true);
      }
    }
    return (json(res, 404, { message: 'Not Found' }), true);
  }
  m = rest.match(/^\/tarball\/([0-9a-f]+)$/);
  if (m && repo.commits[m[1]]) return (redirect(res, `/_codeload/${encodeURIComponent(fullName)}/${m[1]}`), true);
  if (rest === '/license') {
    const c = repo.commits[q.get('ref')];
    return (c ? json(res, 200, { license: { spdx_id: c.license } }) : json(res, 404, { message: 'Not Found' }), true);
  }
  m = rest.match(/^\/releases\/tags\/(.+)$/);
  if (m) {
    const assets = repo.releases[decodeURIComponent(m[1])];
    if (!assets) return (json(res, 404, { message: 'Not Found' }), true);
    const url = (a) => `http://127.0.0.1:${port}/repos/${fullName}/releases/assets/${a.id}`;
    return (json(res, 200, { assets: assets.map((a) => ({ name: a.name, size: a.bytes.length, url: url(a) })) }), true);
  }
  m = rest.match(/^\/releases\/assets\/(\d+)$/);
  if (m) {
    const a = Object.values(repo.releases)
      .flat()
      .find((x) => x.id === Number(m[1]));
    if (!a || req.headers.accept !== 'application/octet-stream') return (json(res, 404, { message: 'Not Found' }), true);
    res.writeHead(200, { 'content-type': 'application/octet-stream', 'content-length': a.bytes.length });
    return (res.end(a.bytes), true);
  }
  m = rest.match(/^\/attestations\/sha256:([0-9a-f]{64})$/);
  if (m)
    return (
      attestations.has(m[1]) ? json(res, 200, { attestations: attestations.get(m[1]) }) : json(res, 404, { message: 'Not Found' }),
      true
    );
  return (json(res, 404, { message: 'Not Found' }), true);
}

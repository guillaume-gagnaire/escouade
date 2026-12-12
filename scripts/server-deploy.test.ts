// @vitest-environment node
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { check, updaterKey } from './minisign-verify.mjs';

// ESC-515: how escouade-server is distributed. The image and its examples open nothing by default and never the API
// without TLS on the Internet; the Release publishes the server's archives signed with the updater's key and its image
// with an attestation, the image tagged only once the release is published; the key that checks the archives is the
// updater's everywhere. The image itself and install.sh are tried for real by scripts/server-image-test.sh and
// scripts/server-install-test.sh (the CI's « Server (Linux) »).
const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (p: string) => fs.readFileSync(path.join(ROOT, p), 'utf8');
const IMAGE = 'ghcr.io/guillaume-gagnaire/escouade/escouade-server';

/** The text of a job of a workflow: from its line to the next job's. */
function job(file: string, name: string): string {
  const text = read(file);
  const start = text.indexOf(`\n  ${name}:\n`);
  expect(start, `${file} has a job ${name}`).toBeGreaterThan(-1);
  const rest = text.slice(start + 1);
  const next = rest.slice(1).search(/\n {2}[A-Za-z0-9_-]+:\n/);
  return next === -1 ? rest : rest.slice(0, next + 1);
}

describe('the Release of escouade-server', () => {
  const release = '.github/workflows/release.yml';

  it('builds, signs and uploads the archives of both architectures, and the release waits for them', () => {
    const server = job(release, 'server');
    expect(server).toContain("if: github.repository == 'guillaume-gagnaire/escouade'");
    expect(server).toContain('runner: ubuntu-22.04-arm');
    expect(server).toContain('runner: ubuntu-22.04');
    expect(server).toContain('--no-default-features');
    expect(server).toContain('sh scripts/server-release.sh');
    expect(server).toContain('TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}');
    expect(server).toContain("PUSH: '1'");
    for (const f of ['*.tar.gz', '*.tar.gz.sha256', '*.tar.gz.sig', 'install.sh']) expect(server).toContain(`dist/${f}`);
    expect(job(release, 'publish')).toContain('needs: [create, build, server, connector]');
  });

  // ESC-586: the team server is published as escouade-server is, by the same job and the same scripts.
  it("builds the browser's page before the server that embeds it, and packs no server without it (BC-1)", () => {
    const server = job(release, 'server');
    const page = server.indexOf('npm run build:web');
    expect(page).toBeGreaterThan(-1);
    expect(page).toBeLessThan(server.indexOf('--bin escouade-server --no-default-features'));
    expect(server).toMatch(/ESCOUADE_WEB_DIST: dist-web\n\s+run: cargo build --release --locked -p escouade --bin escouade-server/);
    const pack = read('scripts/server-package.sh');
    expect(pack).toContain('grep -aq "escouade-web-page:"');
    // The CI's archives of a debug build say they carry none.
    expect(read('.github/workflows/ci.yml')).toContain(
      'ESCOUADE_NO_WEB_PAGE=1 sh scripts/server-package.sh "$RUNNER_TEMP/escouade-server"',
    );
  });

  it('builds, tries in a bare container, signs and pushes the team server too, by the same script', () => {
    const server = job(release, 'server');
    expect(server).toContain('cargo build --release --locked -p escouade-team-server');
    // The trial before anything is signed or goes up.
    const trial = server.indexOf('bash /srv/scripts/team-server-trial.sh /srv/bin/escouade-team-server "${TAG#v}"');
    expect(trial).toBeGreaterThan(-1);
    expect(trial).toBeLessThan(server.indexOf('sh scripts/server-release.sh'));
    expect(server).toContain(
      'IMAGE=$REGISTRY/escouade-team-server sh scripts/server-release.sh src-tauri/target/release/escouade-team-server',
    );
    expect(server).toContain('IMAGE=$REGISTRY/escouade-server sh scripts/server-release.sh src-tauri/target/release/escouade-server');
    expect(server).toContain('path: dist/*-${{ matrix.arch }}.digest');
    // One job of images per program, each with its digests.
    const image = job(release, 'server-image');
    expect(image).toContain('program: [escouade-server, escouade-team-server, escouade-connector]');
    expect(image).toContain('IMAGE: ghcr.io/${{ github.repository }}/${{ matrix.program }}');
    expect(image).toContain('digests/$PROGRAM-x64.digest');
    expect(image).toContain('digests/$PROGRAM-arm64.digest');
    // The team server's version is the tag's (scripts/version.mjs sets it).
    expect(read('scripts/version.mjs')).toContain("'escouade-team-server', 'Cargo.toml'");
  });

  it('the team server’s image builds from its archive, and its compose and Coolify examples pull the published image', () => {
    const file = read('crates/escouade-team-server/Dockerfile');
    expect(file).toMatch(/^FROM \$\{PROGRAM\} AS program$/m);
    expect(file).toContain('escouade-team-server-${VERSION}-linux-${arch}.tar.gz');
    expect(file).toMatch(/^USER escouade-team$/m);
    expect(read('scripts/server-release.sh')).toContain('--build-arg PROGRAM=archive');
    for (const compose of ['crates/escouade-team-server/deploy/docker-compose.yml', 'crates/escouade-team-server/deploy/coolify.yml']) {
      const active = read(compose)
        .split('\n')
        .filter((l) => !l.trim().startsWith('#'))
        .join('\n');
      expect(active, compose).toContain('image: ghcr.io/guillaume-gagnaire/escouade/escouade-team-server:${ESCOUADE_TEAM_TAG:-latest}');
      // Never the team server's own port on the host: a proxy in TLS reaches it.
      expect(active, compose).not.toMatch(/- ["']?\d+:8443/);
    }
  });

  it('tags the image only once the release is published, `latest` never for a beta, and attests it', () => {
    const image = job(release, 'server-image');
    expect(image).toContain('needs: [publish, server, connector]');
    expect(image).toContain("if: github.repository == 'guillaume-gagnaire/escouade'");
    expect(image).toContain('docker buildx imagetools create');
    expect(image).toContain('node scripts/image-tags.mjs "$IMAGE" "$TAG"');
    expect(image).toContain('actions/attest-build-provenance@');
    expect(image).toContain('push-to-registry: true');
    expect(image).toContain('gh attestation verify "oci://');
    expect(image).not.toContain('TAURI_SIGNING');
    // Nothing else tags an image: the architectures' jobs push by digest alone.
    const others = read(release).replace(image, '');
    expect(others).not.toContain('imagetools create');
    const script = read('scripts/server-release.sh');
    expect(script).toContain('push-by-digest=true');
    expect(script).not.toMatch(/-t "\$IMAGE/);
  });

  it('signs with the updater’s key and checks the signature before anything goes up', () => {
    const script = read('scripts/server-release.sh');
    expect(script.indexOf('signer sign')).toBeLessThan(script.indexOf('minisign-verify.mjs'));
    expect(script.indexOf('minisign-verify.mjs')).toBeLessThan(script.indexOf('buildx build'));
  });

  it('checks an archive with the updater’s key everywhere: install.sh, escouade-server update, the Release', () => {
    const key = updaterKey();
    expect(read('deploy/install.sh')).toContain(`UPDATER_PUBKEY=${key}`);
    expect(read('src-tauri/src/server/update.rs')).toContain(`"${key}"`);
  });

  it('a signature holds for its file and its key alone', () => {
    const dir = 'tests/fixtures/server-update';
    const archive = fs.readFileSync(path.join(ROOT, dir, 'escouade-server-9.9.9-linux-x64.tar.gz'));
    const sig = read(`${dir}/escouade-server-9.9.9-linux-x64.tar.gz.sig`);
    const key = read(`${dir}/test-key.pub`);
    expect(() => check(archive, sig, key)).not.toThrow();
    const changed = Buffer.from(archive);
    changed[changed.length - 1] ^= 1;
    expect(() => check(changed, sig, key)).toThrow(/does not hold/);
    expect(() => check(archive, sig, updaterKey())).toThrow(/another key/);
  });
});

describe('the image and its examples open nothing by default', () => {
  it('the image runs as its own user, keeps its data in /data, has its HEALTHCHECK and exposes no port', () => {
    const file = read('deploy/Dockerfile');
    expect(file).toMatch(/^USER escouade$/m);
    expect(file).toMatch(/^VOLUME \/data$/m);
    expect(file).toMatch(/^HEALTHCHECK .*escouade-server", "health"/m);
    expect(file).toMatch(/^ENTRYPOINT \["\/usr\/bin\/tini", "--"\]$/m);
    expect(file).toContain('ESCOUADE_SERVER_IMAGE=1');
    expect(file).not.toMatch(/^EXPOSE/m);
    const instructions = file
      .split('\n')
      .filter((l) => !l.trim().startsWith('#'))
      .join('\n');
    expect(instructions).not.toMatch(/sudo/);
    // The browser's client off in the image unless ESCOUADE_SERVER_BROWSER=1 is given (BC-1).
    expect(instructions).not.toContain('ESCOUADE_SERVER_BROWSER');
    expect(file).toContain('ESCOUADE_SERVER_BROWSER=1');
    // Without ESCOUADE_SERVER_LISTEN, the API listens on 127.0.0.1 of the container alone.
    expect(file).not.toMatch(/ENV[^\n]*ESCOUADE_SERVER_LISTEN/);
    // SR1-12: every base pinned by the digest of its index, and what 0.0.0.0 exposes said.
    const bases = [...file.matchAll(/^FROM\s+(\S+)/gm)].map((m) => m[1]);
    expect(bases.length).toBeGreaterThanOrEqual(2);
    for (const base of bases) expect(base, base).toMatch(/^docker\.io\/library\/[a-z]+:[\w.-]+@sha256:[0-9a-f]{64}$/);
    expect(file).not.toMatch(/^ARG\s+\w*IMAGE/m);
    expect(file).toMatch(/in\s+(#\s+)?clear/);
    expect(read('.github/dependabot.yml')).toMatch(/package-ecosystem: docker\n\s+directory: \/deploy/);
  });

  for (const compose of ['deploy/docker-compose.yml', 'deploy/coolify/docker-compose.yml']) {
    // Coolify's example has a domain (EX-3): Coolify's proxy holds TLS, no port published, no SSH account on the host.
    const coolify = compose.includes('coolify');
    it(`${compose}: ${coolify ? 'a domain behind Coolify’s proxy alone' : 'the port on 127.0.0.1 of the host alone'}, read-only, no capability`, () => {
      const text = read(compose);
      const active = text
        .split('\n')
        .filter((l) => !l.trim().startsWith('#'))
        .join('\n');
      // On a minor version, never `latest` (SR1-12); the tag the Release puts on a stable version (image-tags.mjs).
      expect(active).toMatch(new RegExp(`image: ${IMAGE.replace(/[.]/g, '\\.')}:\\d+\\.\\d+\\n`));
      expect(active).not.toContain(':latest');
      // 0.0.0.0 said: in clear on the container's network.
      expect(text).toMatch(/ESCOUADE_SERVER_LISTEN[^\n]*0\.0\.0\.0/);
      expect(text).toMatch(/in clear/);
      const ports = [...active.matchAll(/^\s+- ["']?([^"'\s]+)["']?$/gm)].map((m) => m[1]).filter((p) => /^[\d.]*:?\d+:\d+$/.test(p));
      expect(ports).toEqual(coolify ? [] : ['127.0.0.1:46480:46480']);
      expect(active).toContain('read_only: true');
      expect(active).toMatch(/cap_drop:\n\s+- ALL/);
      expect(active).toContain('no-new-privileges:true');
      expect(active).toMatch(/mem_limit: \d+[mg]/);
      expect(active).toMatch(/pids_limit: \d+/);
      // A domain only through Coolify's proxy, which holds TLS; nothing else listens on the Internet.
      if (coolify) {
        expect(active).toMatch(/- SERVICE_FQDN_ESCOUADE_46480\n/);
        expect(active).toMatch(/- ESCOUADE_SERVER_ALLOW_HOSTS=\$\{SERVICE_FQDN_ESCOUADE\}\n/);
        expect(active).toMatch(/- ESCOUADE_SERVER_BEHIND_PROXY=1\n/);
        expect(active).not.toMatch(/^\s+ports:/m);
        // Neither an SSH account on the host nor a tunnel: the poste reaches it by its https address.
        expect(text).not.toMatch(/useradd|authorized_keys|ssh -N/);
      } else {
        expect(active).not.toContain('SERVICE_FQDN');
      }
      // The names on the loopback (RP-7): the sysctl of the container's network, active, no capability given back; the
      // extra_hosts of each name at its address 127.77.x.y, from `escouade-server gate-hosts`; the variable that turns
      // them on said.
      expect(active).toMatch(/sysctls:\n\s+- net\.ipv4\.ip_unprivileged_port_start=0\n/);
      expect(active).not.toMatch(/cap_add/);
      expect(text).toMatch(/# extra_hosts:\n(\s+#\s+- '[a-z0-9.-]+:127\.77\.\d{1,3}\.\d{1,3}'\n)+/);
      expect(text).toContain('escouade-server gate-hosts');
      expect(text).toMatch(/ESCOUADE_SERVER_GATE_LOOPBACK[=:] ?1/);
      // The addresses of the example are the ones the plan gives those names (escouade_gate::loopback, pinned there).
      expect(text).toContain("'nexus.acme.internal:127.77.58.106'");
      expect(text).toContain("'gitlab.acme.internal:127.77.237.168'");
      // The browser's client (BC-1) left off, and said so in a comment.
      expect(active).not.toContain('ESCOUADE_SERVER_BROWSER');
      expect(text).toMatch(/#\s*-?\s*ESCOUADE_SERVER_BROWSER/);
      expect(text).toMatch(/browser's client stays off/);
    });
  }

  it('out of the image, nothing writes /etc/hosts (RP-7): the code only names it in its comments', () => {
    const roots = ['crates', 'src-tauri/src', 'src', 'deploy', 'plugins'];
    const seen = [];
    const walk = (dir) => {
      for (const e of fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true })) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) {
          if (!['node_modules', 'target', 'dist', '.svelte-kit'].includes(e.name)) walk(p);
        } else if (/\.(rs|ts|js|mjs|sh|svelte|py)$/.test(e.name) || e.name === 'Dockerfile') {
          const text = fs.readFileSync(path.join(ROOT, p), 'utf8');
          for (const line of text.split('\n')) {
            if (!line.includes('/etc/hosts')) continue;
            const t = line.trim();
            const comment = t.startsWith('//') || t.startsWith('#') || t.startsWith('*') || t.startsWith('/*');
            if (!comment) seen.push(`${p}: ${t}`);
          }
        }
      }
    };
    for (const r of roots) if (fs.existsSync(path.join(ROOT, r))) walk(r);
    expect(seen).toEqual([]);
  }, 60_000);

  it('the image’s name is the one the server tells a client to pull', () => {
    expect(read('src-tauri/src/remoteapi/proto.rs')).toContain(`pub const SERVER_IMAGE: &str = "${IMAGE}";`);
  });

  it('no example of the docs publishes the API but on 127.0.0.1', () => {
    const docs = [
      'README.md',
      'README.en.md',
      'website/content/docs/fr/server.md',
      'website/content/docs/en/server.md',
      'deploy/README.md',
    ].filter((p) => fs.existsSync(path.join(ROOT, p)));
    expect(docs.length).toBeGreaterThanOrEqual(4);
    for (const p of docs) {
      const text = read(p);
      for (const m of text.matchAll(/(?:-p|--publish)\s+(\S+)/g)) expect(m[1], `${p}: ${m[0]}`).toMatch(/^127\.0\.0\.1:/);
      for (const m of text.matchAll(/["'](\d+:\d+(?::\d+)?)["']/g)) expect(m[1], `${p}: ${m[0]}`).toMatch(/^127\.0\.0\.1:/);
      expect(text, p).not.toMatch(/ws:\/\/(?!127\.0\.0\.1|localhost)[a-z]/);
    }
  });
});

// BC-6 (ESC-707): systemd starts the server again after a failure, never when that would change nothing.
describe('the units of install.sh', () => {
  const install = read('deploy/install.sh');
  const units = [...install.matchAll(/cat >"\$tmp\/unit" <<EOF\n([\s\S]*?)\nEOF\n/g)].map((m) => m[1]);
  const code = (name: string) => {
    const m = read('src-tauri/src/server/mod.rs').match(new RegExp(`pub const ${name}: i32 = (\\d+);`));
    expect(m, name).not.toBeNull();
    return Number(m![1]);
  };

  it('are two, of the system and of the user', () => {
    expect(units).toHaveLength(2);
    expect(units[0]).toContain('WantedBy=multi-user.target');
    expect(units[1]).toContain('WantedBy=default.target');
  });

  it("start it again after a failure, and not on escouade-server's codes of the arguments and of the folder held", () => {
    const held = code('EXIT_HELD');
    const invalid = code('EXIT_INVALID');
    expect(code('EXIT_FAILED')).toBe(1);
    expect(new Set([held, invalid, 0, 1]).size).toBe(4);
    for (const unit of units) {
      expect(unit).toContain('\nRestart=always\n');
      const prevent = unit.match(/^RestartPreventExitStatus=(.*)$/m);
      expect(prevent, unit).not.toBeNull();
      const codes = prevent![1].split(/\s+/).map(Number).sort();
      expect(codes).toEqual([invalid, held].sort());
      // A failure (1), a crash (a signal) and the stop of an update (0) are still started again.
      expect(codes).not.toContain(0);
      expect(codes).not.toContain(1);
      expect(unit).not.toMatch(/RestartPreventExitStatus=.*(SIG|0\b)/);
    }
    // The help of escouade-server says them.
    const help = read('src-tauri/src/server/mod.rs');
    expect(help).toContain('Codes de sortie :');
    expect(help).toContain('Exit codes:');
  });

  it('carry the browser’s client when --browser asks, keep it until --no-browser, and say how to open its page', () => {
    expect(install).toMatch(/--browser\) browser=1 ;;/);
    expect(install).toMatch(/--no-browser\) browser=0 ;;/);
    // Written after ExecStart, in both units, when it is on alone; none of the units writes it by itself.
    for (const unit of units) expect(unit).not.toContain('ESCOUADE_SERVER_BROWSER');
    expect(install).toContain('Environment=ESCOUADE_SERVER_BROWSER=1');
    expect(install).toContain("The browser's client stays on, as the service had it (--no-browser turns it off).");
    // The address of the page, at an uncommon local port of its own (ESC-75): not 46480, the API's, nor 8765.
    expect(install).toContain('PAGE_PORT=47823');
    expect(install).toContain('open http://127.0.0.1:$PAGE_PORT/');
    expect(install).toContain('page_tunnel="ssh -N -L $PAGE_PORT:$socket_path <this server>"');
    expect(install).toContain('page_tunnel="ssh -N -L $PAGE_PORT:127.0.0.1:$port <this server>"');
    expect(install).not.toContain('local_port');
  });

  it('says what a local port lent to another program risks, before or after, and what to do (ESC-75, BC9-03)', () => {
    const step = install.slice(install.indexOf("4. The browser's client is on"));
    const said = step.slice(0, step.indexOf('EOF')).replace(/\s+/g, ' ');
    expect(said).toContain('Keep that local port ($PAGE_PORT, or another uncommon one) to Escouade alone');
    expect(said).toContain('another program served on it, before or after');
    expect(said).toContain('acts as that browser as long as one of its pages stays open or cached');
    expect(said).toContain('« Oublier ce serveur » (Forget this server) in the page, then pair it again');
  });

  it('runs the program in place as its user alone: with --system, the service’s user may change it (BC-9)', () => {
    // Each run of it goes through as_user (runuser with --system); its other mentions (whether it is there, cmp, the
    // link, the units) run nothing. scripts/server-install-test.sh tries it for real.
    const runs = install.split('\n').filter((l) => /"\$dir\/escouade-server" [a-z-]/.test(l) && !/^\s*#/.test(l));
    expect(runs.length).toBeGreaterThanOrEqual(4);
    for (const l of runs) expect(l).toMatch(/as_user "\$dir\/escouade-server" /);
    expect(install).toContain('as_user() { runuser -u "$user" -- env HOME="$home" "$@"; }');
  });

  it('with --system, writes and runs nothing its service’s user may change as root (BC9-05)', () => {
    const code = install.split('\n').filter((l) => !/^\s*#/.test(l));
    // What touches the folder of the program ($dir, in the user's home) is done as that user, root writing nothing there.
    const touches = code.filter((l) => /^\s*(rm|cp|mv|mkdir|chown|ln)\b.*"\$(dir|home)[/".]/.test(l));
    // The removal of a user's folder whose account is gone and --purge (its home with it) are root's alone; the link of
    // a service of the user is that user's own (no root there).
    const allowed = /rm -rf "\$dir" "\$dir.new" "\$dir.old"|rm -rf "\$home"|rm -rf "\$data"|ln -sfn "\$dir\/escouade-server" "\$bin_link"/;
    expect(touches.filter((l) => !allowed.test(l))).toEqual([]);
    for (const op of ['rm -rf "$dir.new"', 'cp -R "$src" "$dir.new"', 'rm -rf "$dir.old"', 'mv "$dir.new" "$dir"'])
      expect(install).toContain(`as_user ${op}`);
    expect(install).toContain(`as_user sh -c '[ ! -d "$1" ] || mv "$1" "$1.old"' - "$dir"`);
    expect(install).toContain('as_user mkdir -p "$home/.local/share" "$home/.local/bin"');
    expect(code.join('\n')).not.toMatch(/chown -R/);
    // Opened as root's, whatever owner the archive names, readable by the user and nobody, writable by none.
    expect(install).toContain('tar --no-same-owner -xzf');
    expect(install).toContain('chmod -R u+rwX,go=rX "$tmp/x"');
    // The program of an archive asked its version as nobody, or not run (its name read), never as root.
    expect(install).toContain('runuser -u nobody -- env HOME=/nonexistent "$src/escouade-server" --version');
    expect(install).toContain('version=$(archive_version)');
    const runsSrc = code.filter((l) => /"\$src\/escouade-server" --version/.test(l));
    expect(runsSrc).toHaveLength(2);
    expect(code.join('\n')).toMatch(/if \[ "\$system" = 0 \]; then\n\s*"\$src\/escouade-server" --version/);
    // /usr/local/bin: a launcher of root's that runs the program as its user alone, and says sudo -u.
    expect(install).toContain('install -m 0755 -o root -g root "$tmp/launcher" "$bin_link.new"');
    expect(install).toContain('if [ "\\$(id -u)" != "\\$(id -u $user 2>/dev/null)" ]; then');
    expect(install).toContain('sudo -u $user -H escouade-server \\$*');
    expect(install).toContain('exec $dir/escouade-server "\\$@"');
    // The link stays for a service of the user alone (its ~/.local/bin, no root there): after the launcher's branch.
    expect(install.split('ln -sfn')).toHaveLength(2);
    expect(install.indexOf('ln -sfn')).toBeGreaterThan(install.indexOf('exec $dir/escouade-server'));
    expect(install).toContain('die "--user: the service never runs as root (its agents would)"');
  });

  it('checks a local archive (--archive) as a download, refuses it unsigned, and says --insecure-unsigned loudly', () => {
    expect(install).toContain('[ -f "$archive.sig" ] || die');
    expect(install).toContain('[ -f "$archive.sha256" ] || die');
    expect(install).toContain('verify "$archive" "$archive.sig" || die');
    expect(install).toContain('check_sha256 "$archive" "$archive.sha256" || die');
    expect(install).toContain('THE SIGNATURE OF $name IS NOT CHECKED');
    expect(install).toContain('--insecure-unsigned goes with --archive');
  });
});

// The scripts of the server mode are run by `sh`, which is bash under macOS and Git Bash, and dash under Debian: each
// shell must read them. An apostrophe in a `"${VAR:?message}"` passes dash and bash in its POSIX mode, and breaks the
// whole script for bash (ESC-515's test return).
describe('the scripts of the server mode', () => {
  const SCRIPTS = [
    'deploy/install.sh',
    'scripts/server-package.sh',
    'scripts/server-release.sh',
    'scripts/server-image-test.sh',
    'scripts/server-install-test.sh',
    'scripts/server-trial.sh',
    'scripts/server-libs.sh',
    'scripts/team-server-trial.sh',
    'scripts/team-server-image-test.sh',
  ];
  const has = (shell: string) => spawnSync(shell, ['-c', 'exit 0']).status === 0;

  // One shell started per script: over a second each on a loaded Windows (Git Bash), hence the time given.
  for (const shell of ['bash', 'dash']) {
    it.skipIf(!has(shell))(
      `${shell} reads each of them`,
      () => {
        for (const s of SCRIPTS) {
          const r = spawnSync(shell, ['-n', s], { cwd: ROOT, encoding: 'utf8' });
          expect(r.status, `${shell} -n ${s}: ${r.stderr}`).toBe(0);
        }
      },
      60_000,
    );
  }

  it('none puts an apostrophe in the message of a parameter’s expansion', () => {
    for (const s of SCRIPTS) {
      expect(read(s), s).not.toMatch(/\$\{[A-Za-z_0-9]+:[?=+-][^}]*'/);
    }
  });
});

// @vitest-environment node
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

// ESC-602 (RP-6): how escouade-connector is distributed. The Release builds it static for Linux x64 and arm64, signed for
// Windows, for macOS without service nor Apple's signature, each file signed by the updater's key with its SHA-256, and
// its distroless image pushed by digest, tagged and attested once the release is published; the unit of systemd is
// hardened; nothing is published but by a tag. The service, the update and the image are tried for real by
// scripts/connector-install-container.sh, connector-image-test.sh and connector-service-test.ps1 (the CI's « Connector »).
const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (p: string) => fs.readFileSync(path.join(ROOT, p), 'utf8');

/** The text of a job of a workflow: from its line to the next job's. */
function job(file: string, name: string): string {
  const text = read(file);
  const start = text.indexOf(`\n  ${name}:\n`);
  expect(start, `${file} has a job ${name}`).toBeGreaterThan(-1);
  const rest = text.slice(start + 1);
  const next = rest.slice(1).search(/\n {2}[A-Za-z0-9_-]+:\n/);
  return next === -1 ? rest : rest.slice(0, next + 1);
}

describe('the Release of escouade-connector', () => {
  const release = '.github/workflows/release.yml';
  const connector = job(release, 'connector');

  it('builds each system: Linux static, Windows signed, macOS, on runners of their architecture', () => {
    expect(connector).toContain("if: github.repository == 'guillaume-gagnaire/escouade'");
    for (const target of [
      'x86_64-unknown-linux-musl',
      'aarch64-unknown-linux-musl',
      'x86_64-pc-windows-msvc',
      'aarch64-apple-darwin',
      'x86_64-apple-darwin',
    ])
      expect(connector).toContain(`target: ${target}`);
    expect(connector).toContain('runner: ubuntu-22.04-arm');
    expect(connector).toContain('cargo build --release --locked -p escouade-connector --target "$TARGET"');
    expect(connector).toMatch(/statically linked\|static-pie linked/);
    expect(connector).toContain('node scripts/windows-signing.mjs sign');
    expect(connector).toContain('AZURE_CLIENT_SECRET: ${{ secrets.AZURE_CLIENT_SECRET }}');
  });

  it('signs each file by the updater’s key, uploads it with its SHA-256 to the draft, and the release waits for it', () => {
    expect(connector).toContain('sh scripts/connector-release.sh');
    expect(connector).toContain('TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}');
    expect(connector).toContain('dist/escouade-connector.json dist/install-connector.sh');
    expect(job(release, 'publish')).toMatch(/needs: \[[^\]]*connector[^\]]*\]/);
    const script = read('scripts/connector-release.sh');
    expect(script).toContain('signer sign');
    expect(script).toContain('minisign-verify.mjs');
    expect(script).toContain('push-by-digest=true');
    expect(read('scripts/connector-package.sh')).toContain('sha256sum');
  });

  it('tags and attests its image only once the release is published, with the servers’', () => {
    const image = job(release, 'server-image');
    expect(image).toContain('needs: [publish, server, connector]');
    expect(image).toMatch(/program: \[[^\]]*escouade-connector\]/);
    expect(image).toContain('actions/attest-build-provenance');
    expect(connector).toContain('name: server-image-connector-${{ matrix.arch }}');
    // The binaries' attestations: every file of the release but the JSON and the signatures, the connector's included.
    expect(job(release, 'attest')).toContain('endswith(".json") or endswith(".sig")');
  });

  it('writes no secret: the jobs read the repository’s', () => {
    for (const text of [connector, read('scripts/connector-release.sh'), read('deploy/connector/install.sh')]) {
      expect(text).not.toMatch(/-----BEGIN|RWR[A-Za-z0-9+/]{40}|ghp_[A-Za-z0-9]{20}/);
    }
  });
});

describe('the image and the service of escouade-connector', () => {
  it('is distroless: the static program alone, never root, read-only, an update being a new image', () => {
    const file = read('deploy/connector/Dockerfile');
    expect(file).toMatch(/^FROM scratch$/m);
    expect(file).toMatch(/^USER 65532:65532$/m);
    expect(file).toContain('ESCOUADE_CONNECTOR_IMAGE=1');
    expect(file).toMatch(/^FROM docker\.io\/library\/debian:trixie-slim@sha256:[0-9a-f]{64} AS unpack$/m);
    const compose = read('deploy/connector/docker-compose.yml');
    for (const line of ['read_only: true', 'cap_drop: [ALL]', 'no-new-privileges:true']) expect(compose).toContain(line);
    expect(compose).not.toContain('ports:');
    const kube = read('deploy/connector/kubernetes.yml');
    for (const line of [
      'readOnlyRootFilesystem: true',
      'allowPrivilegeEscalation: false',
      'runAsNonRoot: true',
      'drop: [ALL]',
      'replicas: 1',
    ])
      expect(kube).toContain(line);
  });

  it('runs under systemd hardened: an account of its own, the system read-only, no capability, IPv4 and IPv6 alone', () => {
    const unit = read('deploy/connector/escouade-connector.service');
    for (const line of [
      'DynamicUser=yes',
      'ProtectSystem=strict',
      'ProtectHome=yes',
      'NoNewPrivileges=yes',
      'RestrictAddressFamilies=AF_INET AF_INET6',
      'CapabilityBoundingSet=',
      'AmbientCapabilities=',
      'StateDirectory=escouade-connector',
      'ExecStartPre=+/usr/local/bin/escouade-connector apply-update',
      'Restart=always',
    ])
      expect(unit).toMatch(new RegExp(`^${line.replace(/[+]/g, '\\+')}$`, 'm'));
    const install = read('deploy/connector/install.sh');
    // Nothing started nor enabled before the pairing: said to the IT, never run (a running service is started again).
    const run = install.split('\n').filter((l) => !/^\s*(#|say )/.test(l));
    expect(run.filter((l) => /systemctl (enable|start)\b/.test(l))).toEqual([]);
    expect(install).toContain('signature refused');
    expect(install).toContain(read('src-tauri/tauri.conf.json').match(/"pubkey": "([^"]+)"/)?.[1] ?? 'the updater’s key');
  });
});

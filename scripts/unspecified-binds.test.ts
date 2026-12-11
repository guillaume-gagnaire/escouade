// No bind on every address of the machine but where it is the point (ESC-77). The Windows Firewall asks « Autoriser
// l'accès » of a program that listens (TCP) or binds (UDP) on an address other than the loopback, once per path: every
// worktree, every target and every hash of a test binary asked again. The tests and the e2e listen on 127.0.0.1 or ::1;
// a bind on `UNSPECIFIED`, `0.0.0.0` or `[::]` stays only in the closed list below, each with its reason in a comment
// right above it in the code (`// unspecified-bind: <why>`). scripts/firewall-probe.ps1 measures it under Windows.
import { globSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const ROOT = path.resolve(import.meta.dirname, '..');

/** The places a bind on every address is the point: the file, how many there are, and why. Closed: add none lightly. */
const ALLOWED: Record<string, { count: number; why: string }> = {
  'src-tauri/src/phone/stack.rs': {
    count: 3,
    why: "the phone's private network, turned on by the user: reached from 4G on [::]:51820 (its address a parameter, the loopback in the tests)",
  },
  'src-tauri/src/phone/nat.rs': {
    count: 1,
    why: "NAT-PMP and STUN, asked of the user's box and of the Internet once the phone's network is on (the loopback toward a fake)",
  },
  'src-tauri/src/phone/tailscale.rs': {
    count: 1,
    why: "MagicDNS asked once a utun of Tailscale is found, the phone's network on (never in the tests: Tailscale is given)",
  },
  'crates/escouade-cert/src/own.rs': {
    count: 1,
    why: "the outbound addresses for the names of a server's own certificate: UDP « connected » to a documentation address, no packet sent, the socket dropped at once",
  },
  'crates/escouade-mobile/src/tunnel/engine.rs': {
    count: 2,
    why: "the phone's own side of the tunnel, toward the computer over the Internet (the loopback toward a core of test)",
  },
};

/** The unspecified address of Rust's std: a bind wherever it is, even put in a variable or a function first. */
const CONSTANT = /\bIpv[46]Addr::UNSPECIFIED\b/;
/** What a bind on every address looks like near a call that binds: in Rust, and in the tests' Node. */
const UNSPECIFIED = [
  /\bIpv4Addr::new\(\s*0\s*,\s*0\s*,\s*0\s*,\s*0\s*\)/,
  /\bIpv6Addr::new\(\s*0(\s*,\s*0){7}\s*\)/,
  /["'`]0\.0\.0\.0(:\d*)?["'`]/,
  /["'`]\[::\](:\d*)?["'`]/,
  /["'`]::(:\d*)?["'`]/,
];
/** A call that binds or listens. */
const BINDS = /(\bbind(_udp)?\s*\(|::bind\b|\.listen\s*\(|\bTcpListener::bind\b|\bUdpSocket::bind\b)/;
/** How far from the address the call may be (an address put in a variable, then bound). */
const NEAR = 4;

export interface Site {
  file: string;
  line: number;
  text: string;
  justified: boolean;
}

/** The binds on every address of one file's text. */
export function sitesOf(file: string, text: string): Site[] {
  const lines = text.split('\n');
  const out: Site[] = [];
  lines.forEach((l, i) => {
    const code = l.replace(/\/\/.*$/, '');
    if (!CONSTANT.test(code)) {
      // An address in an assertion is said, not bound.
      if (/\bassert/.test(code) || !UNSPECIFIED.some((re) => re.test(code))) return;
      const around = lines.slice(Math.max(0, i - NEAR), i + NEAR + 1).map((x) => x.replace(/\/\/.*$/, ''));
      if (!around.some((x) => BINDS.test(x))) return;
    }
    const above = lines.slice(Math.max(0, i - 3), i);
    out.push({ file, line: i + 1, text: l.trim(), justified: above.some((x) => /\/\/\s*unspecified-bind:\s*\S/.test(x)) });
  });
  return out;
}

const SOURCES = [
  'src-tauri/src/**/*.rs',
  'src-tauri/tests/**/*.rs',
  'src-tauri/examples/**/*.rs',
  'src-tauri/benches/**/*.rs',
  'crates/*/src/**/*.rs',
  'crates/*/tests/**/*.rs',
  'crates/*/examples/**/*.rs',
  'plugins/*/src/**/*.rs',
  'plugins/*/tests/**/*.rs',
  'plugins/*.rs',
  'tests/e2e/**/*.ts',
  'tests/fixtures/**/*.{mjs,js,ts}',
  'scripts/**/*.{mjs,ts}',
];

function files(): string[] {
  return SOURCES.flatMap((g) => globSync(g, { cwd: ROOT }))
    .map((f) => f.split(path.sep).join('/'))
    .filter((f) => !/(^|\/)(target|node_modules|dist)\//.test(f) && f !== 'scripts/unspecified-binds.test.ts');
}

describe('the binds on every address of the machine', () => {
  const all = files();
  const sites = all.flatMap((f) => sitesOf(f, readFileSync(path.join(ROOT, f), 'utf8')));

  it('reads the code of the app, the crates, the plugins and the tests', () => {
    expect(all.length).toBeGreaterThan(500);
    for (const f of ['src-tauri/src/phone/stack.rs', 'crates/escouade-mobile/src/tunnel/engine.rs', 'tests/e2e/phone.spec.ts'])
      expect(all).toContain(f);
  });

  it('are only in the closed list of places where they are the point', () => {
    const counts: Record<string, number> = {};
    for (const s of sites) counts[s.file] = (counts[s.file] ?? 0) + 1;
    const outside = sites.filter((s) => !ALLOWED[s.file]).map((s) => `${s.file}:${s.line}: ${s.text}`);
    expect(outside, 'bind on 127.0.0.1 or ::1 instead (or say why in ALLOWED and in the code)').toEqual([]);
    for (const [file, { count }] of Object.entries(ALLOWED)) expect(counts[file] ?? 0, file).toBe(count);
  });

  it('each say why, right above them', () => {
    expect(sites.filter((s) => !s.justified).map((s) => `${s.file}:${s.line}: ${s.text}`)).toEqual([]);
  });
});

describe('what the guard sees', () => {
  it('finds a bind on 0.0.0.0, on [::] or on UNSPECIFIED, near or far', () => {
    const found = (t: string) => sitesOf('x.rs', t).length;
    expect(found('let s = UdpSocket::bind("0.0.0.0:0")?;')).toBe(1);
    expect(found('let s = TcpListener::bind("[::]:8443").await?;')).toBe(1);
    expect(found('UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))')).toBe(1);
    expect(found('fn any() -> SocketAddr {\n    (Ipv6Addr::UNSPECIFIED, 0).into()\n}')).toBe(1);
    expect(found('let any = if v4 {\n "0.0.0.0:0"\n} else {\n "[::]:0"\n};\nlet s = UdpSocket::bind(any.parse()?)?;')).toBe(2);
    expect(found("s.bind(port, '0.0.0.0', () => {})")).toBe(1);
    expect(found("server.listen(port, '::')")).toBe(1);
  });

  it('leaves the loopback, a route, an option parsed and an address said alone', () => {
    const found = (t: string) => sitesOf('x.rs', t).length;
    expect(found('UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))')).toBe(0);
    expect(found('let r = Range::parse("0.0.0.0/0");')).toBe(0);
    expect(found('server::parse(&args("--listen 0.0.0.0"))')).toBe(0);
    expect(found('assert_eq!(a.connector.listen, Some("0.0.0.0:8443".parse().unwrap()));')).toBe(0);
    expect(found('// UdpSocket::bind("0.0.0.0:0") was here')).toBe(0);
    expect(found('let s = UdpSocket::bind(at)?;\nassert_eq!(at("203.0.113.7:9"), "0.0.0.0:0".parse().unwrap());')).toBe(0);
  });

  it('takes the reason of the line right above', () => {
    const [s] = sitesOf('x.rs', '// unspecified-bind: the phone, from 4G\nUdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))');
    expect(s.justified).toBe(true);
    const [t] = sitesOf('x.rs', 'UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))');
    expect(t.justified).toBe(false);
  });
});

// ESC-98: no secret of the pairing reaches a log, in a debug build as in a release one.
//
// With `loggingBehavior: "debug"`, a debug build of Capacitor logs every plugin call with its arguments and every result
// with its data: `native-bridge.js` writes them to the console (which reaches logcat as `Capacitor/Console`, and the
// Xcode console under iOS), and `Bridge.callPluginMethod` writes `methodData` to logcat. The QR code's text, which
// carries the phone's WireGuard private key, crossed the bridge twice (the scanner's result, then `readPairing`), and
// the proxy's secret comes back in `startTunnel`/`tunnelStatus`. `"none"` turns off all of Capacitor's logging, its
// native side's included (`Logger.shouldLog`, `CAPLog.enableLogging`), whatever the build: this test runs Capacitor's own
// bridge (the very file the app ships) under the app's configuration, read as Capacitor reads it, and fails if one of
// them reaches the console. The plugin's own native and Rust sides log nothing: checked at the end.
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const read = (path: string) => readFileSync(here(path), 'utf8');

const config = JSON.parse(read('../../capacitor.config.json')) as Record<string, any>;
const bridgeJs = read('../../node_modules/@capacitor/android/capacitor/src/main/assets/native-bridge.js');

/** The text of every file ending in `ext` under `dir`. */
const tree = (dir: string, ext: string) =>
  (readdirSync(here(dir), { recursive: true }) as string[])
    .filter((f) => f.endsWith(ext))
    .map((f) => read(`${dir}/${f.replaceAll('\\', '/')}`))
    .join('\n');

type Platform = 'android' | 'ios';

/**
 * Whether Capacitor logs, as it reads its configuration: `CapConfig` (Android) and `CAPInstanceDescriptor` (iOS) take
 * `<platform>.loggingBehavior`, else `loggingBehavior`, else `debug`; `none` never, `production` always, `debug` in a
 * debug build alone.
 */
function capacitorLogs(c: Record<string, any>, platform: Platform, debugBuild: boolean): boolean {
  const behavior = String(c[platform]?.loggingBehavior ?? c.loggingBehavior ?? 'debug').toLowerCase();
  if (behavior === 'none') return false;
  if (behavior === 'production') return true;
  return debugBuild;
}

/** A WireGuard private key made up for the test (32 bytes, base64), and a QR code of pairing that carries it. */
const PRIVATE_KEY = 'yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=';
const PROXY_SECRET = 'f3c1e2d4a5b6978812345678abcdef00';
const QR = JSON.stringify({
  escouade: 1,
  name: 'DESKTOP-7QK2',
  version: '2.3.0',
  code: 'K7QX-2M4P',
  expiresAt: 4_102_444_800_000,
  tunnel: { endpoint: '203.0.113.7:51820', api: '10.77.0.1:4100', privateKey: PRIVATE_KEY, address: '10.77.0.2/32' },
});
const SECRETS = [QR, PRIVATE_KEY, PROXY_SECRET];

/**
 * Capacitor's bridge in a WebView of `platform`, logging or not; every console line it writes, and what it posts to
 * the native side.
 */
function webView(platform: Platform, isLoggingEnabled: boolean) {
  const lines: string[] = [];
  const posted: any[] = [];
  const say =
    (level: string) =>
    (...args: unknown[]) =>
      lines.push(`${level} ${args.map((a) => (typeof a === 'string' ? a : JSON.stringify(a))).join(' ')}`);
  const console = Object.fromEntries(
    ['log', 'info', 'debug', 'warn', 'error', 'trace', 'dir', 'groupCollapsed', 'groupEnd'].map((m) => [m, say(m)]),
  );
  const win: Record<string, any> = {
    // What the bridge keeps aside of the WebView's own, unpatched (CapacitorHttp is off).
    fetch: globalThis.fetch,
    XMLHttpRequest: globalThis.XMLHttpRequest,
    console,
    Capacitor: { DEBUG: true, isLoggingEnabled, Plugins: {} },
  };
  if (platform === 'android') win.androidBridge = { postMessage: (s: string) => posted.push(JSON.parse(s)) };
  else win.webkit = { messageHandlers: { bridge: { postMessage: (d: any) => posted.push(d) } } };
  // The bridge as the WebView runs it, its global the test's window (its `window.onerror` too).
  new Function('globalThis', 'window', bridgeJs)(win, win);
  const cap = win.Capacitor;
  /** A call of the page, answered by the native side with `data`. */
  const call = async (pluginId: string, methodName: string, options: Record<string, unknown>, data: unknown) => {
    const pending = cap.nativePromise(pluginId, methodName, options);
    const sent = posted.filter((p) => p.pluginId === pluginId && p.methodName === methodName).at(-1);
    const answer = { callbackId: sent.callbackId, pluginId, methodName, success: true, data };
    if (platform === 'android') win.androidBridge.onmessage({ data: JSON.stringify(answer) });
    else cap.fromNative(answer);
    return pending;
  };
  return { lines, call };
}

/** The pairing's way across the bridge: the scanner, the QR handed over, the key, the tunnel, the end. */
async function pair(platform: Platform, isLoggingEnabled: boolean): Promise<string> {
  const { lines, call } = webView(platform, isLoggingEnabled);
  const scanned = await call('CapacitorBarcodeScanner', 'scanBarcode', { hint: 0 }, { ScanResult: QR, format: 0 });
  expect(scanned.ScanResult).toBe(QR);
  await call('EscouadeMobile', 'readPairing', { space: 's-1', qr: QR }, { kind: 'tunnel', code: 'K7QX-2M4P' });
  await call('EscouadeMobile', 'pairingKey', { space: 's-1' }, { publicKey: 'cHVibGlj' });
  const up = {
    state: 'up',
    baseUrl: `http://127.0.0.1:41234/${PROXY_SECRET}`,
    websocketUrl: `ws://127.0.0.1:41234/${PROXY_SECRET}/remote`,
  };
  await call('EscouadeMobile', 'startTunnel', { space: 's-1' }, up);
  await call('EscouadeMobile', 'tunnelStatus', { space: 's-1' }, up);
  await call('EscouadeMobile', 'finishPairing', { space: 's-1', coreKey: 'Y29yZQ==' }, {});
  return lines.join('\n');
}

const leaks = (log: string) => SECRETS.filter((s) => log.includes(s) || log.includes(JSON.stringify(s).slice(1, -1)));

describe("the pairing's secrets and the logs (ESC-98)", () => {
  for (const platform of ['android', 'ios'] as const) {
    for (const debugBuild of [true, false]) {
      it(`Capacitor logs nothing of the bridge in a ${debugBuild ? 'debug' : 'release'} build under ${platform}`, async () => {
        const logging = capacitorLogs(config, platform, debugBuild);
        // Off: the bridge's native side (`Logger`, `CAPLog`) writes nothing either.
        expect(logging).toBe(false);
        const log = await pair(platform, logging);
        expect(leaks(log)).toEqual([]);
      });
    }
  }

  it('would see the QR code, the private key and the proxy secret if Capacitor logged (the test bites)', async () => {
    expect(capacitorLogs({ loggingBehavior: 'debug' }, 'android', true)).toBe(true);
    for (const platform of ['android', 'ios'] as const) expect(leaks(await pair(platform, true))).toEqual(SECRETS);
  });

  it("reads the configuration as Capacitor does: a platform's own behavior comes first", () => {
    expect(capacitorLogs({ loggingBehavior: 'none', android: { loggingBehavior: 'debug' } }, 'android', true)).toBe(true);
    expect(capacitorLogs({}, 'ios', true)).toBe(true);
    expect(capacitorLogs({}, 'ios', false)).toBe(false);
    expect(capacitorLogs({ loggingBehavior: 'production' }, 'ios', false)).toBe(true);
  });

  it("the plugin's native sides and its Rust crate write no log", () => {
    const sources = {
      kotlin: read('../../../mobile-plugin/android/src/main/java/dev/escouade/mobile/plugin/EscouadeMobilePlugin.kt'),
      swift: tree('../../../mobile-plugin/ios/Sources', '.swift'),
      rust: tree('../../../../crates/escouade-mobile/src', '.rs'),
      activity: read('../../android/app/src/main/java/dev/escouade/mobile/MainActivity.java'),
    };
    expect(sources.kotlin).not.toMatch(/\bLog\.[vdiwe]\(|\bprintln\(|\bTimber\./);
    expect(sources.activity).not.toMatch(/\bLog\.[vdiwe]\(|System\.out/);
    expect(sources.swift).not.toMatch(/\bprint\(|\bNSLog\(|\bos_log\(|\bLogger\(|CAPLog\.print/);
    expect(sources.rust).not.toMatch(/\b(e?println|e?print|dbg)!\(/);
    const cargo = read('../../../../crates/escouade-mobile/Cargo.toml');
    const deps = cargo.split(/^\[/m).filter((s) => /^(target\.[^\]]+\.)?dependencies\]/.test(s));
    // No logging crate (`log`, `tracing`, `android_logger`, `oslog`) among its dependencies.
    for (const d of deps) expect(d).not.toMatch(/^(log|tracing|android_logger|oslog|env_logger)\s*=/m);
  });
});

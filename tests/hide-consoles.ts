// Every process a test starts opens no console window under Windows (ESC-41): `windowsHide` is true unless the call says
// otherwise. The tests run while the user works (the squad lead's chains, the agents), and a console that opens takes
// their keyboard. Loaded by the Playwright config (each worker loads it), the e2e fixture and Vitest's setup; once.
//
// Node's own functions are wrapped, the ESM bindings synced (`syncBuiltinESMExports`), and the promisified forms of
// `exec` and `execFile` kept (they resolve with `{ stdout, stderr }`).

import childProcess from 'node:child_process';
import { syncBuiltinESMExports } from 'node:module';
import { promisify } from 'node:util';

const MARK = Symbol.for('escouade.hideConsoles');

/** Whether `program` is the app itself (`escouade.exe`), a window's program: `windowsHide` would hide the first window
 * it shows (Windows ignores the first `ShowWindow` of a process started hidden), the one it keeps out of sight itself. */
export function isTheApp(program: unknown): boolean {
  return typeof program === 'string' && /^escouade(\.exe)?$/i.test(program.split(/[\\/]/).pop() ?? '');
}

/** `args` of a call of `spawn`, `execFile`, `exec`… with `windowsHide: true` in its options, unless they say or it starts
 * the app itself. */
export function withHiddenWindows(args: unknown[]): unknown[] {
  if (isTheApp(args[0])) return args;
  const out = [...args];
  const at = out.findIndex((a, i) => i > 0 && a !== null && typeof a === 'object' && !Array.isArray(a));
  if (at > 0) {
    const options = out[at] as Record<string, unknown>;
    if (options.windowsHide === undefined) out[at] = { ...options, windowsHide: true };
    return out;
  }
  // No options: they go after the arguments' array, in place of an empty slot, before the callback.
  const place = Array.isArray(out[1]) ? 2 : 1;
  if (out[place] === undefined || out[place] === null) out[place] = { windowsHide: true };
  else out.splice(place, 0, { windowsHide: true });
  return out;
}

type Fn = ((...args: unknown[]) => unknown) & { [promisify.custom]?: (...args: unknown[]) => unknown };

function wrap(name: 'spawn' | 'spawnSync' | 'exec' | 'execSync' | 'execFile' | 'execFileSync' | 'fork') {
  const cp = childProcess as unknown as Record<string, Fn>;
  const original = cp[name];
  const wrapped: Fn = function (this: unknown, ...args: unknown[]) {
    return original.apply(this, withHiddenWindows(args));
  };
  const custom = original[promisify.custom];
  if (custom) wrapped[promisify.custom] = (...args: unknown[]) => custom(...withHiddenWindows(args));
  cp[name] = wrapped;
}

export function hideConsoles() {
  const cp = childProcess as unknown as Record<symbol, boolean>;
  if (process.platform !== 'win32' || cp[MARK]) return;
  cp[MARK] = true;
  for (const name of ['spawn', 'spawnSync', 'exec', 'execSync', 'execFile', 'execFileSync', 'fork'] as const) wrap(name);
  syncBuiltinESMExports();
}

hideConsoles();

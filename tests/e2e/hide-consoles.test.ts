// ESC-41: the tests' processes open no console, and the Playwright runs of the phone's app and of the store stay
// headless.

import childProcess, { execFile } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { promisify } from 'node:util';
import { describe, expect, it } from 'vitest';
import { isTheApp, withHiddenWindows } from '../hide-consoles';

const ROOT = path.resolve(__dirname, '..', '..');
const cb = () => {};

describe('withHiddenWindows', () => {
  it('hides the window of a process started without options', () => {
    expect(withHiddenWindows(['git'])).toEqual(['git', { windowsHide: true }]);
    expect(withHiddenWindows(['git', ['status']])).toEqual(['git', ['status'], { windowsHide: true }]);
    expect(withHiddenWindows(['git', ['status'], cb])).toEqual(['git', ['status'], { windowsHide: true }, cb]);
    expect(withHiddenWindows(['dir', cb])).toEqual(['dir', { windowsHide: true }, cb]);
    expect(withHiddenWindows(['git', ['status'], undefined, cb])).toEqual(['git', ['status'], { windowsHide: true }, cb]);
  });

  it('adds it to the options given, never against what they say', () => {
    expect(withHiddenWindows(['git', ['log'], { cwd: 'x' }, cb])).toEqual(['git', ['log'], { cwd: 'x', windowsHide: true }, cb]);
    expect(withHiddenWindows(['node', { stdio: 'inherit' }])).toEqual(['node', { stdio: 'inherit', windowsHide: true }]);
    expect(withHiddenWindows(['node', [], { windowsHide: false }])).toEqual(['node', [], { windowsHide: false }]);
  });

  it('leaves the app itself alone: it keeps its window out of sight on its own', () => {
    expect(isTheApp('C:\\a\\src-tauri\\target\\debug\\escouade.exe')).toBe(true);
    expect(isTheApp('/x/target/debug/escouade')).toBe(true);
    expect(isTheApp('C:\\a\\escouade-server.exe')).toBe(false);
    const args = ['C:\\t\\escouade.exe', [], { env: {} }];
    expect(withHiddenWindows(args)).toBe(args);
  });

  it.runIf(process.platform === 'win32')("wraps Node's own functions, their promisified forms kept", async () => {
    expect((childProcess as unknown as Record<symbol, boolean>)[Symbol.for('escouade.hideConsoles')]).toBe(true);
    const { stdout } = await promisify(execFile)(process.execPath, ['-e', 'process.stdout.write("ok")']);
    expect(stdout).toBe('ok');
  });

  it('is loaded by the Playwright config, the e2e fixture and Vitest', () => {
    const read = (f: string) => fs.readFileSync(path.join(ROOT, f), 'utf8');
    expect(read('playwright.config.ts')).toMatch(/import '\.\/tests\/hide-consoles'/);
    expect(read('tests/e2e/fixture.ts')).toMatch(/import '\.\.\/hide-consoles'/);
    expect(read('vitest.config.ts')).toContain('./tests/hide-consoles.ts');
  });
});

describe('the Playwright runs of the phone and the store', () => {
  for (const config of ['apps/mobile/e2e/playwright.config.ts', 'store/playwright.config.ts']) {
    it(`stay headless: ${config}`, () => {
      const text = fs.readFileSync(path.join(ROOT, config), 'utf8');
      expect(text).toMatch(/headless: true/);
      expect(text).not.toMatch(/headless: false|--headed/);
    });
  }
  for (const pkg of ['apps/mobile/package.json', 'store/package.json']) {
    it(`no script runs them headed: ${pkg}`, () => {
      expect(fs.readFileSync(path.join(ROOT, pkg), 'utf8')).not.toContain('--headed');
    });
  }
});

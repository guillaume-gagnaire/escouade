// What the phone's e2e do with the page (MO-1, MO-5): open it on spaces, take a capture of a screen of B.

import fs from 'node:fs';
import path from 'node:path';
import type { Page, TestInfo } from '@playwright/test';
import { ROOT, type TestSpace } from './harness';

export const sizeOf = (info: TestInfo) => (info.project.name.endsWith('360') ? '360' : '430');
export const targetOf = (info: TestInfo) => (info.project.name.startsWith('android') ? 48 : 44);

export interface GivenSpace {
  id: string;
  name: string;
  here?: boolean;
  url: string;
  token: string;
}

/** The page opened on `spaces` (as MO-4 paired them), in `theme`. */
export async function open(page: Page, spaces: GivenSpace[], theme: 'dark' | 'light' = 'dark') {
  await page.emulateMedia({ colorScheme: theme });
  await page.addInitScript((given) => ((window as unknown as { __ESCOUADE_SPACES__: unknown }).__ESCOUADE_SPACES__ = given), spaces);
  await page.goto('/');
}

/** « Travail », the space of a test. */
export const travail = (space: TestSpace): GivenSpace[] => [{ id: 'travail', name: 'Travail', url: space.url, token: space.token }];

/** With ESCOUADE_MOBILE_SHOTS=1, the screen in design/mobile-2-3/app/ (`<name>[-clair]-<size>.png`). */
export async function shot(page: Page, info: TestInfo, name: string) {
  if (!process.env.ESCOUADE_MOBILE_SHOTS) return;
  const theme = await page.evaluate(() => document.documentElement.dataset.theme);
  const dir = path.join(ROOT, 'design', 'mobile-2-3', 'app');
  fs.mkdirSync(dir, { recursive: true });
  // The fonts loaded, nothing moving.
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({
    path: path.join(dir, `${name}${theme === 'light' ? '-clair' : ''}-${sizeOf(info)}.png`),
    animations: 'disabled',
  });
}

export const tab = (page: Page, name: string | RegExp) => page.getByRole('tablist').getByRole('tab', { name });

/**
 * Each text of `scope` whose contrast with what is under it falls under 4.5:1 (WCAG AA): its colour and its backgrounds
 * resolved by a canvas (the tokens are oklch and color-mix), the translucent ones laid over each other.
 */
export function lowContrast(page: Page, scope: string) {
  return page.evaluate((sel) => {
    const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!;
    const rgba = (css: string): [number, number, number, number] => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = '#000';
      ctx.fillStyle = css;
      ctx.fillRect(0, 0, 1, 1);
      const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
      return [r, g, b, a / 255];
    };
    const over = (top: number[], under: number[]) => top.slice(0, 3).map((c, i) => c * top[3] + under[i] * (1 - top[3]));
    const lum = (c: number[]) =>
      c
        .map((v) => v / 255)
        .map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
        .reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
    const backOf = (e: Element) => {
      const layers: number[][] = [];
      for (let x: Element | null = e; x; x = x.parentElement) {
        const c = rgba(getComputedStyle(x).backgroundColor);
        if (c[3] > 0) layers.push(c);
        if (c[3] >= 1) break;
      }
      let under = rgba(getComputedStyle(document.body).backgroundColor).slice(0, 3);
      for (const l of layers.reverse()) under = over(l, under);
      return under;
    };
    const bad: string[] = [];
    for (const e of document.querySelectorAll(`${sel} *`)) {
      const own = [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim());
      if (!own || !(e as HTMLElement).offsetParent) continue;
      const fg = rgba(getComputedStyle(e).color);
      const bg = backOf(e);
      const [a, b] = [lum(over(fg, bg)) + 0.05, lum(bg) + 0.05];
      const ratio = Math.max(a, b) / Math.min(a, b);
      if (ratio < 4.5) bad.push(`${e.textContent!.trim().slice(0, 30)}: ${ratio.toFixed(2)}`);
    }
    return bad;
  }, scope);
}

/** The element that has the focus: its role, its accessible text and its space, enough to say where the keyboard is. */
export const focused = (page: Page) =>
  page.evaluate(() => {
    const e = document.activeElement as HTMLElement | null;
    return {
      role: e?.getAttribute('role') ?? e?.tagName.toLowerCase() ?? '',
      text: (e?.getAttribute('aria-label') ?? e?.textContent ?? '').trim(),
      space: e?.dataset.space ?? '',
    };
  });

/** Tab pressed until the focus is on `match` (30 presses at most). */
export async function tabTo(page: Page, match: (f: { role: string; text: string; space: string }) => boolean, key = 'Tab') {
  for (let i = 0; i < 30; i++) {
    if (match(await focused(page))) return;
    await page.keyboard.press(key);
  }
  throw new Error(`the keyboard never reached it; it is on ${JSON.stringify(await focused(page))}`);
}

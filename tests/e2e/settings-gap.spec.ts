// The room under the title of the settings (ESC-730): the first thing of every page — a group's title, an intro, an
// empty state, a list, a notice — sits at the same distance under the hairline of `.s-head`, Général's (20 px), given by
// the window (`.s-body`) and never added to a first group's own. Every entry of the bar is opened (Escouade's pages,
// « À propos », « Tous les projets », a project's pages and the plugins' ones), at 1440 × 900 and at 1024 × 728: on this
// computer with a project and an account, on this computer with nothing (the empty states), and on a server (its
// devices, its private network, its SSH keys).

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, test } from './fixture';

// « Clés SSH » reads a folder of the test's, empty, never this computer's ~/.ssh (its keys, its known hosts).
test.use({ appEnv: { ESCOUADE_SSH_DIR: fs.mkdtempSync(path.join(os.tmpdir(), 'esc730-ssh-')) } });

/** Général's room under the hairline: every page's. */
const GAP = 20;
/** With ESCOUADE_E2E_SHOTS=<folder>, each page is captured there, dark and light, at each size (the before and after). */
const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZES = [
  { width: 1440, height: 900 },
  { width: 1024, height: 728 },
];

/**
 * The distance between the bottom of `.s-head` and the top of the first thing shown in the page: the topmost element that
 * is drawn (a text of its own, a control, an image, or a border, a background, a shadow), with what it is. The topmost,
 * not the first in the document: a group's title is centred on the taller button beside it.
 */
function firstGap(dialog: Locator) {
  return dialog.evaluate((root) => {
    const head = root.querySelector('.s-head')!.getBoundingClientRect();
    const inner = root.querySelector('#settings-panel .inner')!;
    const shown = (el: Element) => {
      const r = el.getBoundingClientRect();
      const s = getComputedStyle(el);
      return r.width > 1 && r.height > 1 && s.visibility !== 'hidden' && Number(s.opacity) > 0 && s.clipPath !== 'inset(50%)';
    };
    const drawn = (el: Element) => {
      const s = getComputedStyle(el);
      if (['IMG', 'SVG', 'svg', 'INPUT', 'SELECT', 'TEXTAREA', 'BUTTON', 'CANVAS', 'VIDEO', 'HR'].includes(el.tagName)) return true;
      if ([...el.childNodes].some((n) => n.nodeType === Node.TEXT_NODE && n.textContent!.trim())) return true;
      if (s.borderTopStyle !== 'none' && parseFloat(s.borderTopWidth) > 0) return true;
      if (s.boxShadow !== 'none') return true;
      return s.backgroundColor !== 'rgba(0, 0, 0, 0)' && s.backgroundColor !== 'transparent';
    };
    // Hidden for the eyes (a live region, `.sr-only`): its descendants are not looked at.
    const walk = document.createTreeWalker(inner, NodeFilter.SHOW_ELEMENT, {
      acceptNode: (n) => (shown(n as Element) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT),
    });
    let best: { top: number; el: Element } | null = null;
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      const el = n as Element;
      if (!drawn(el)) continue;
      const top = el.getBoundingClientRect().top;
      if (!best || top < best.top) best = { top, el };
    }
    if (best) {
      const el = best.el;
      const what = `${el.tagName.toLowerCase()}${el.className && typeof el.className === 'string' ? `.${el.className.trim().split(/\s+/).join('.')}` : ''}`;
      return { gap: Math.round((best.top - head.bottom) * 10) / 10, what, text: el.textContent!.trim().slice(0, 40) };
    }
    return { gap: NaN, what: 'nothing', text: '' };
  });
}

/** Every entry of the bar, a project unfolded, opened in turn at both sizes: the pages whose first thing is not at GAP. */
async function measure(page: Page, dialog: Locator, tag: string) {
  const nav = dialog.getByRole('navigation');
  const project = nav.locator('button.s-i.project').first();
  // The project unfolded on its pages (a page of Escouade's folds it again: unfolded before each of its pages).
  const unfold = async () => {
    if ((await project.count()) && (await project.getAttribute('aria-expanded')) !== 'true') await project.click();
  };
  await unfold();
  // The entries named once: the bar is drawn again from page to page.
  const entries = await nav
    .locator('button.s-i:not([aria-expanded])')
    .evaluateAll((all) => all.map((b) => ({ sub: b.classList.contains('sub'), label: b.querySelector('.lbl')!.textContent!.trim() })));
  expect(entries.length).toBeGreaterThan(10);
  const off: string[] = [];
  const seen: string[] = [];
  for (const size of SIZES) {
    await page.setViewportSize(size);
    for (const { sub, label } of entries) {
      const name = `${sub ? '(projet) ' : ''}${label}`;
      if (sub) await unfold();
      const entry = nav.locator(sub ? 'button.s-i.sub' : 'button.s-i:not(.sub):not([aria-expanded])').filter({
        has: page.locator('.lbl', { hasText: new RegExp(`^${label.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`) }),
      });
      await entry.click();
      await expect(entry).toHaveAttribute('aria-current', 'page');
      // What a page loads (the servers, the keys, the devices) said: measured until two readings agree.
      let m = await firstGap(dialog);
      for (let tries = 0; tries < 10; tries++) {
        await page.waitForTimeout(300);
        await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
        const again = await firstGap(dialog);
        if (again.gap === m.gap && again.what === m.what) break;
        m = again;
      }
      seen.push(`${size.width} ${name}: ${m.gap} (${m.what})`);
      if (SHOTS) await shoot(page, `${tag}-${name}-${size.width}`);
      if (!(Math.abs(m.gap - GAP) <= 1)) off.push(`${size.width} ${name}: ${m.gap} px (${m.what} « ${m.text} »)`);
    }
  }
  console.log(seen.join('\n'));
  return off;
}

async function shoot(page: Page, name: string) {
  fs.mkdirSync(SHOTS!, { recursive: true });
  const file = name
    .toLowerCase()
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/[^a-z0-9-]+/g, '-');
  for (const theme of ['dark', 'light']) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(250);
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    await page.screenshot({ path: path.join(SHOTS!, `${file}${theme === 'light' ? '-clair' : ''}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => delete document.documentElement.dataset.theme);
}

async function openSettings(page: Page) {
  const dialog = page.getByRole('dialog', { name: /^(Réglages|Settings)$/ });
  if (!(await dialog.isVisible())) await page.getByRole('button', { name: /^(Réglages|Settings) \(/ }).click();
  await expect(dialog).toBeVisible();
  return dialog;
}

test('every page of the settings starts at the same room under the title, with a project and an account', async ({ app }) => {
  test.setTimeout(300_000);
  const { page } = app;
  await addProject(page, app.repo);
  expect(await measure(page, await openSettings(page), 'projet')).toEqual([]);
});

test.describe('with nothing yet', () => {
  test.use({ preStart: { run: () => ({ noAccounts: true }) } });

  test('every page of the settings starts at the same room under the title, empty', async ({ app }) => {
    test.setTimeout(300_000);
    expect(await measure(app.page, await openSettings(app.page), 'vide')).toEqual([]);
  });
});

test.describe('on a server', () => {
  test.use({ sshServer: true });

  test('every page of the space starts at the same room under the title: its devices, its network, its keys', async ({ app }) => {
    test.setTimeout(300_000);
    const { page } = app;
    // « Se connecter à un serveur », paired by « le lancer d'ici par SSH », then a project of the server.
    const settings = await openSettingsPage(page, 'Serveurs');
    await settings.getByTestId('servers-connect').click();
    const connect = page.getByRole('dialog', { name: 'Se connecter à un serveur' });
    await connect.getByRole('radio').first().click();
    await connect.getByRole('button', { name: /^Se connecter/ }).click();
    await expect(connect.getByText(/^Appairer ce poste à/)).toBeVisible({ timeout: 30_000 });
    await connect.getByTestId('pair-over-ssh').click();
    await expect(connect.getByRole('group', { name: 'Code d’appairage, 8 caractères' }).getByRole('textbox').last()).not.toHaveValue('', {
      timeout: 30_000,
    });
    await connect.getByRole('textbox', { name: 'Nom de l’espace' }).fill('Travail');
    await connect.getByRole('button', { name: /^Appairer/ }).click();
    await expect(page.getByTestId('title-machine')).toContainText('Travail', { timeout: 60_000 });
    await addProject(page, app.repo);
    const dialog = await openSettings(page);
    await expect(dialog.getByRole('navigation').getByRole('button', { name: /^Appareils/ })).toBeVisible({ timeout: 30_000 });
    expect(await measure(page, dialog, 'serveur')).toEqual([]);
  });
});

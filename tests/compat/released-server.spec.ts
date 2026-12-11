// Today's client against a published escouade-server (ESC-855, docs/REMOTE.md « Le protocole et ses versions »): the
// page of this commit (`dist-web`, the same code as the window on a server), served by the test's forward, on the API of
// a server downloaded from its GitHub release and checked (scripts/compat-server.mjs, tests/compat/servers.json). The
// server takes it by its protocol, whatever their versions: paired by a code, a project of the server's folders, an agent
// of the fake `claude` and its answer, a ticket on the Kanban, a terminal, the search (Ctrl K) whose spec a server of
// before ESC-845 does not serve, the pages of a ticket a server of before ESC-846 does not serve; nothing it does not
// serve is asked of it, and nothing fails in the page.
//
//   node scripts/compat-server.mjs <version> <folder>        (prints the binary's path)
//   npm run build:web
//   ESCOUADE_E2E_SERVER=<binary> ESCOUADE_E2E_PAGE=dist-web ESCOUADE_COMPAT_VERSION=<version> \
//     npx playwright test -c playwright.compat.config.ts

import fs from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { MIN_SERVER_PROTOCOL, PROTOCOL } from '../../src/lib/protocol';
import { expect, pair, PAGE, sentFrames, test } from '../browser/harness';

const VERSION = process.env.ESCOUADE_COMPAT_VERSION;

/** The commands today's server serves at a distance, as its shape freezes them (src-tauri/src/remoteapi/protocol-shape.txt). */
function servedToday(): string[] {
  const shape = fs.readFileSync(fileURLToPath(new URL('../../src-tauri/src/remoteapi/protocol-shape.txt', import.meta.url)), 'utf8');
  return [...shape.matchAll(/^command (\S+) \S+ served /gm)].map((m) => m[1]);
}

/** « Nouveau projet » of the page, on a folder of the server, with its first agent: its conversation shown. */
async function newProject(page: Page, repo: string) {
  const panel = page.locator('.work').getByRole('button', { name: /Ajouter un projet/ });
  await expect(panel.or(page.locator('.work:not(:empty):not(:has(.welcome))')).first()).toBeVisible({ timeout: 60_000 });
  await ((await panel.count()) ? panel.first() : page.getByRole('button', { name: /Ajouter un projet/ }).first()).click();
  const item = page.getByRole('menuitem', { name: /Ajouter un projet/ });
  const dialog = page.getByRole('dialog', { name: 'Nouveau projet' });
  await expect(item.or(dialog).first()).toBeVisible();
  if (await item.isVisible()) await item.click();
  await dialog.locator('input.path-in').fill(repo);
  await expect(dialog.getByText(/Dépôt git détecté · branche main · propre/)).toBeVisible();
  await dialog.getByRole('button', { name: /^Créer sans l.assistant$/ }).click();
  await expect(dialog).toBeHidden();
}

/** A message sent to the agent shown, as the user types it. */
async function send(page: Page, text: string) {
  const box = page.locator('main.conv').getByRole('textbox').last();
  await box.fill(text);
  await box.press('Enter');
}

/** What the terminals show, as their user reads them. */
const shown = (page: Page) =>
  page.evaluate(() => {
    const terms = (window as unknown as { __escouadeTerminals?: () => { text: string }[] }).__escouadeTerminals?.() ?? [];
    return terms.map((t) => t.text).join('\n');
  });

test('today’s page on a published server of its protocol: paired, a project, an agent and its answer, a ticket, a terminal, the search', async ({
  page,
  space,
}) => {
  test.setTimeout(300_000);
  expect(PAGE, 'ESCOUADE_E2E_PAGE: today’s page, never the server’s own').toBeTruthy();
  const welcome = space.welcome;
  if (VERSION) expect(welcome.version).toBe(VERSION);
  // A server this client speaks to: its protocol in this client's range.
  expect(welcome.protocol).toBeGreaterThanOrEqual(MIN_SERVER_PROTOCOL);
  expect(welcome.minProtocol).toBeLessThanOrEqual(PROTOCOL);
  const served: string[] = welcome.served;
  expect(Array.isArray(served) && served.includes('subscribe')).toBe(true);
  // What today's client must do without on this server (to a computer's device): said in the report.
  const missing = servedToday().filter((c) => !served.includes(c));
  test.info().annotations.push({ type: 'not served by ' + welcome.version, description: missing.join(', ') || 'nothing' });
  console.log(`escouade-server ${welcome.version} (protocol ${welcome.protocol}) does not serve: ${missing.join(', ') || 'nothing'}`);
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  // The server's answers the page reads: a call it does not know or does not serve would come back with its code.
  const refusedCalls: string[] = [];
  page.on('websocket', (ws) =>
    ws.on('framereceived', ({ payload }) => {
      if (typeof payload !== 'string' || !payload.includes('"reply"')) return;
      const m = JSON.parse(payload);
      if (m.t === 'reply' && ['unknown-command', 'not-served-yet', 'desk-only'].includes(m.code))
        refusedCalls.push(`${m.code}: ${m.error}`);
    }),
  );

  // Paired by a code, as the user does it: then the page's own interface, today's.
  await pair(page, space);
  await expect(page.getByTestId('connection-band')).toBeHidden();

  // A project of the server's folders, and its first agent of the fake `claude`: its answer.
  const repo = space.repo('demo-api');
  await newProject(page, repo);
  await send(page, 'Bonjour depuis le navigateur');
  const conv = page.locator('main.conv');
  await expect(conv).toContainText('Bonjour, tu as dit : Bonjour depuis le navigateur', { timeout: 60_000 });

  // The search: its conversations found; the spec, which a server of before ESC-845 does not serve, answered here.
  await page.getByRole('button', { name: /^Rechercher dans les conversations, la spec et les décisions/ }).click();
  const palette = page.getByRole('dialog', { name: 'Rechercher dans les conversations, la spec et les décisions' });
  await expect(palette).toBeVisible();
  await page.keyboard.type('Bonjour depuis');
  await expect(palette.getByRole('status')).toContainText(/résultat/, { timeout: 30_000 });
  await page.keyboard.press('Escape');
  await expect(palette).toBeHidden();

  // A ticket on the Kanban, as the user writes it.
  await page.getByRole('button', { name: /^Kanban/ }).click();
  await page.getByRole('button', { name: 'Nouveau ticket' }).click();
  await page.getByRole('textbox', { name: 'Titre du ticket' }).fill('Un ticket du client d’aujourd’hui');
  await page.getByRole('button', { name: 'Ajouter', exact: true }).click();
  await expect(page.locator('main.board').getByText('DEM-1', { exact: true }).first()).toBeVisible({ timeout: 30_000 });
  await expect(page.locator('main.board')).toContainText('Un ticket du client d’aujourd’hui');

  // A terminal of the server: a command typed there runs there.
  await page.getByRole('button', { name: 'Nouveau terminal' }).click();
  await page.getByRole('menuitem', { name: /bash/i }).first().click();
  const term = page.locator('.xterm').first();
  await expect(term).toBeVisible();
  await expect.poll(async () => (await shown(page)).trim().length, { timeout: 30_000 }).toBeGreaterThan(0);
  await term.click();
  await page.keyboard.type('echo compat-$((6*7))');
  await page.keyboard.press('Enter');
  await expect.poll(() => shown(page), { timeout: 30_000 }).toContain('compat-42');

  // Nothing the server does not serve was asked of it: hidden, or answered here.
  const asked = (await sentFrames(page)).filter((f) => f.t === 'call').map((f) => String(f.cmd));
  expect(asked.length).toBeGreaterThan(0);
  expect([...new Set(asked.filter((c) => !served.includes(c)))]).toEqual([]);
  // Nor refused there, nor broken in the page.
  expect(refusedCalls).toEqual([]);
  expect(errors).toEqual([]);
});

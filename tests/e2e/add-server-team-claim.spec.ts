// « Prendre le serveur » of a new team server (MT-2, ESC-861, docs/TEAM-MULTI.md § 5) in the real app: Réglages ›
// Serveurs › « Ajouter un serveur », the address of a fake team server of the test (in http on this computer's loopback,
// which development allows) that says `claimable`; the claim screen of an execution server, for a team server; the line
// of its log pasted, « Prendre le serveur », taken: this computer its owner, no space to open. At both sizes
// (ESCOUADE_E2E_VIEWPORT=1024x728). Fictitious code only.
//
// With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light, at the window's size.

import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

async function shot(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const theme of ['dark', 'light']) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(150);
    await page.screenshot({ path: path.join(SHOTS, `${name}${theme === 'light' ? '-clair' : ''}${SIZE}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => delete document.documentElement.dataset.theme);
}

/** CBOR, as much as the answer of a claim needs: a map of text keys to byte strings. */
function cborMap(entries: [string, Buffer][]): Buffer {
  const head = (major: number, n: number): Buffer => (n < 24 ? Buffer.from([(major << 5) | n]) : Buffer.from([(major << 5) | 24, n]));
  const parts: Buffer[] = [head(5, entries.length)];
  for (const [k, v] of entries) parts.push(head(3, Buffer.byteLength(k)), Buffer.from(k), head(2, v.length), v);
  return Buffer.concat(parts);
}

/** A fake new team server: `/.well-known/escouade` says `claimable`, `POST /v2/claim` takes the claim code it is
 * given (its bodies kept), once; then it is taken. */
async function fakeTeam(): Promise<{ address: string; bodies: Buffer[]; close: () => void }> {
  const bodies: Buffer[] = [];
  let taken = false;
  const server = http.createServer((req, res) => {
    if (req.url === '/.well-known/escouade') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ escouade: 'team', protocol: 2, minProtocol: 2, claimable: !taken, features: ['claim', 'server'] }));
      return;
    }
    if (req.method === 'POST' && req.url === '/v2/claim') {
      const chunks: Buffer[] = [];
      req.on('data', (c) => chunks.push(c));
      req.on('end', () => {
        bodies.push(Buffer.concat(chunks));
        taken = true;
        res.writeHead(200, { 'Content-Type': 'application/cbor' });
        res.end(
          cborMap([
            ['account', Buffer.alloc(16, 1)],
            ['device', Buffer.alloc(16, 2)],
            ['server', Buffer.alloc(16, 3)],
          ]),
        );
      });
      return;
    }
    res.writeHead(404, { 'Content-Type': 'text/plain' });
    res.end('not found');
  });
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address() as AddressInfo;
  return { address: `http://127.0.0.1:${port}`, bodies, close: () => server.close() };
}

test('« Prendre le serveur » of a new team server: the line of its log, taken, this computer its owner', async ({ app }) => {
  test.setTimeout(180_000);
  const { page } = app;
  const team = await fakeTeam();
  try {
    const settings = await openSettingsPage(page, 'Serveurs');
    await settings.getByTestId('servers-connect').click();
    const add = page.getByTestId('add-server');
    await add.getByRole('textbox', { name: 'Adresse du serveur' }).fill(team.address);
    await add.getByTestId('add-server-submit').click();
    const kind = add.getByTestId('add-server-kind');
    await expect(kind).toHaveAttribute('data-kind', 'team', { timeout: 30_000 });
    await expect(kind).toContainText('neuf, sans propriétaire');
    // The claim, not today's ways: the line of its log, or this computer inscribed (its claim key masked).
    await expect(add.getByTestId('claim-code')).toBeVisible();
    await expect(add.getByTestId('add-server-create')).toHaveCount(0);
    await expect(add.getByTestId('claim-owner-line')).toContainText('ESCOUADE_OWNER=escouade-owner:ed25519:');
    await expect(add.getByTestId('claim-key-line')).toContainText('ESCOUADE_CLAIM_KEY=••••');
    await shot(page, 'equipe-prise');
    // Nothing sent before the gesture.
    expect(team.bodies).toHaveLength(0);

    await add.getByRole('textbox', { name: 'Ligne du code de prise' }).fill('Code de prise : H4NQ-7X2K-PM');
    await add.getByTestId('claim-code-go').click();
    const done = add.getByTestId('claim-done');
    await expect(done).toBeVisible({ timeout: 30_000 });
    await expect(done).toHaveAttribute('data-kind', 'team');
    await expect(done).toContainText('Le serveur est à toi');
    await expect(done).toContainText('Ce poste en est le propriétaire');
    await expect(add.getByTestId('claim-open')).toHaveCount(0);
    await shot(page, 'equipe-prise-faite');
    // The code went, read from the line, once; with this computer's key for the account there.
    expect(team.bodies).toHaveLength(1);
    expect(team.bodies[0].includes(Buffer.from('H4NQ7X2KPM'))).toBe(true);
    expect(team.bodies[0].includes(Buffer.from('public_key'))).toBe(true);

    // Recognized again: taken, today's ways.
    await add.getByRole('button', { name: 'Modifier' }).click();
    await add.getByRole('textbox', { name: 'Adresse du serveur' }).fill(team.address);
    await add.getByTestId('add-server-submit').click();
    await expect(add.getByTestId('add-server-create')).toBeVisible({ timeout: 30_000 });
    await expect(add.getByTestId('claim-code')).toHaveCount(0);
  } finally {
    team.close();
  }
});

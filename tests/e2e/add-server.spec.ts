// « Ajouter un serveur » (EX-1, ESC-873, docs/TEAM-MULTI.md § 4, design/team-multi `ajouter`, `reconnu`, `erreur`): the
// planche in the real app. Réglages › Serveurs › « Ajouter un serveur », one field; the address of a team server, of an
// execution server, of a web server that is not Escouade (fake ones of the test, in http on this computer's loopback,
// which development allows), each recognized by the core alone; a form of SSH refused. At both sizes
// (ESCOUADE_E2E_VIEWPORT=1024x728).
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

/** A fake server on the loopback (a port the system gives): what `/.well-known/escouade` answers, and the heads it saw. */
async function fake(
  wellKnown: object | null,
  sendsTo?: string,
): Promise<{ address: string; heads: http.IncomingHttpHeaders[]; close: () => void }> {
  const heads: http.IncomingHttpHeaders[] = [];
  const server = http.createServer((req, res) => {
    heads.push(req.headers);
    if (sendsTo) {
      res.writeHead(302, { Location: sendsTo });
      res.end();
      return;
    }
    if (wellKnown && req.url === '/.well-known/escouade') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify(wellKnown));
      return;
    }
    if (req.url === '/') {
      res.writeHead(200, { 'Content-Type': 'text/html' });
      res.end('<html><body>Intranet</body></html>');
      return;
    }
    res.writeHead(404, { 'Content-Type': 'text/plain' });
    res.end('not found');
  });
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address() as AddressInfo;
  return { address: `http://127.0.0.1:${port}`, heads, close: () => server.close() };
}

test('« Ajouter un serveur »: one field, the kind recognized alone, a form of SSH refused, what is not Escouade said', async ({ app }) => {
  test.setTimeout(180_000);
  const { page } = app;
  // A team server of the protocol this build speaks (2, since the teams of ESC-862), and one of before, of protocol 1.
  const team = await fake({ escouade: 'team', protocol: 2, minProtocol: 2, claimable: false, tls: 'public' });
  const before = await fake({ escouade: 'team', protocol: 1, minProtocol: 1, claimable: false, tls: 'public' });
  const run = await fake({ escouade: 'run', protocol: 2, minProtocol: 1, claimable: true });
  // An execution server taken already (EX-2, ESC-874): no claim offered, a pairing code to ask its owner.
  const taken = await fake({ escouade: 'run', protocol: 2, minProtocol: 1, claimable: false });
  const other = await fake(null);
  // An address that sends elsewhere (ESC-909): said, not followed.
  const elsewhere = await fake({ escouade: 'team', protocol: 2, minProtocol: 2, claimable: false, tls: 'public' });
  const sends = await fake(null, `${elsewhere.address}/accueil?x=1`);
  try {
    const settings = await openSettingsPage(page, 'Serveurs');
    await settings.getByTestId('servers-connect').click();
    const add = page.getByTestId('add-server');
    const field = add.getByRole('textbox', { name: 'Adresse du serveur' });
    // One field, never the kind asked, no host of ~/.ssh/config.
    await expect(page.getByRole('heading', { name: 'Ajouter un serveur' })).toBeVisible();
    await expect(add.getByRole('textbox')).toHaveCount(1);
    await expect(add.getByRole('radio')).toHaveCount(0);
    await expect(add).toContainText('Rien de secret ne part avant que la sorte soit connue.');
    await expect(field).toBeFocused();
    await field.fill('team.acme.fr');
    await shot(page, 'ajouter');

    // A form of SSH: refused, with the words of § 4.4.
    await field.fill('moi@machine');
    await add.getByTestId('add-server-submit').click();
    await expect(add.getByRole('alert')).toContainText(
      'Escouade se connecte aux serveurs par leur adresse https. Donne l’adresse web du serveur.',
    );

    // A team server of before the teams (protocol 1, ESC-862): refused, its administrator to install it again.
    await field.fill(before.address);
    await add.getByTestId('add-server-submit').click();
    const refused = add.getByTestId('add-server-problem');
    await expect(refused).toHaveAttribute('data-kind', 'teamBefore', { timeout: 30_000 });
    await expect(refused).toContainText('Ce serveur d’équipe est d’une version d’avant (protocole 1).');
    await expect(refused).toContainText('Son administrateur doit le réinstaller.');
    await expect(add.getByTestId('add-server-kind')).toHaveCount(0);
    await shot(page, 'equipe-d-avant');

    // A team server: « Reconnu », and today's ways.
    await field.fill(team.address);
    await add.getByTestId('add-server-submit').click();
    const kind = add.getByTestId('add-server-kind');
    await expect(kind).toHaveAttribute('data-kind', 'team', { timeout: 30_000 });
    await expect(kind).toContainText('Serveur d’équipe');
    await expect(kind).toContainText('Reconnu');
    await expect(add.getByTestId('add-server-join')).toBeVisible();
    await expect(add.getByTestId('add-server-create')).toBeVisible();
    await shot(page, 'reconnu');
    // The probe carried nothing secret.
    for (const h of team.heads) {
      expect(h.authorization).toBeUndefined();
      expect(h.cookie).toBeUndefined();
    }

    // « Modifier », then an execution server.
    await add.getByRole('button', { name: 'Modifier' }).click();
    await field.fill(run.address);
    await add.getByTestId('add-server-submit').click();
    await expect(kind).toHaveAttribute('data-kind', 'run', { timeout: 30_000 });
    await expect(kind).toContainText('Serveur d’exécution');
    await expect(kind).toContainText('neuf, sans propriétaire');
    // New and without an owner (EX-2, ESC-874): the claim, by the line of its log or by this computer inscribed.
    await expect(add.getByTestId('claim-code')).toBeVisible();
    await expect(add.getByRole('textbox', { name: 'Ligne du code de prise' })).toBeVisible();
    await expect(add.getByTestId('claim-code-go')).toBeDisabled();
    await expect(add.getByTestId('claim-inscribe')).toBeVisible();
    await expect(add.getByTestId('claim-owner-line')).toContainText('ESCOUADE_OWNER=escouade-owner:ed25519:');
    await expect(add.getByTestId('add-server-run-next')).toHaveCount(0);
    await shot(page, 'execution');
    // Nothing was claimed: no code, no key, no token sent to it.
    for (const h of run.heads) {
      expect(h.authorization).toBeUndefined();
      expect(h.cookie).toBeUndefined();
    }

    // Taken already: said so, no claim offered.
    await add.getByRole('button', { name: 'Modifier' }).click();
    await field.fill(taken.address);
    await add.getByTestId('add-server-submit').click();
    await expect(add.getByTestId('add-server-run-next')).toBeVisible({ timeout: 30_000 });
    await expect(add.getByTestId('add-server-run-next')).toContainText('Ce serveur a déjà un propriétaire');
    await expect(add.getByTestId('claim-code')).toHaveCount(0);
    await expect(add.getByTestId('claim-inscribe')).toHaveCount(0);

    // A web server that is not Escouade: said, with what was tried.
    await add.getByRole('button', { name: 'Modifier' }).click();
    await field.fill(other.address);
    await add.getByTestId('add-server-submit').click();
    const problem = add.getByRole('alert');
    await expect(problem).toContainText('répond, mais ce n’est pas un serveur Escouade.', { timeout: 30_000 });
    await expect(problem).toContainText('Rien n’a été envoyé : ni code, ni clé.');
    const tried = add.getByTestId('add-server-tried');
    await expect(tried).toContainText('Le nom se résout, la machine répond');
    await expect(tried).toContainText('Aucune réponse /.well-known/escouade');
    await expect(tried).toContainText('404');
    await expect(tried).toContainText('Ni un serveur d’équipe d’avant, ni un escouade-server');
    await shot(page, 'erreur');

    // An address that sends elsewhere: said, with where; nothing asked there.
    await field.fill(sends.address);
    await add.getByTestId('add-server-submit').click();
    const redirected = add.getByTestId('add-server-problem');
    await expect(redirected).toHaveAttribute('data-kind', 'redirect', { timeout: 30_000 });
    await expect(redirected).toContainText('renvoie vers une autre adresse. Escouade ne suit pas les redirections d’un serveur.');
    await expect(redirected).toContainText(`Il renvoie vers ${elsewhere.address}/accueil`);
    await expect(redirected).not.toContainText('x=1');
    expect(elsewhere.heads).toHaveLength(0);
    await shot(page, 'redirige');

    // Back to the tab by its crumb: nothing was kept, so its empty state (ESC-866).
    await page.getByTestId('add-server-back').click();
    await expect(page.getByTestId('servers-empty')).toBeVisible();
  } finally {
    team.close();
    before.close();
    run.close();
    taken.close();
    other.close();
    sends.close();
    elsewhere.close();
  }
});

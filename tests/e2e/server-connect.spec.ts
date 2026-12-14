// A server reached by its address (ESC-537, EX-6, docs/SERVER-UX.md § 2 and 3): the desktop app reaches an
// `escouade-server` (its debug build) on the loopback, by its address `http://127.0.0.1:<port>`, through a relay of the
// test's that a cut closes. From this computer: « Ajouter un serveur » refuses a form of SSH (EX-1); the server paired
// by a code of `escouade-server pair`; then on the server: a project, an agent of the fake `claude` and its reply, the
// machine said; the network cut and back (sending paused meanwhile); the token revoked on the server, taken again by
// « Ajouter un serveur » with this computer's key inscribed; the way back to this computer. A server known by SSH before EX-6 is read and says to add it
// again by its https address. At both sizes (ESCOUADE_E2E_VIEWPORT=1024x728).
//
// With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light, at the window's size.

import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, send, test } from './fixture';
import { knownOverHttps, serverCommand, startBareServer } from './server';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

/** The screen captured, dark then light (when asked). */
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

test.describe('a server reached by its address', () => {
  test.use({ runServer: true });

  test('pairing, an agent, a cut and back, a revoked token paired again, back on this computer', async ({ app }) => {
    test.setTimeout(300_000);
    const run = app.run!;
    const { page } = app;
    // On this computer, nothing of a server yet: the title bar says no machine.
    await expect(page.getByTestId('title-machine')).toHaveCount(0);

    // Réglages › Serveurs › « Ajouter un serveur » (EX-1, ESC-873): one field, a form of SSH refused before anything
    // leaves.
    const settings = await openSettingsPage(page, 'Serveurs');
    await expect(settings.getByText(/^Aucun serveur/)).toBeVisible();
    await shot(page, 'serveurs-vide');
    await settings.getByTestId('servers-connect').click();
    const add = page.getByTestId('add-server');
    await expect(add.getByRole('textbox', { name: 'Adresse du serveur' })).toBeVisible();
    await expect(add.getByRole('radio')).toHaveCount(0);
    await add.getByRole('textbox', { name: 'Adresse du serveur' }).fill('escouade@escouade.test.internal');
    await add.getByTestId('add-server-submit').click();
    await expect(add.getByRole('alert')).toContainText(
      'Escouade se connecte aux serveurs par leur adresse https. Donne l’adresse web du serveur.',
    );
    await page.keyboard.press('Escape');

    // Paired by its address, with a code of `escouade-server pair`.
    await knownOverHttps(page, run, 'Travail');

    // The window on the server: the machine said in the title bar, the rail, the status bar.
    await expect(page.getByTestId('title-machine')).toContainText('Travail', { timeout: 60_000 });
    // The machine, the button of the switcher (direction A, ESC-732), where this computer is a lane.
    await expect(page.getByTestId('title-machine')).toHaveAttribute('aria-haspopup', 'dialog');
    await page.getByTestId('title-machine').click();
    await expect(page.getByRole('option', { name: /^Ce poste,/ })).toBeVisible();
    await page.keyboard.press('Escape');
    // Known by its address alone: nothing of SSH kept, no token in a file of settings.
    const servers = fs.readFileSync(path.join(app.data, 'servers.json'), 'utf8');
    expect(servers).toContain('Travail');
    expect(servers).toContain(run.url);
    expect(servers).not.toMatch(/"dest"|"remotePort"|"socket"/);
    for (const file of ['settings.json', 'servers.json']) {
      expect(fs.readFileSync(path.join(app.data, file), 'utf8')).not.toMatch(/"token"/);
    }

    // A project and an agent, on the server.
    await addProject(page, app.repo);
    // The status bar and the rail, once a project is there: the connection and its space.
    await expect(page.getByTestId('status-tunnel')).toContainText(`Travail · ${run.url}`, { timeout: 30_000 });
    await expect(page.getByTestId('title-machine')).toContainText('Travail');
    await expect(page.getByTestId('rail-space')).toHaveCount(0);
    await expect(page.getByTestId('side-machine')).toHaveText('Travail :');
    await send(page, 'Bonjour');
    await expect(page.getByText('Bonjour, tu as dit : Bonjour')).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => fs.readFileSync(path.join(run.server.data, 'state.json'), 'utf8'), { timeout: 20_000 }).toContain('demo-api');
    const own = path.join(app.data, 'state.json');
    expect(fs.existsSync(own) ? fs.readFileSync(own, 'utf8') : '').not.toContain('demo-api');
    await expect(page.getByTestId('status-tunnel')).toContainText(/\d+ ms/, { timeout: 20_000 });
    await shot(page, 'serveur');

    // The network cut a while: the band names the space, sending is paused, the draft kept.
    run.cut();
    const band = page.getByTestId('connection-band');
    await expect(band).toContainText('Connexion à Travail perdue à', { timeout: 30_000 });
    await expect(band).toContainText('Les agents continuent sur le serveur');
    await expect(page.getByTestId('title-machine')).toContainText('reconnexion');
    await expect(page.getByTestId('status-tunnel')).toContainText('reconnexion');
    const composer = page.getByPlaceholder('Envoi en pause jusqu’à la reconnexion. Ton brouillon est gardé.');
    await expect(composer).toBeVisible();
    await composer.fill('Encore');
    await expect(page.getByRole('button', { name: /^Envoyer/ })).toBeDisabled();
    await shot(page, 'coupure');
    // Back: the screen caught up, the draft still there, and it goes.
    await run.restore();
    await expect(band).toBeHidden({ timeout: 60_000 });
    await expect(page.getByText('Reconnecté à Travail')).toBeVisible();
    await expect(
      page
        .getByRole('textbox', { name: /Écris|agent/ })
        .or(page.locator('textarea'))
        .first(),
    ).toHaveValue('Encore');
    await page.getByRole('button', { name: /^Envoyer/ }).click();
    await expect(page.getByText('Bonjour, tu as dit : Encore')).toBeVisible({ timeout: 30_000 });

    // The token revoked on the server (`escouade-server devices revoke`): the whole space says so, from where and when.
    const listed = serverCommand(run.program, ['devices', '--data-dir', run.server.data], run.env);
    const id = listed.trim().split('\n').at(-1)!.split(/\s+/)[0];
    serverCommand(run.program, ['devices', 'revoke', id, '--data-dir', run.server.data], run.env);
    const screen = page.getByTestId('server-screen');
    await expect(screen).toContainText('Ce poste n’est plus appairé à Travail', { timeout: 60_000 });
    await expect(screen).toContainText('depuis le serveur');
    await expect(screen.getByRole('button', { name: 'Appairer de nouveau' })).toBeVisible();
    await shot(page, 'jeton');

    // Back on this computer: its own space, nothing of the server's.
    await screen.getByRole('button', { name: 'Aller sur Ce poste' }).click();
    await expect(page.getByTestId('title-machine')).toContainText('Ce poste', { timeout: 30_000 });
    await expect(page.getByTestId('status-tunnel')).toHaveCount(0);
    await page.getByTestId('title-machine').click();
    await expect(page.getByRole('option', { name: /^Travail,/ })).toBeVisible();
    await page.keyboard.press('Escape');
    // Réglages › Serveurs: the server known, its state said.
    const again = await openSettingsPage(page, 'Serveurs');
    const row = again.getByTestId('server-row');
    await expect(row).toContainText('Travail');
    await expect(row).toContainText('Accès révoqué', { timeout: 15_000 });
    await shot(page, 'etats');

    // A server taken stays taken, its last device gone: this computer's key inscribed (`ESCOUADE_OWNER`), then the server
    // started again, at the same address.
    const lines = (await page.evaluate(() => (window as any).__TAURI_INTERNALS__.invoke('servers_claim_lines', {}))) as { owner: string };
    await run.server.stop();
    const server = await startBareServer(run.program, run.server.data, { ...run.env, ESCOUADE_OWNER: lines.owner }, run.server.port);
    try {
      // « Appairer de nouveau »: « Ajouter un serveur » on its address, which waits for this computer.
      await row.getByRole('button', { name: 'Appairer de nouveau' }).click();
      const readd = page.getByTestId('add-server');
      await expect(readd.getByRole('textbox', { name: 'Adresse du serveur' })).toHaveValue(run.url);
      await readd.getByTestId('add-server-submit').click();
      await expect(readd.getByTestId('claim-waits')).toContainText('Ce serveur t’attend', { timeout: 30_000 });
      await readd.getByTestId('claim-go').click();
      await expect(readd.getByTestId('claim-done')).toBeVisible({ timeout: 60_000 });
      await shot(page, 'connexion');
      await readd.getByTestId('claim-open').click();
      // The space opens again on the server, by this computer's key now.
      await expect(page.getByTestId('title-machine')).not.toContainText('Ce poste', { timeout: 60_000 });
      await expect(page.getByTestId('server-screen')).toHaveCount(0);
    } finally {
      await server.stop();
    }
  });
});

// EX-6: a server known by SSH (before EX-6) is read with the rest of the state, never reached, and says to add it again
// by its https address, with « Ajouter un serveur » at a click.
test.describe('a server known by SSH before', () => {
  test.use({
    preStart: {
      run: (root: string) => {
        fs.writeFileSync(
          path.join(root, 'data', 'servers.json'),
          JSON.stringify({
            servers: [
              {
                id: 'old',
                name: 'Travail',
                dest: { target: 'acme-escouade' },
                host: 'escouade.acme.internal',
                remotePort: 46480,
                device: 'Poste',
                addedAt: 1,
                problem: { kind: 'unreachable', output: 'ssh: connect to host', command: '' },
              },
            ],
            active: 'old',
          }),
        );
      },
    },
  });

  test('is read, says to add it again by its https address, and opens « Ajouter un serveur »', async ({ app }) => {
    test.setTimeout(180_000);
    const { page } = app;
    const screen = page.getByTestId('server-screen');
    await expect(screen.getByTestId('server-add-again')).toContainText(
      'Ce serveur était joint par SSH, qui n’est plus pris en charge. Rajoute-le par son adresse https.',
      { timeout: 60_000 },
    );
    await shot(page, 'ssh-a-rajouter');
    await screen.getByTestId('server-add-again-open').click();
    await expect(page.getByTestId('add-server').getByRole('textbox', { name: 'Adresse du serveur' })).toBeVisible({ timeout: 30_000 });
    // Réglages › Serveurs: the server, its state said.
    await page.keyboard.press('Escape');
    const settings = await openSettingsPage(page, 'Serveurs');
    const row = settings.getByTestId('server-row');
    await expect(row).toContainText('Travail');
    await expect(row).toContainText('À rajouter');
  });
});

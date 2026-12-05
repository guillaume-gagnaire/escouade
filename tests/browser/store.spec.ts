// A plugin of the store installed from the browser's page (BC-4, docs/REMOTE.md « Le client navigateur, BC-4 »), in
// Chromium and Firefox, against the fake store of the tests (tests/fixtures/store/fake-store.mjs, its key made for the
// run, trusted by the server's debug build through ESCOUADE_STORE_TEST_KEY): its seal checked by the server's core, the
// plugin in the server's data folder.

import fs from 'node:fs';
import path from 'node:path';
import { startFakeStore } from '../fixtures/store/fake-store.mjs';
import { expect, pair, test as base, type SpaceOptions } from './harness';

const test = base.extend<{ store: { url: string; key: string; close: () => Promise<void> } }>({
  store: async ({}, use) => {
    const store = await startFakeStore(0);
    await use(store);
    await store.close();
  },
  spaceOptions: async ({ store }, use) => {
    const options: SpaceOptions = {
      env: { ESCOUADE_STORE_URL: store.url, ESCOUADE_STORE_MIRROR_URL: `${store.url}/mirror`, ESCOUADE_STORE_TEST_KEY: store.key },
    };
    await use(options);
  },
});

test('a verified plugin of the store installed from the page, its seal checked by the server', async ({ page, space }) => {
  // The rail shows the tile Plugins once there is a project.
  await space.project('demo-api');
  await pair(page, space);
  await page.getByRole('button', { name: 'Plugins', exact: true }).click();
  await page
    .locator('.plugins-side')
    .getByRole('button', { name: /^Store/ })
    .click();
  const work = page.locator('.plugins-work');
  await expect(work.locator('.sub')).toContainText('catalogue lu à', { timeout: 30_000 });
  await page.getByRole('searchbox', { name: 'Chercher dans le store' }).fill('regles equipe');
  const rules = work.locator('.rowp', { hasText: "Règles de l'équipe" }).first();
  await rules.getByRole('button', { name: 'Installer' }).click();
  const dialog = page.getByRole('dialog', { name: "Installer Règles de l'équipe ?" });
  await expect(dialog).toContainText('Vérifié par Escouade');
  await expect(dialog).toContainText('vérifiée ici, par l’app');
  await expect(dialog).toContainText('archive reçue identique');
  await dialog.getByRole('button', { name: 'Installer', exact: true }).click();
  await expect(dialog).toBeHidden({ timeout: 30_000 });
  await expect(page.locator('.phead')).toContainText('Vérifié par Escouade');
  // Installed on the server: in its data folder, never on this machine.
  await expect
    .poll(() => {
      const dir = path.join(space.data, 'plugins');
      return fs.existsSync(dir) ? fs.readdirSync(dir) : [];
    })
    .toContain('dev.exemple.team-rules');
});

// Réglages de l'espace › Clés SSH on an `escouade-server` (ESC-4): the window on the server, a key generated there (its
// public key shown, to copy, with where to paste it; never its private key), a host of a fake forge read and accepted by
// its fingerprint, a host of the config written by the form, then « Tester »: refused until its public key is in the
// forge's deploy keys, connected after. `ssh` and `ssh-keyscan` are the fakes of tests/fixtures/fake-ssh-tools.mjs
// (ESCOUADE_SSHKEYS_FAKE, run by the server); the keys go in a folder of the test's (ESCOUADE_SSH_DIR), never this
// computer's ~/.ssh. The journal of the server's data says each gesture, without a key. At both sizes
// (ESCOUADE_E2E_VIEWPORT=1028x779).

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, openSettingsPage, test } from './fixture';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const FAKE = path.join(ROOT, 'tests', 'fixtures', 'fake-ssh-tools.mjs');
const FINGERPRINT = 'SHA256:nYYHBYcjcJKfqdcEAYirg2wa+915b23XjHNeQ+YCsRQ';

const home = fs.mkdtempSync(path.join(os.tmpdir(), 'esc4-'));
const sshDir = path.join(home, '.ssh');
// The deploy keys of the fake forge: empty until the test pastes the public key there.
const authorized = path.join(home, 'forge-deploy-keys');

test.use({
  server: true,
  appEnv: {
    ESCOUADE_SSH_DIR: sshDir,
    ESCOUADE_SSHKEYS_FAKE: FAKE,
    ESCOUADE_SSHKEYS_NODE: process.execPath,
    FAKE_SSH_AUTHORIZED: authorized,
  },
});

test('manages the server’s SSH keys without a terminal: generate, copy the public key, add a host, test', async ({ app }) => {
  test.setTimeout(180_000);
  const server = app.server!;
  const { page } = app;
  await expect.poll(() => server.log(), { timeout: 30_000 }).toContain('« Poste de test » connected');
  const settings = await openSettingsPage(page, 'Clés SSH');
  await expect(settings.getByTestId('ssh-limit')).toContainText('ils peuvent lire ces clés');
  await expect(settings.getByText('Aucune clé.')).toBeVisible({ timeout: 30_000 });

  // « Générer une clé »: ed25519, its public key and where to paste it.
  await settings.getByRole('button', { name: 'Générer une clé' }).click();
  const form = settings.getByTestId('ssh-key-form');
  await form.getByLabel('Nom').fill('forge');
  await form.getByLabel('Commentaire').fill('escouade@serveur');
  await form.getByRole('button', { name: 'Générer' }).click();
  const key = settings.getByTestId('ssh-key');
  await expect(key).toContainText('forge');
  await expect(key).toContainText('ed25519');
  const pub = key.getByTestId('ssh-key-public');
  await expect(pub).toContainText(/^ssh-ed25519 AAAA\S+ escouade@serveur/);
  await expect(pub).toContainText('Deploy keys');
  await expect(settings).not.toContainText('PRIVATE KEY');
  await key.getByRole('button', { name: 'Copier la clé publique' }).click();
  await expect(page.getByText('Clé publique copiée.')).toBeVisible();
  // Made on the server's side: the private key in its folder, never shown.
  const privateKey = fs.readFileSync(path.join(sshDir, 'forge'), 'utf8');
  expect(privateKey).toMatch(/^-----BEGIN OPENSSH PRIVATE KEY-----/);
  const publicKey = fs.readFileSync(path.join(sshDir, 'forge.pub'), 'utf8').trim();
  await expect(pub).toContainText(publicKey);

  // « Ajouter un hôte »: its fingerprint shown first, nothing written before « Accepter ».
  await settings.getByLabel('Hôte', { exact: true }).fill('git.test.local');
  await settings.getByRole('button', { name: 'Lire sa clé' }).click();
  const scan = settings.getByTestId('ssh-scan');
  await expect(scan).toContainText(FINGERPRINT);
  expect(fs.existsSync(path.join(sshDir, 'known_hosts'))).toBe(false);
  await scan.getByRole('button', { name: 'Accepter' }).click();
  const known = settings.getByTestId('ssh-known');
  await expect(known).toContainText('git.test.local');
  await expect(known).toContainText(FINGERPRINT);

  // A host of the config by the form, then « Tester »: refused until the forge has the public key.
  await settings.getByRole('button', { name: 'Ajouter', exact: true }).click();
  const host = settings.getByTestId('ssh-host-form');
  await host.getByLabel('Alias').fill('forge');
  await host.getByLabel('Nom d’hôte').fill('git.test.local');
  await host.getByLabel('Clé').selectOption('forge');
  await host.getByRole('button', { name: 'Enregistrer' }).click();
  const row = settings.getByTestId('ssh-host');
  await expect(row).toContainText('git@forge:org/depot.git');
  const config = fs.readFileSync(path.join(sshDir, 'config'), 'utf8');
  expect(config).toContain('Host forge\n  HostName git.test.local\n  User git\n');
  await row.getByRole('button', { name: 'Tester' }).click();
  await expect(row.getByTestId('ssh-test-result')).toContainText('Clé refusée', { timeout: 30_000 });
  // The user pastes the public key in the forge's deploy keys.
  fs.writeFileSync(authorized, `${publicKey}\n`);
  await row.getByRole('button', { name: 'Tester' }).click();
  await expect(row.getByTestId('ssh-test-result')).toContainText('Connecté en tant que tester.', { timeout: 30_000 });

  // Journaled on the server, without a key; nothing of it on this computer's own core.
  const journal = fs.readFileSync(path.join(server.data, 'ssh-keys.jsonl'), 'utf8');
  const events = journal
    .trim()
    .split('\n')
    .map((l) => JSON.parse(l));
  expect(events.map((e) => e.event)).toEqual(expect.arrayContaining(['generate', 'host-scan', 'host-accept', 'config-save', 'test']));
  expect(events.every((e) => e.who === 'Poste de test')).toBe(true);
  expect(journal).not.toContain('PRIVATE KEY');
  const body = privateKey
    .split('\n')
    .filter((l) => l && !l.startsWith('-----'))
    .join('');
  for (let i = 0; i + 24 <= body.length; i += 24) expect(journal).not.toContain(body.slice(i, i + 24));
  expect(fs.existsSync(path.join(app.data, 'ssh-keys.jsonl'))).toBe(false);
});

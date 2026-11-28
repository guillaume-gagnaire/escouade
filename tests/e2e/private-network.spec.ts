// Atteindre un réseau privé (RP-5, ESC-601, docs/PRIVATE-NETWORK.md § 4): the two screens of the interface against an
// `escouade-server` of the test (its connectors' entry on 127.0.0.1, in TLS with an authority made by the test) and a
// connector of the test (the `escouade-connector` built beside the app, its ceiling in a connector.toml of the test).
// Réglages de l'espace › Réseau privé: « Ajouter un connecteur » and its code, the connector paired by the command shown,
// then connected with its version and its ceiling, the limit said, « Retirer » confirmed. Réglages du projet › Réseau
// privé: the list the .escouade.yml proposes accepted by its fingerprint, a host of the ceiling ticked, written in the
// server's private-network.json. Nothing of a real network: every host is a name of the test, none is ever reached.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, test } from './fixture';
import { endTree } from './proctree';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const EXE = process.env.ESCOUADE_E2E_EXE ?? path.join(ROOT, 'src-tauri', 'target', 'debug', 'escouade.exe');
const CONNECTOR = path.join(path.dirname(EXE), `escouade-connector${path.extname(EXE)}`);

/** An openssl of this machine: the PATH's, else Git for Windows'. */
function openssl(): string {
  const candidates = [
    'openssl',
    'C:\\Program Files\\Git\\usr\\bin\\openssl.exe',
    'C:\\Program Files\\Git\\mingw64\\bin\\openssl.exe',
    'C:\\Program Files\\OpenSSL\\bin\\openssl.exe',
  ];
  for (const c of candidates) {
    try {
      execFileSync(c, ['version'], { stdio: 'ignore' });
      return c;
    } catch {
      // the next one
    }
  }
  throw new Error('no openssl found: it makes the TLS certificate of the test’s connectors’ entry');
}

/** An authority of the test and a certificate of 127.0.0.1 it signs, for the entry: their files, in a folder of the test. */
function certificates(dir: string) {
  const o = openssl();
  const f = (n: string) => path.join(dir, n);
  const ec = ['-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes'];
  execFileSync(
    o,
    ['req', '-x509', ...ec, '-keyout', f('ca.key'), '-out', f('ca.pem'), '-subj', '/CN=Escouade e2e authority', '-days', '2'],
    {
      stdio: 'ignore',
    },
  );
  execFileSync(o, ['req', ...ec, '-keyout', f('entry.key'), '-out', f('entry.csr'), '-subj', '/CN=127.0.0.1'], { stdio: 'ignore' });
  fs.writeFileSync(
    f('ext.cnf'),
    'basicConstraints=CA:FALSE\nkeyUsage=digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=IP:127.0.0.1\n',
  );
  execFileSync(
    o,
    [
      'x509',
      '-req',
      '-in',
      f('entry.csr'),
      '-CA',
      f('ca.pem'),
      '-CAkey',
      f('ca.key'),
      '-CAcreateserial',
      '-out',
      f('entry.pem'),
      '-days',
      '2',
      '-extfile',
      f('ext.cnf'),
    ],
    { stdio: 'ignore' },
  );
  return { ca: f('ca.pem'), cert: f('entry.pem'), key: f('entry.key') };
}

/** A port free on 127.0.0.1: the worktree's base + 4 when given (the server takes + 2, its forward + 3). */
function entryPort(): number {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  return base ? base + 4 : 47_000 + Math.floor(Math.random() * 2000);
}

const DIR = fs.mkdtempSync(path.join(os.tmpdir(), 'escouade-e2e-pn-'));
const TLS = certificates(DIR);
const PORT = entryPort();
const ENTRY = `wss://127.0.0.1:${PORT}/connector`;

// The window in the server's space, as the user reaches it (« Se connecter à un serveur », paired over SSH through the
// fake `ssh`, spaces.spec.ts): its Réglages de l'espace are the server's.
test.use({
  sshServer: true,
  appEnv: {
    ESCOUADE_SERVER_CONNECTOR_LISTEN: `127.0.0.1:${PORT}`,
    ESCOUADE_SERVER_CONNECTOR_CERT: TLS.cert,
    ESCOUADE_SERVER_CONNECTOR_KEY: TLS.key,
    ESCOUADE_SERVER_CONNECTOR_URL: ENTRY,
  },
});

test.afterAll(() => fs.rmSync(DIR, { recursive: true, force: true }));

/** The connector's environment: no proxy of this machine between it and the server of the test. */
function connectorEnv(): NodeJS.ProcessEnv {
  const env = { ...process.env };
  for (const k of Object.keys(env)) if (/^(https?|all|no)_proxy$/i.test(k)) delete env[k];
  return { ...env, NO_PROXY: '127.0.0.1,localhost' };
}

/** « Se connecter à un serveur » to `travail` of the test's ~/.ssh/config, paired over SSH: the window goes on it. */
async function connect(page: Page) {
  const settings = await openSettingsPage(page, 'Serveurs');
  await settings.getByTestId('servers-connect').click();
  const dialog = page.getByRole('dialog', { name: 'Se connecter à un serveur' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('radio').filter({ hasText: 'travail' }).first().click();
  await dialog.getByRole('button', { name: /^Se connecter/ }).click();
  await expect(dialog.getByText('Appairer ce poste à travail')).toBeVisible({ timeout: 30_000 });
  const code = dialog.getByRole('group', { name: 'Code d’appairage, 8 caractères' });
  await dialog.getByTestId('pair-over-ssh').click();
  await expect(code.getByRole('textbox').last()).not.toHaveValue('', { timeout: 30_000 });
  await dialog.getByRole('textbox', { name: 'Nom de l’espace' }).fill('Travail');
  await dialog.getByRole('button', { name: /^Appairer/ }).click();
  await expect(page.getByTestId('title-machine')).toContainText('Travail', { timeout: 60_000 });
}

test('the private network of a server: a connector paired, connected and removed; a project’s hosts within its ceiling', async ({
  app,
}) => {
  test.setTimeout(240_000);
  if (!fs.existsSync(CONNECTOR)) throw new Error(`build the connector first: cargo build --bin escouade-connector (missing ${CONNECTOR})`);
  const server = app.ssh!.server;
  const page = app.page;
  await connect(page);
  await addProject(page, app.repo);
  await expect(page.getByRole('button', { name: /demo-api/ }).first()).toBeVisible();
  // Then the repository proposes its hosts (read again by the server as the file changes): one in the ceiling, one out of
  // every ceiling.
  fs.writeFileSync(
    path.join(app.repo, '.escouade.yml'),
    'version: 1\nprivate_network:\n  hosts:\n    - gitlab.acme.internal:22\n    - wiki.acme.internal:443\n',
  );

  // Réglages de l'espace › Réseau privé: nothing paired yet, the limit said.
  let dialog = await openSettingsPage(page, 'Réseau privé');
  const panel = dialog.locator('#settings-panel');
  await expect(panel.getByTestId('network-limit')).toContainText('Une consigne, pas une cloison');
  await expect(panel.getByTestId('network-limit')).toContainText('pas la sortie de ce serveur vers Internet');
  await expect(panel.getByTestId('network-entry')).toContainText(ENTRY);
  await expect(panel.getByText('Aucun connecteur appairé', { exact: false })).toBeVisible();

  // « Ajouter un connecteur »: a name, then the code, the command and its countdown, on screen only.
  await panel.getByLabel('Nom du connecteur').fill('Acme');
  await panel.getByRole('button', { name: /Créer le code/ }).click();
  const code = (await panel.getByTestId('network-code-text').textContent())!.trim();
  expect(code).toMatch(/^[A-Z2-9]{4}-[A-Z2-9]{4}$/);
  await expect(panel.getByTestId('network-command')).toHaveText(`escouade-connector pair ${ENTRY} ${code}`);
  await expect(panel.getByTestId('network-code-left')).toContainText(/valable encore (10:00|9:\d\d)/);
  // Never written by the server, nor in its log.
  expect(fs.readFileSync(path.join(server.data, 'connectors.json'), 'utf8')).not.toContain(code);
  expect(server.log()).not.toContain(code);

  // The IT department's side: its ceiling, then the command the page gave.
  const state = path.join(DIR, 'connector-state');
  const config = path.join(DIR, 'connector.toml');
  fs.writeFileSync(
    config,
    [
      `authorities = ${JSON.stringify(TLS.ca)}`,
      'allow = ["gitlab.acme.internal:22", "nexus.acme.internal:443", "*.npm.acme.internal:443"]',
      'ranges = ["10.20.0.0/16"]',
      '',
    ].join('\n'),
  );
  const said = execFileSync(CONNECTOR, ['--config', config, '--state', state, 'pair', ENTRY, code], {
    env: connectorEnv(),
    encoding: 'utf8',
    timeout: 60_000,
  });
  expect(said).not.toContain(code);
  const out = path.join(DIR, 'connector.log');
  const fd = fs.openSync(out, 'a');
  const started = Date.now();
  const connector: ChildProcess = spawn(CONNECTOR, ['--config', config, '--state', state, 'run'], {
    env: connectorEnv(),
    stdio: ['ignore', fd, fd],
  });
  fs.closeSync(fd);
  let exitedAt: number | null = null;
  connector.on('exit', () => (exitedAt = Date.now()));
  try {
    // Paired (the code gone from the page), then connected: its version and its ceiling.
    const row = panel.getByTestId('connector-row');
    await expect(row).toHaveAttribute('data-state', 'connected', { timeout: 30_000 });
    await expect(panel.getByTestId('network-code')).toBeHidden();
    await expect(row.getByText('Acme', { exact: true })).toBeVisible();
    await expect(row.getByTestId('connector-state')).toContainText('Connecté depuis');
    await expect(row.getByTestId('connector-version')).toContainText(/version \d+\.\d+\.\d+/);
    const ceiling = row.getByTestId('connector-ceiling');
    await expect(ceiling).toContainText('gitlab.acme.internal:22');
    await expect(ceiling).toContainText('*.npm.acme.internal:443');
    await expect(ceiling).toContainText('10.20.0.0/16');
    await expect(panel.getByText('Le journal', { exact: true })).toBeVisible();

    // Réglages du projet › Réseau privé: the proposal of the .escouade.yml, accepted by its fingerprint.
    const nav = dialog.getByRole('navigation');
    const projectRow = nav.locator('button[aria-expanded]').filter({ hasText: 'demo-api' }).first();
    if ((await projectRow.getAttribute('aria-expanded')) !== 'true') await projectRow.click();
    const proposal = panel.getByTestId('network-proposal');
    // The server reads the file again as it changes: the page is opened again until it shows what the file proposes.
    await expect(async () => {
      await nav.locator('button.sub', { hasText: 'Équipe' }).click();
      await nav.locator('button.sub', { hasText: 'Réseau privé' }).click();
      await expect(proposal).toBeVisible({ timeout: 3000 });
    }).toPass({ timeout: 30_000 });
    await expect(proposal).toContainText('Proposée par .escouade.yml');
    await expect(proposal).toContainText('gitlab.acme.internal:22');
    await expect(proposal).toContainText('par Acme');
    await expect(proposal).toContainText('dans aucun plafond');
    await expect(panel.getByTestId('network-limit')).toContainText('Une consigne, pas une cloison');
    const lists = path.join(server.data, 'private-network.json');
    expect(fs.existsSync(lists) ? fs.readFileSync(lists, 'utf8') : '').not.toContain('gitlab.acme.internal');
    await proposal.getByRole('button', { name: 'Accepter cette liste' }).click();
    await expect(panel.getByTestId('network-proposal-accepted')).toBeVisible();
    await expect.poll(() => fs.readFileSync(lists, 'utf8')).toContain('"gitlab.acme.internal"');
    expect(fs.readFileSync(lists, 'utf8')).not.toContain('wiki.acme.internal');
    // A host of the ceiling ticked: written at once.
    const hosts = panel.getByTestId('network-hosts');
    await hosts.getByRole('checkbox', { name: 'nexus.acme.internal:443' }).check();
    await expect.poll(() => fs.readFileSync(lists, 'utf8')).toContain('"nexus.acme.internal"');
    await expect(panel.getByTestId('network-count')).toContainText('2 hôtes atteints');

    // Back to the space: « Retirer », confirmed. Its channel closed, its key worth nothing.
    dialog = await openSettingsPage(page, 'Réseau privé');
    await panel.getByTestId('connector-row').getByRole('button', { name: 'Retirer' }).click();
    const confirm = panel.getByRole('alertdialog', { name: 'Retirer le connecteur « Acme » ?' });
    await confirm.getByRole('button', { name: 'Retirer' }).click();
    await expect(panel.getByTestId('connector-row')).toHaveCount(0);
    await expect(panel.getByText(/Retirés \(1\)/)).toBeVisible();
    await expect.poll(() => fs.readFileSync(out, 'utf8'), { timeout: 30_000 }).toMatch(/"event":"(not-known|cut)"/);
    // Neither the code nor a key in the connector's journal.
    expect(fs.readFileSync(out, 'utf8')).not.toContain(code);
  } finally {
    const pid = connector.pid;
    if (pid)
      await endTree(
        () => ({ pid, at: started, exitedAt }),
        () => false,
        30_000,
      );
  }
});

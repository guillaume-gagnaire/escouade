// Atteindre un réseau privé, de bout en bout dans la fenêtre (RP-8, ESC-605, docs/PRIVATE-NETWORK.md § 1.1, § 4.3,
// § 4.4, § 4.8): the fake private network of Acme (tests/private-network/network.mjs: a git host over SSH, a registry of
// npm, an API in TLS signed by an authority of the test, names in *.acme.internal that only the connector resolves), an
// `escouade-server` of the test reached by « Se connecter à un serveur », and the connector of the test (`e2e-connector`,
// the service of escouade-connector with the test's resolver) paired from Réglages de l'espace › Réseau privé.
//
// An agent of the fake `claude`, that knows nothing of the connector, clones over SSH (C1), installs from the registry
// (C2) and runs the tests that call the API (C3); then what the window shows of the refusals (a host out of the
// project's list, a cloud's metadata) in the journal, of a connector cut (« Coupé depuis », the agent refused at once,
// the box « À toi ») then back without anything done again, and of a connector too old (« trop ancien », what to do).
// Nothing of a real network: every name is the test's, every address 127.0.0.1 (or the metadata's, refused).

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, send, test } from './fixture';
import { endTree } from './proctree';
import { mountNetwork } from '../private-network/network.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const EXE = process.env.ESCOUADE_E2E_EXE ?? path.join(ROOT, 'src-tauri', 'target', 'debug', 'escouade.exe');
const CONNECTOR = path.join(path.dirname(EXE), 'examples', `e2e-connector${path.extname(EXE)}`);

const BASE = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
const free = () => 47_000 + Math.floor(Math.random() * 2000);
// The worktree's: the entry + 4 (the server takes + 2, its forward + 3), the fake network + 5, + 6, + 7.
const PORTS = BASE
  ? { entry: BASE + 4, ssh: BASE + 5, npm: BASE + 6, api: BASE + 7 }
  : { entry: free(), ssh: free() + 1, npm: free() + 2, api: free() + 3 };
const DIR = fs.mkdtempSync(path.join(os.tmpdir(), 'escouade-e2e-rp8-'));
const ACME = path.join(DIR, 'acme');
const ENTRY = `wss://127.0.0.1:${PORTS.entry}/connector`;
const slash = (p: string) => p.replace(/\\/g, '/');

// What the files of the fake network will be (written as it is mounted, before the app starts): the server's entry in
// TLS by its certificate of 127.0.0.1; for its agents, as the user of a real server sets them up, their ssh (the key of
// the git host, which the gate keeps and puts its ProxyCommand on), Acme's authority, Node's fetch through the proxy of
// the environment, git's identity, a cache of npm of the test's.
test.use({
  sshServer: true,
  preStart: { run: () => ({ mcpEnabled: true }) },
  appEnv: {
    ESCOUADE_SERVER_CONNECTOR_LISTEN: `127.0.0.1:${PORTS.entry}`,
    ESCOUADE_SERVER_CONNECTOR_CERT: path.join(ACME, 'tls', '127.0.0.1.pem'),
    ESCOUADE_SERVER_CONNECTOR_KEY: path.join(ACME, 'tls', '127.0.0.1.key'),
    ESCOUADE_SERVER_CONNECTOR_URL: ENTRY,
    GIT_SSH_COMMAND: `ssh -F ${slash(path.join(ACME, 'ssh', 'config'))}`,
    NODE_EXTRA_CA_CERTS: path.join(ACME, 'tls', 'ca.pem'),
    NODE_USE_ENV_PROXY: '1',
    GIT_AUTHOR_NAME: 'Agent',
    GIT_AUTHOR_EMAIL: 'agent@escouade.test',
    GIT_COMMITTER_NAME: 'Agent',
    GIT_COMMITTER_EMAIL: 'agent@escouade.test',
    npm_config_cache: path.join(DIR, 'npm-cache'),
    // The box asks for a connector cut after 3 s here, not 10 minutes (a build of development only).
    ESCOUADE_TEST_DOWN_ASK_MS: '3000',
  },
});

let network: Awaited<ReturnType<typeof mountNetwork>> | null = null;
test.beforeAll(async () => {
  network = await mountNetwork(ACME, { ssh: PORTS.ssh, npm: PORTS.npm, api: PORTS.api });
});
test.afterAll(async () => {
  await network?.close();
  fs.rmSync(DIR, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
});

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

/** The connector of the test, run until `stop()`; `version` the one it says. */
function runConnector(args: string[], log: string, version?: string) {
  const fd = fs.openSync(log, 'a');
  const started = Date.now();
  const child: ChildProcess = spawn(CONNECTOR, [...args, ...(version ? ['--version', version] : []), 'run'], {
    env: connectorEnv(),
    stdio: ['ignore', fd, fd],
  });
  fs.closeSync(fd);
  let exitedAt: number | null = null;
  child.on('exit', () => (exitedAt = Date.now()));
  return {
    stop: async () => {
      const pid = child.pid;
      if (pid)
        await endTree(
          () => ({ pid, at: started, exitedAt }),
          () => false,
          30_000,
        );
    },
  };
}

test('the three cases through a connector, its refusals, its cut and its return, and one too old, as the window shows them', async ({
  app,
}) => {
  test.setTimeout(600_000);
  if (!fs.existsSync(CONNECTOR))
    throw new Error(
      `build the connector of the test first: cargo build -p escouade-connector --example e2e-connector (missing ${CONNECTOR})`,
    );
  const acme = network!.info;
  const page = app.page;
  await connect(page);
  await addProject(page, app.repo);
  // What the agent looks at the gate with, as a client of a proxy sees it (tests/private-network/probe.mjs); copied
  // once the project is added, whose dialog wants a clean repository.
  fs.copyFileSync(path.join(ROOT, 'tests', 'private-network', 'probe.mjs'), path.join(app.repo, 'probe.mjs'));
  await expect(page.getByRole('button', { name: /demo-api/ }).first()).toBeVisible();

  // ---------- « Ajouter un connecteur », the company's side, connected ----------
  const dialog = await openSettingsPage(page, 'Réseau privé');
  const panel = dialog.locator('#settings-panel');
  await panel.getByLabel('Nom du connecteur').fill('Acme');
  await panel.getByRole('button', { name: /Créer le code/ }).click();
  const code = (await panel.getByTestId('network-code-text').textContent())!.trim();
  const config = path.join(DIR, 'connector.toml');
  fs.writeFileSync(
    config,
    `authorities = ${JSON.stringify(acme.tls.ca)}\nallow = ${JSON.stringify([acme.rules.git, acme.rules.npm, acme.rules.api, acme.rules.wiki, acme.rules.metadata])}\n`,
  );
  const args = ['--config', config, '--state', path.join(DIR, 'connector-state'), '--hosts', acme.hostsFile];
  execFileSync(CONNECTOR, [...args, 'pair', ENTRY, code], { env: connectorEnv(), encoding: 'utf8', timeout: 60_000 });
  const log = path.join(DIR, 'connector.jsonl');
  let connector = runConnector(args, log);
  try {
    const row = panel.getByTestId('connector-row');
    await expect(row).toHaveAttribute('data-state', 'connected', { timeout: 30_000 });
    await expect(row.getByTestId('connector-state')).toContainText('Connecté depuis');

    // ---------- the project's list: the three cases' hosts and the metadata; the wiki left out ----------
    const nav = dialog.getByRole('navigation');
    const projectRow = nav.locator('button[aria-expanded]').filter({ hasText: 'demo-api' }).first();
    if ((await projectRow.getAttribute('aria-expanded')) !== 'true') await projectRow.click();
    await nav.locator('button.sub', { hasText: 'Réseau privé' }).click();
    const hosts = panel.getByTestId('network-hosts');
    for (const k of ['git', 'npm', 'api', 'metadata'] as const) await hosts.getByRole('checkbox', { name: acme.rules[k] }).check();
    await expect(panel.getByTestId('network-count')).toContainText('4 hôtes atteints');
    await expect(hosts.getByRole('checkbox', { name: acme.rules.wiki })).not.toBeChecked();
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();

    // ---------- the agent: C1, C2, C3, as it would anywhere ----------
    const conversation = page.locator('main.conv');
    let done = 0;
    const executed = path.join(path.dirname(app.repo), 'fake-claude.jsonl.exec.jsonl');
    /**
     * The agent asked to run `command`: its turn ends with « Commande finie (code N) »; its output, as the fake claude
     * got it (the conversation folds a tool's result).
     */
    const run = async (command: string, expected: number) => {
      done++;
      await send(page, `[exécute] ${command}`);
      await expect(conversation.getByText(/^Commande finie \(code \d+\)$/)).toHaveCount(done, { timeout: 180_000 });
      await expect(conversation.getByText(/^Commande finie \(code \d+\)$/).last()).toHaveText(`Commande finie (code ${expected})`);
      const last = fs.readFileSync(executed, 'utf8').trim().split('\n').at(-1)!;
      return (JSON.parse(last) as { output: string }).output;
    };
    await run(`git clone ${acme.url.git} app`, 0);
    expect(fs.existsSync(path.join(app.repo, 'app', 'package.json'))).toBe(true);
    await run('cd app && npm install', 0);
    expect(fs.existsSync(path.join(app.repo, 'app', 'node_modules', '@acme', 'hello', 'index.js'))).toBe(true);
    expect(await run('cd app && npm test', 0)).toContain('API OK api-recette');
    await run(
      'cd app && git checkout -q -b agent/rp-8 && echo fait> fait.txt && git add fait.txt && git commit -qm agent-rp-8 && git push -q origin agent/rp-8',
      0,
    );
    expect(execFileSync('git', ['log', '--format=%s', '-1', 'agent/rp-8'], { cwd: acme.repository, encoding: 'utf8' }).trim()).toBe(
      'agent-rp-8',
    );

    // ---------- refusals, as the agent gets them ----------
    expect(await run(`node probe.mjs ${acme.rules.wiki.replace(':', ' ')}`, 1)).toMatch(/n.est pas dans la liste du projet/);
    await run(`node probe.mjs ${acme.rules.metadata.replace(':', ' ')}`, 1);

    // ---------- the journal, in Réglages de l'espace › Réseau privé ----------
    await openSettingsPage(page, 'Réseau privé');
    await panel.getByRole('button', { name: 'Refusées', exact: true }).click();
    const journal = panel.getByTestId('network-journal');
    const refused = (host: string) => journal.getByTestId('journal-row').filter({ hasText: host });
    await expect(refused(acme.rules.wiki).getByTestId('journal-reason')).toContainText('liste du projet');
    await expect(refused(acme.rules.metadata).getByTestId('journal-reason').first()).toContainText(/m[ée]tadonn[ée]es|metadata/i);
    await panel.getByRole('button', { name: 'Permises', exact: true }).click();
    for (const k of ['git', 'npm', 'api'] as const)
      await expect(journal.getByTestId('journal-row').filter({ hasText: acme.rules[k] }).first()).toBeVisible();

    // ---------- the connector cut: « Coupé depuis », the agent refused at once, the box ----------
    await connector.stop();
    await expect(row).toHaveAttribute('data-state', 'down', { timeout: 60_000 });
    await expect(row.getByTestId('connector-state')).toContainText('Déconnecté depuis');
    await page.keyboard.press('Escape');
    const t0 = Date.now();
    expect(await run(`node probe.mjs ${acme.rules.git.replace(':', ' ')}`, 1)).toMatch(/injoignable depuis/);
    expect(Date.now() - t0).toBeLessThan(60_000);
    // The box « À toi »: the connector a project needs, cut (3 s here; its watch looks every 15 s).
    const tile = page.getByTestId('inbox-tile');
    await expect(tile).toBeVisible({ timeout: 60_000 });
    await expect(async () => {
      await tile.click();
      await expect(page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="connector"]')).toContainText(
        'Le réseau privé de Acme est coupé depuis',
        { timeout: 5000 },
      );
    }).toPass({ timeout: 60_000 });

    // ---------- back, without anything done again ----------
    connector = runConnector(args, log);
    await expect(page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="connector"]')).toHaveCount(0, {
      timeout: 60_000,
    });
    // The box closed by its tile, as it opened: the agent's conversation again.
    await tile.click();
    await expect(page.getByTestId('inbox-queue')).toBeHidden();
    await expect(conversation).toBeVisible();
    await run(`git ls-remote ${acme.url.git}`, 0);

    // ---------- a connector too old ----------
    await connector.stop();
    const space = await openSettingsPage(page, 'Réseau privé');
    const row2 = space.locator('#settings-panel').getByTestId('connector-row');
    await expect(row2).toHaveAttribute('data-state', 'down', { timeout: 60_000 });
    connector = runConnector(args, log, '2.0.0');
    await expect(row2.getByTestId('connector-version-note')).toHaveText('trop ancien', { timeout: 60_000 });
    await expect(row2.getByTestId('connector-version')).toContainText('2.0.0');
    await expect(row2).not.toHaveAttribute('data-state', 'connected');
    await expect(row2).toContainText(/update|mettre à jour/i);
    expect(fs.readFileSync(log, 'utf8')).toContain('"event":"version-refused"');
    // Neither the code nor a key in the connector's journal.
    expect(fs.readFileSync(log, 'utf8')).not.toContain(code);
  } finally {
    await connector.stop();
  }
});

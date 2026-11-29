// « Installer » of a harness on an `escouade-server` (ESC-733): the window on the server, a harness its plugin describes
// and that is not found there (tests/fixtures/plugins/fake-installable), Réglages › Comptes et harness of the server's
// space shows the command of the server's system and « Installer »; confirmed, the command of the manifest runs on the
// server, its output follows, the harness is read again and found where the command put it (a folder of the PATH of
// today, as `~/.local/bin` of the server's HOME is). The journal of the server's data says who installed what. At both
// sizes (ESCOUADE_E2E_VIEWPORT=1028x779).

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, openSettingsPage, test } from './fixture';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const FIXTURE = path.join(ROOT, 'tests', 'fixtures', 'plugins', 'fake-installable');
const VERSION = JSON.parse(fs.readFileSync(path.join(ROOT, 'src-tauri', 'tauri.conf.json'), 'utf8')).version as string;

// Where the installation puts the program: a folder the PATH of today gains (a file of the test's stands for the
// registry and the usual folders, `ESCOUADE_TEST_PATH_FILE`), empty until then.
const bin = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'esc733-')), 'bin');
const pathFile = `${bin}.path`;
fs.writeFileSync(pathFile, `${bin}\n`);

test.use({ server: true, appEnv: { FAKE_INST_BIN: bin, ESCOUADE_TEST_PATH_FILE: pathFile } });

/** `cmd` called on the server as the paired device does, through its API: its answer, or what it refused. */
async function call(url: string, token: string, cmd: string, args: Record<string, unknown>): Promise<Record<string, any>> {
  const ws = new WebSocket(url);
  try {
    return await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`no answer to ${cmd} in 30 s`)), 30_000);
      ws.onopen = () => ws.send(JSON.stringify({ t: 'hello', version: VERSION, token }));
      ws.onmessage = (e) => {
        const m = JSON.parse(String(e.data));
        if (m.t === 'welcome') ws.send(JSON.stringify({ t: 'call', id: 1, cmd, args }));
        else if (m.t === 'refused') reject(new Error(`refused: ${JSON.stringify(m)}`));
        else if (m.t === 'reply' && m.id === 1) {
          clearTimeout(timer);
          resolve(m);
        }
      };
      ws.onerror = () => reject(new Error(`the WebSocket to ${url} failed`));
    });
  } finally {
    ws.close();
  }
}

test('installs a harness not found on the server from the window: its command, confirmed, followed, then found', async ({ app }) => {
  test.setTimeout(240_000);
  const server = app.server!;
  let { page } = app;
  await expect.poll(() => server.log(), { timeout: 30_000 }).toContain('« Poste de test » connected');
  // The plugin installed on the server from its folder (the folder is the server's machine's).
  const read = await call(server.url, server.token, 'plugin_inspect_folder', { path: FIXTURE });
  expect(read.ok?.token, JSON.stringify(read)).toBeTruthy();
  expect(read.ok.asks).toContainEqual(expect.stringMatching(/^harnessInstall:New-Item/));
  const installed = await call(server.url, server.token, 'plugin_install', { token: read.ok.token });
  expect(installed.ok, JSON.stringify(installed)).toBeTruthy();
  // The window reads the server again with its new plugin.
  page = await app.restart();

  const settings = await openSettingsPage(page, 'Comptes et harness');
  const group = settings.getByRole('region', { name: 'Faux installable' });
  await expect(group).toBeVisible({ timeout: 30_000 });
  await expect(group.locator('[data-engine-state="absent"]')).toBeVisible({ timeout: 30_000 });
  // The command of the server's system (the server of the test runs on this machine), as its manifest gives it.
  const command = process.platform === 'win32' ? /^New-Item -ItemType Directory/ : /^mkdir -p/;
  await expect(group.getByLabel('Installation')).toHaveText(command);
  await expect(group.getByText(/Introuvable sur .+ : « Installer » y lance cette commande/)).toBeVisible();
  await group.getByRole('button', { name: 'Installer Faux installable' }).click();

  // Asked first: the exact command, and that it is a plugin of anyone's.
  const ask = page.getByRole('dialog', { name: /^Installer Faux installable sur / });
  await expect(ask.getByTestId('install-confirm-command')).toHaveText(command);
  await expect(ask.getByText(/Commande donnée par le plugin dev\.example\.fake-installable, pas par Escouade/)).toBeVisible();
  await ask.getByRole('button', { name: 'Installer', exact: true }).click();
  await expect(ask).toBeHidden();

  // Its output, then the harness read again: found where the command put it, its version told.
  await expect(group.getByRole('log', { name: 'Sortie de l’installation de Faux installable' })).toContainText('fake-inst installé', {
    timeout: 60_000,
  });
  const program = path.join(bin, process.platform === 'win32' ? 'fake-inst.cmd' : 'fake-inst');
  await expect(group.getByRole('status').first()).toContainText(`Installé : Faux installable 1.1.0, ${program}.`, { timeout: 60_000 });
  expect(fs.existsSync(program)).toBe(true);
  await expect(group.locator('[data-engine-state="absent"]')).toHaveCount(0);
  await expect(group.getByRole('button', { name: 'Installer Faux installable' })).toHaveCount(0);

  // Journaled on the server: who, which command, from which plugin, how it ended.
  const journal = fs
    .readFileSync(path.join(server.data, 'harness-installs.jsonl'), 'utf8')
    .trim()
    .split('\n')
    .map((l) => JSON.parse(l));
  expect(journal.map((l) => l.event)).toEqual(['start', 'end']);
  expect(journal[0]).toMatchObject({
    who: 'Poste de test',
    engine: 'plugin:dev.example.fake-installable:fake-inst',
    from: 'dev.example.fake-installable',
  });
  expect(journal[1]).toMatchObject({ state: 'done', code: 0 });
  // Nothing of it on this computer's own core.
  expect(fs.existsSync(path.join(app.data, 'harness-installs.jsonl'))).toBe(false);
});

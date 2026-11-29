// « Installer » of a harness not found (ESC-733): in a server's space, the command is the server's system's, even from a
// Windows computer; the button asks first (the exact command, where it comes from), runs it on the machine of the space,
// follows its output, reads the harness again, and says a failure with its output.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// This computer is a Windows one, whatever the machine the tests run on.
vi.mock('../../lib/platform', async (orig) => ({
  ...(await orig<typeof import('../../lib/platform')>()),
  OS: 'windows',
  IS_WINDOWS: true,
}));
vi.mock('../../lib/terminals', () => ({ launchLog: () => ({}), disposeLog() {} }));

import { connection } from '../../lib/connection.svelte';
import { FOLLOW_EVERY, installCommand, installs, spaceOs } from '../../lib/harness-install.svelte';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import type { EngineInfo, HarnessInstallRun } from '../../lib/types';
import { BARE_ENGINE, CLAUDE_ENGINE, fakeBackend, resetApp, SETTINGS } from '../../test/ipc';
import SettingsModal from '../modals/SettingsModal.svelte';

const UNIX = 'curl -fsSL https://claude.ai/install.sh | bash';
const WINDOWS = 'irm https://claude.ai/install.ps1 | iex';

const info = (e: typeof CLAUDE_ENGINE, state: EngineInfo['state'], version: string | null = null, path: string | null = null) =>
  ({ ...e, located: { path, wsl: null, nat: false, canWsl: false }, version, state, note: null }) as EngineInfo;

const TRAVAIL = {
  id: 'srv-travail',
  name: 'Travail',
  ssh: 'travail',
  host: 'vps.example.net',
  remotePort: 46480,
  device: 'Poste',
  active: true,
};

/** The window on the server « Travail », a Linux one (as its handshake says, or not for one of before). */
function onServer(os: 'linux' | 'mac' | 'windows' | undefined = 'linux') {
  connection.state = 'open';
  connection.server = TRAVAIL;
  connection.machine = { host: 'vps', user: 'escouade', ...(os ? { os } : {}) };
}

const run = (over: Partial<HarnessInstallRun>): HarnessInstallRun => ({
  engine: 'claude',
  state: 'running',
  command: UNIX,
  os: 'linux',
  output: '',
  startedAt: 1,
  ...over,
});

/** A backend where Claude Code is not found until it is installed; `statuses` are what the runs read in turn say. */
function backend(statuses: HarnessInstallRun[], over: Record<string, (a: any) => unknown> = {}) {
  let installed = false;
  let i = 0;
  return fakeBackend({
    account_status: () => ({ connected: false, email: null, dir: '', stamp: null }),
    save_settings: () => [],
    claude_locate: () => ({ path: installed ? '/data/.local/bin/claude' : null, wsl: null, nat: false, canWsl: false }),
    engines: () => [installed ? info(CLAUDE_ENGINE, 'notConnected', '2.1.301', '/data/.local/bin/claude') : info(CLAUDE_ENGINE, 'absent')],
    harness_plugin_of: () => 'dev.escouade.claude',
    engines_declared: () => [CLAUDE_ENGINE],
    engines_found_now: () => (installed ? ['claude'] : []),
    engines_off_now: () => [],
    harness_install: () => run({ state: 'running' }),
    harness_install_status: () => {
      const s = statuses[Math.min(i++, statuses.length - 1)];
      if (s.state === 'done') installed = true;
      return s;
    },
    ...over,
  });
}

beforeEach(() => {
  setLang('fr');
  resetApp();
  app.engines = [CLAUDE_ENGINE];
  app.enginesFound = [];
  app.settings = { ...SETTINGS, accounts: [] };
  app.modal = { kind: 'settings', page: 'accounts' };
  installs.runs = {};
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  connection.state = 'local';
  connection.server = null;
  connection.machine = null;
});

describe('the command of the system of the space', () => {
  it('is the server’s, from a Windows computer: its handshake’s system, Linux for a server of before', () => {
    expect(spaceOs(connection, 'windows')).toBe('windows');
    expect(installCommand(CLAUDE_ENGINE)).toBe(WINDOWS);
    onServer('linux');
    expect(spaceOs(connection, 'windows')).toBe('linux');
    expect(installCommand(CLAUDE_ENGINE)).toBe(UNIX);
    onServer('mac');
    expect(installCommand(CLAUDE_ENGINE)).toBe(UNIX);
    onServer(undefined);
    expect(installCommand(CLAUDE_ENGINE)).toBe(UNIX);
    onServer('windows');
    expect(installCommand(CLAUDE_ENGINE)).toBe(WINDOWS);
  });

  it('shows the server’s command in Réglages › Comptes et harness of its space, and says it runs there', async () => {
    onServer('linux');
    backend([]);
    render(SettingsModal, { page: 'accounts' });
    const claude = screen.getByRole('region', { name: 'Claude Code' });
    await waitFor(() => expect(within(claude).getByLabelText('Installation')).toHaveTextContent(UNIX));
    expect(within(claude).queryByText(WINDOWS)).toBeNull();
    expect(within(claude).getByText(/Introuvable sur Travail : « Installer » y lance cette commande/)).toBeInTheDocument();
    expect(within(claude).getByRole('button', { name: 'Installer Claude Code' })).toBeEnabled();
  });

  it('shows this computer’s own on this computer', async () => {
    backend([]);
    render(SettingsModal, { page: 'accounts' });
    const claude = screen.getByRole('region', { name: 'Claude Code' });
    await waitFor(() => expect(within(claude).getByLabelText('Installation')).toHaveTextContent(WINDOWS));
    expect(within(claude).getByText(/Introuvable sur ce poste/)).toBeInTheDocument();
  });
});

describe('« Installer »', () => {
  it('asks first with the exact command and its plugin, runs it on the server, follows its output, then reads the harness again', async () => {
    onServer('linux');
    const b = backend([
      run({ output: 'Downloading Claude Code…' }),
      run({ output: 'Downloading Claude Code…\nInstalling to ~/.local/bin' }),
      run({ state: 'done', code: 0, output: 'Downloading Claude Code…\nInstalling to ~/.local/bin\n✔ Claude Code installed', endedAt: 2 }),
    ]);
    render(SettingsModal, { page: 'accounts' });
    const claude = screen.getByRole('region', { name: 'Claude Code' });
    await userEvent.click(await within(claude).findByRole('button', { name: 'Installer Claude Code' }));
    const ask = screen.getByRole('dialog', { name: 'Installer Claude Code sur Travail ?' });
    expect(within(ask).getByTestId('install-confirm-command')).toHaveTextContent(UNIX);
    expect(within(ask).getByText(/lance cette commande sur Travail, dans le dossier personnel/)).toBeInTheDocument();
    expect(await within(ask).findByText('Commande donnée par le plugin dev.escouade.claude, publié par Escouade.')).toBeInTheDocument();
    expect(within(ask).queryByText(/pas par Escouade/)).toBeNull();
    // Cancelled: nothing runs.
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    expect(b.called('harness_install')).toHaveLength(0);
    // Confirmed: the harness alone is named, never a command.
    await userEvent.click(within(claude).getByRole('button', { name: 'Installer Claude Code' }));
    await userEvent.click(
      within(screen.getByRole('dialog', { name: /^Installer Claude Code/ })).getByRole('button', { name: 'Installer' }),
    );
    expect(b.called('harness_install').map((c) => c.args)).toEqual([{ engine: 'claude' }]);
    // Its output as it comes, the button off meanwhile.
    const log = await within(claude).findByRole('log', { name: 'Sortie de l’installation de Claude Code' });
    expect(within(claude).getByRole('button', { name: 'Installer Claude Code' })).toBeDisabled();
    await waitFor(() => expect(log).toHaveTextContent('Installing to ~/.local/bin'), { timeout: 4 * FOLLOW_EVERY });
    // Ended: the harness read again, found where it was put.
    await waitFor(
      () => expect(within(claude).getByRole('status')).toHaveTextContent('Installé : Claude Code 2.1.301, /data/.local/bin/claude.'),
      {
        timeout: 4 * FOLLOW_EVERY,
      },
    );
    expect(within(claude).getByRole('log')).toHaveTextContent('✔ Claude Code installed');
    expect(b.called('engines').length).toBeGreaterThanOrEqual(2);
    // Its state beside its name: found, its version, no account yet.
    await waitFor(() => expect(claude.querySelector('[data-state="notConnected"]')).toHaveTextContent('2.1.301'));
    expect(within(claude).queryByRole('button', { name: 'Installer Claude Code' })).toBeNull();
  });

  it('says a failure with its code and its output', async () => {
    onServer('linux');
    backend([run({ state: 'failed', code: 1, output: 'curl: (6) Could not resolve host: claude.ai', error: 'exit code 1', endedAt: 2 })]);
    render(SettingsModal, { page: 'accounts' });
    const claude = screen.getByRole('region', { name: 'Claude Code' });
    await userEvent.click(await within(claude).findByRole('button', { name: 'Installer Claude Code' }));
    await userEvent.click(
      within(screen.getByRole('dialog', { name: /^Installer Claude Code/ })).getByRole('button', { name: 'Installer' }),
    );
    const alert = await within(claude).findByRole('alert', {}, { timeout: 4 * FOLLOW_EVERY });
    expect(alert).toHaveTextContent('L’installation a échoué (code 1) : voir sa sortie.');
    expect(within(claude).getByRole('log')).toHaveTextContent('Could not resolve host: claude.ai');
    // Still not found: the button is there again.
    expect(within(claude).getByRole('button', { name: 'Installer Claude Code' })).toBeEnabled();
  });

  it('says why the server refused it (a device without the scope of a computer)', async () => {
    onServer('linux');
    backend([], {
      harness_install: () => {
        throw 'Seul un poste installe un harness : pas un téléphone.';
      },
    });
    render(SettingsModal, { page: 'accounts' });
    const claude = screen.getByRole('region', { name: 'Claude Code' });
    await userEvent.click(await within(claude).findByRole('button', { name: 'Installer Claude Code' }));
    await userEvent.click(
      within(screen.getByRole('dialog', { name: /^Installer Claude Code/ })).getByRole('button', { name: 'Installer' }),
    );
    expect(await within(claude).findByRole('alert')).toHaveTextContent('Seul un poste installe un harness : pas un téléphone.');
  });

  it('says the command of a plugin of anyone’s is that plugin’s, not Escouade’s, in the confirmation too (SEC-30)', async () => {
    const third = { ...BARE_ENGINE, installFrom: 'dev.exemple.outil' };
    app.engines = [CLAUDE_ENGINE, third];
    app.enginesFound = ['claude'];
    onServer('linux');
    const b = fakeBackend({
      account_status: () => ({ connected: false, email: null, dir: '', stamp: null }),
      save_settings: () => [],
      claude_locate: () => ({ path: '/data/.local/bin/claude', wsl: null, nat: false, canWsl: false }),
      engines: () => [info(CLAUDE_ENGINE, 'ready', '2.1.301', '/data/.local/bin/claude'), info(third, 'absent')],
    });
    render(SettingsModal, { page: 'accounts' });
    const bare = screen.getByRole('region', { name: 'Harness nu' });
    await userEvent.click(await within(bare).findByRole('button', { name: 'Installer Harness nu' }));
    const ask = screen.getByRole('dialog', { name: 'Installer Harness nu sur Travail ?' });
    expect(within(ask).getByTestId('install-confirm-command')).toHaveTextContent('npm install -g @openai/codex');
    expect(within(ask).getByText(/Commande donnée par le plugin dev.exemple.outil, pas par Escouade/)).toHaveAttribute(
      'data-command-from',
      'dev.exemple.outil',
    );
    expect(b.called('harness_plugin_of')).toHaveLength(0);
  });
});

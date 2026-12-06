// « Restaurer une sauvegarde… » (ESC-78): on a server's space, Réglages › Général restores a backup on a new server.
// A server in use is refused before any passphrase; on a new one, the passphrase then the file confirm it; the blocks
// opened here go to the server, which checks them; the window waits for the restart and says what was restored.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { connection, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { setPoste, type Poste } from '../../lib/poste';
import { testPoste } from '../../lib/poste/testing';
import { app } from '../../lib/state.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import SettingsModal from '../modals/SettingsModal.svelte';

const TRAVAIL: ServerInfo = {
  id: 's1',
  name: 'Travail',
  ssh: 'acme-escouade',
  host: 'escouade.acme.internal',
  remotePort: 46480,
  device: 'DESKTOP-7QK2 · Windows',
  version: '2.3.0',
  machine: { host: 'escouade', user: 'escouade' },
  active: true,
};

const REPORT = {
  files: 1234,
  bytes: 10,
  folders: 2,
  links: 0,
  projects: 3,
  harnesses: ['.claude', '.codex'],
  outside: [],
  data: 'home/.escouade',
};

function backend(check: Record<string, unknown>, blocks: number[]) {
  const left = [...blocks];
  let finished = 0;
  return fakeBackend({
    server_overview: () => ({
      version: '2.3.0',
      startedAt: 1,
      api: '0.0.0.0:46480',
      supervisor: 'docker',
      turns: 0,
      devices: 1,
      data: '/data',
    }),
    server_logs: () => ({ lines: [], more: false }),
    server_update_state: () => null,
    server_restore_check: () => ({ fresh: true, projects: 0, agents: 0, pending: false, supervisor: 'docker', free: 1 << 30, ...check }),
    server_restore_status: () =>
      finished ? { outcome: 'restored', at: finished + 10, by: 'Portable', report: REPORT, devicesKept: 1 } : null,
    backup_restore_open: () => ({ handle: 'r1', server: 'Travail', version: '2.3.0', at: 1, size: 8 }),
    backup_restore_read: () => new Uint8Array(left.shift() ?? 0).buffer,
    backup_restore_close: () => null,
    server_restore_start: () => 'x1',
    server_restore_write: () => 0,
    server_restore_finish: () => {
      finished = Date.now();
      return REPORT;
    },
    server_restore_cancel: () => null,
  });
}

describe('Réglages › Général on a server: a backup restored on it', () => {
  let before: Poste;
  beforeEach(() => {
    setLang('fr');
    resetApp();
    app.modal = { kind: 'settings', page: 'general' };
    connection.server = TRAVAIL;
    connection.state = 'open';
  });
  afterEach(() => {
    cleanup();
    connection.server = null;
    connection.state = 'local';
    setPoste(before);
  });

  it('refuses a server in use before any passphrase', async () => {
    before = setPoste(testPoste({ picks: ['/home/me/s.escouade-backup'] }));
    const b = backend({ fresh: false, projects: 2, agents: 1 }, []);
    render(SettingsModal, { page: 'general' });
    const group = await screen.findByTestId('server-backup');
    await userEvent.click(within(group).getByTestId('restore-start'));
    expect(await within(group).findByTestId('restore-refused')).toHaveTextContent(
      'Ce serveur est déjà en usage (2 projets, 1 agent) : on ne restaure que sur un serveur neuf',
    );
    expect(within(group).queryByTestId('restore-passphrase')).toBeNull();
    expect(b.called('backup_restore_open')).toHaveLength(0);
  });

  it('restores a new server: the passphrase, the file, the blocks, the restart, then what was put back', async () => {
    before = setPoste(testPoste({ picks: ['/home/me/escouade-travail.escouade-backup'] }));
    const b = backend({ supervisor: null }, [5, 3]);
    render(SettingsModal, { page: 'general' });
    const group = await screen.findByTestId('server-backup');
    await userEvent.click(within(group).getByTestId('restore-start'));
    const form = await within(group).findByRole('alertdialog', { name: 'Restaurer une sauvegarde sur Travail' });
    expect(await within(form).findByTestId('restore-no-supervisor')).toHaveTextContent('relance escouade-server à la main');
    expect(form).toHaveTextContent('Son état d’avant est gardé jusqu’à ce qu’il redémarre bien');
    const confirm = within(form).getByTestId('restore-confirm');
    expect(confirm).toBeDisabled();
    await userEvent.type(within(form).getByTestId('restore-passphrase'), 'une phrase longue');
    await userEvent.click(confirm);

    const done = await within(group).findByTestId('restore-done', {}, { timeout: 8000 });
    expect(done).toHaveTextContent('Serveur restauré le');
    expect(done).toHaveTextContent('1234 fichiers. 3 projets.');
    expect(done).toHaveTextContent('Dossiers et comptes remis : .claude, .codex.');
    expect(done).toHaveTextContent('« Installer », dans Comptes et harness, les remet.');
    expect(b.called('backup_restore_open')[0]?.args).toEqual({
      from: '/home/me/escouade-travail.escouade-backup',
      passphrase: 'une phrase longue',
    });
    expect(b.called('server_restore_start')[0]?.args).toEqual({ size: 8 });
    expect(b.called('server_restore_write')).toHaveLength(2);
    expect(b.called('server_restore_finish')[0]?.args).toEqual({ id: 'x1' });
    expect(b.called('backup_restore_close')[0]?.args).toEqual({ handle: 'r1' });
    // The passphrase is no longer in the page.
    expect(within(group).queryByTestId('restore-passphrase')).toBeNull();
  });

  it('says why the server refused the archive, and changes nothing', async () => {
    before = setPoste(testPoste({ picks: ['/home/me/s.escouade-backup'] }));
    const b = fakeBackend({
      server_overview: () => null,
      server_logs: () => ({ lines: [], more: false }),
      server_update_state: () => null,
      server_restore_status: () => null,
      server_restore_check: () => ({ fresh: true, projects: 0, agents: 0, pending: false, supervisor: 'docker', free: null }),
      backup_restore_open: () => ({ handle: 'r1', server: 'Travail', version: '2.3.0', at: 1, size: 8 }),
      backup_restore_read: () => new ArrayBuffer(0),
      backup_restore_close: () => null,
      server_restore_start: () => 'x1',
      server_restore_finish: () => {
        throw 'Archive refusée, rien n’a été écrit : « home/../../etc/passwd » : « .. » remonte hors de l’archive';
      },
    });
    render(SettingsModal, { page: 'general' });
    const group = await screen.findByTestId('server-backup');
    await userEvent.click(within(group).getByTestId('restore-start'));
    await userEvent.type(await within(group).findByTestId('restore-passphrase'), 'une phrase longue{Enter}');
    expect(await within(group).findByTestId('restore-failed')).toHaveTextContent(
      'Restauration refusée : Archive refusée, rien n’a été écrit',
    );
    expect(b.called('backup_restore_close')).toHaveLength(1);
  });
});

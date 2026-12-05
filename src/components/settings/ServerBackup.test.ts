// « Sauvegarder le serveur » (ESC-35): on a server's space, Réglages › Général offers the backup; the gesture asks a
// passphrase typed twice and its confirmation, then the file, and says what was saved; « Ouvrir une sauvegarde… »
// opens one into its archive. Never on this computer's own space.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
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

const OVERVIEW = {
  version: '2.3.0',
  startedAt: Date.UTC(2026, 11, 1, 9, 0),
  api: '0.0.0.0:46480',
  supervisor: 'docker',
  turns: 1,
  devices: 2,
  data: '/data',
};

function server(on: boolean) {
  connection.server = on ? TRAVAIL : null;
  connection.state = on ? 'open' : 'local';
}

function backend(chunks: number[]) {
  const left = [...chunks];
  return fakeBackend({
    server_overview: () => OVERVIEW,
    server_logs: () => ({ lines: [], more: false }),
    server_update_state: () => null,
    backup_seal_open: () => 'h1',
    backup_seal_write: () => 0,
    backup_seal_finish: (a: { keep: boolean }) => (a.keep ? { path: '/home/me/escouade-travail.escouade-backup', bytes: 2048 } : null),
    server_backup_start: () => ({ id: 'b1', parts: ['home/.escouade'] }),
    server_backup_read: () => new Uint8Array(left.shift() ?? 0).buffer,
    server_backup_end: () => ({
      files: 12,
      bytes: 4096,
      bases: 1,
      skipped: 2,
      changed: ['home/.escouade/state.json'],
      changedCount: 1,
      unreadable: 0,
    }),
    backup_unseal: () => ({ path: '/home/me/escouade-travail.tar.gz', bytes: 4096 }),
  });
}

describe('Réglages › Général on a server: its backup', () => {
  let before: Poste;
  beforeEach(() => {
    setLang('fr');
    resetApp();
    app.modal = { kind: 'settings', page: 'general' };
  });
  afterEach(() => {
    cleanup();
    server(false);
    setPoste(before);
  });

  it('asks the passphrase twice and the confirmation, then the file, and says what was saved', async () => {
    before = setPoste(testPoste({ saves: ['/home/me/escouade-travail.escouade-backup'] }));
    server(true);
    const b = backend([3, 2]);
    render(SettingsModal, { page: 'general' });
    const group = await screen.findByTestId('server-backup');
    expect(group).toHaveTextContent('Sauvegarde de Travail');
    await userEvent.click(within(group).getByTestId('backup-start'));
    const form = await within(group).findByRole('alertdialog', { name: 'Sauvegarder Travail' });
    // Agents in a turn: said before the gesture.
    expect(await within(form).findByTestId('backup-busy')).toHaveTextContent('1 agent est en plein tour');
    const confirm = within(form).getByTestId('backup-confirm');
    expect(confirm).toBeDisabled();
    await userEvent.type(within(form).getByTestId('backup-passphrase'), 'court');
    expect(form).toHaveTextContent('12 caractères au moins.');
    await userEvent.clear(within(form).getByTestId('backup-passphrase'));
    await userEvent.type(within(form).getByTestId('backup-passphrase'), 'une phrase longue');
    await userEvent.type(within(form).getByTestId('backup-again'), 'une phrase longu');
    expect(form).toHaveTextContent('Les deux phrases diffèrent.');
    expect(confirm).toBeDisabled();
    await userEvent.type(within(form).getByTestId('backup-again'), 'e');
    await userEvent.click(within(form).getByTestId('backup-projects'));
    expect(form).toHaveTextContent('le travail pas encore poussé est perdu');
    await userEvent.click(confirm);

    const done = await within(group).findByTestId('backup-done');
    expect(done).toHaveTextContent('Sauvegarde enregistrée : /home/me/escouade-travail.escouade-backup');
    expect(done).toHaveTextContent('12 fichiers archivés.');
    expect(done).toHaveTextContent('1 fichier changeait pendant sa lecture : home/.escouade/state.json.');
    expect(b.called('server_backup_start')[0]?.args).toEqual({ projects: false });
    expect(b.called('backup_seal_open')[0]?.args).toMatchObject({
      path: '/home/me/escouade-travail.escouade-backup',
      passphrase: 'une phrase longue',
      server: 'Travail',
      version: '2.3.0',
    });
    expect(b.called('backup_seal_write')).toHaveLength(2);
    expect(b.called('backup_seal_finish')[0]?.args).toEqual({ handle: 'h1', keep: true });
    expect(b.called('server_backup_end')[0]?.args).toEqual({ id: 'b1', saved: true });
    // The passphrase is no longer in the page.
    expect(within(group).queryByTestId('backup-passphrase')).toBeNull();
  });

  it('cancelled in the dialog « Enregistrer sous », asks nothing of the server', async () => {
    before = setPoste(testPoste({ saves: [null] }));
    server(true);
    const b = backend([]);
    render(SettingsModal, { page: 'general' });
    const group = await screen.findByTestId('server-backup');
    await userEvent.click(within(group).getByTestId('backup-start'));
    await userEvent.type(await within(group).findByTestId('backup-passphrase'), 'une phrase longue');
    await userEvent.type(within(group).getByTestId('backup-again'), 'une phrase longue');
    await userEvent.click(within(group).getByTestId('backup-confirm'));
    await vi.waitFor(() => expect(b.called('server_overview').length).toBeGreaterThan(0));
    expect(b.called('server_backup_start')).toHaveLength(0);
    expect(b.called('backup_seal_open')).toHaveLength(0);
    expect(within(group).getByRole('alertdialog')).toBeInTheDocument();
  });

  it('says a refusal of the server', async () => {
    before = setPoste(testPoste({ saves: ['/home/me/x.escouade-backup'] }));
    server(true);
    const b = fakeBackend({
      server_overview: () => OVERVIEW,
      server_logs: () => ({ lines: [], more: false }),
      server_update_state: () => null,
      backup_seal_open: () => 'h1',
      backup_seal_finish: () => null,
      server_backup_start: () => {
        throw 'Seul un poste appairé administre le serveur : pas un téléphone.';
      },
    });
    render(SettingsModal, { page: 'general' });
    const group = await screen.findByTestId('server-backup');
    await userEvent.click(within(group).getByTestId('backup-start'));
    await userEvent.type(await within(group).findByTestId('backup-passphrase'), 'une phrase longue');
    await userEvent.type(within(group).getByTestId('backup-again'), 'une phrase longue');
    await userEvent.click(within(group).getByTestId('backup-confirm'));
    expect(await within(group).findByTestId('backup-failed')).toHaveTextContent('Sauvegarde échouée : Seul un poste appairé');
    // The file begun on this computer is removed.
    expect(b.called('backup_seal_finish')[0]?.args).toEqual({ handle: 'h1', keep: false });
  });

  it('opens a backup into its archive, on this computer', async () => {
    before = setPoste(testPoste({ picks: ['/home/me/escouade-travail.escouade-backup'], saves: ['/home/me/escouade-travail.tar.gz'] }));
    server(true);
    const b = backend([]);
    render(SettingsModal, { page: 'general' });
    const group = await screen.findByTestId('server-backup');
    await userEvent.click(within(group).getByTestId('backup-open'));
    await userEvent.type(await within(group).findByTestId('backup-open-passphrase'), 'une phrase longue{Enter}');
    expect(await within(group).findByTestId('backup-opened')).toHaveTextContent('Archive ouverte : /home/me/escouade-travail.tar.gz');
    expect(b.called('backup_unseal')[0]?.args).toEqual({
      from: '/home/me/escouade-travail.escouade-backup',
      to: '/home/me/escouade-travail.tar.gz',
      passphrase: 'une phrase longue',
    });
  });

  it('is not on this computer’s own space', async () => {
    before = setPoste(testPoste());
    server(false);
    backend([]);
    render(SettingsModal, { page: 'general' });
    await vi.waitFor(() => expect(screen.getAllByRole('switch').length).toBeGreaterThan(0));
    expect(screen.queryByTestId('server-backup')).toBeNull();
  });
});

describe('Réglages › Serveurs: a backup opened for a server that is gone', () => {
  let before: Poste;
  beforeEach(() => {
    setLang('fr');
    resetApp();
  });
  afterEach(() => {
    cleanup();
    setPoste(before);
  });

  it('opens a backup from this computer’s own space', async () => {
    before = setPoste(testPoste({ picks: ['/home/me/vieux.escouade-backup'], saves: ['/home/me/vieux.tar.gz'] }));
    server(false);
    const b = fakeBackend({
      servers_list: () => ({ servers: [], tokensInFile: false }),
      backup_unseal: () => {
        throw 'Phrase de passe fausse, ou fichier abîmé : rien n’a été ouvert.';
      },
    });
    app.modal = { kind: 'settings', page: 'servers' };
    render(SettingsModal, { page: 'servers' });
    const group = await screen.findByTestId('servers-backups');
    expect(group).toHaveTextContent('Sauvegardes d’un serveur');
    await userEvent.click(within(group).getByTestId('backup-open'));
    await userEvent.type(within(group).getByTestId('backup-open-passphrase'), 'pas la bonne{Enter}');
    expect(await within(group).findByRole('alert')).toHaveTextContent('Phrase de passe fausse');
    expect(b.called('backup_unseal')[0]?.args).toMatchObject({ from: '/home/me/vieux.escouade-backup', to: '/home/me/vieux.tar.gz' });
  });
});

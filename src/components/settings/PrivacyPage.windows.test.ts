import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { app } from '../../lib/state.svelte';
import { fakeBackend, project, resetApp } from '../../test/ipc';
import SettingsModal from '../modals/SettingsModal.svelte';

vi.mock('../../lib/terminals', () => ({ launchLog: () => ({}), disposeLog() {} }));
vi.mock('../../lib/platform', async (original) => ({ ...(await original<object>()), IS_WINDOWS: true }));

// SEC-08: under Windows, « Projet privé » says what its fence is: an instruction to the harness, not a partition.
describe('PrivacyPage under Windows', () => {
  beforeEach(() => {
    resetApp({ projects: [project()] });
    app.modal = { kind: 'settings' };
    fakeBackend();
  });

  it('says the fence is an instruction to the harness', () => {
    render(SettingsModal, { page: 'privacy', projectId: 'p1' });
    const desc = screen.getByText(/^Les agents des autres projets ne le voient pas/);
    expect(desc).toHaveTextContent(
      'Sous Windows, la clôture d’un agent est une consigne donnée à son harness, pas un cloisonnement du système',
    );
    expect(desc).not.toHaveTextContent('activé par toi');
  });
  // SEC-02 (ESC-590): a private project says a third party's harness is not launched there.
  it('says, for a private project, that a third party’s harness can’t guarantee its fence', () => {
    resetApp({ projects: [project({ private: true })] });
    app.modal = { kind: 'settings' };
    render(SettingsModal, { page: 'privacy', projectId: 'p1' });
    expect(screen.getByTestId('private-third-party')).toHaveTextContent(
      'Un harness d’un plugin tiers ne peut pas garantir la clôture d’un projet privé : tant qu’il en existe un sur ce poste, il n’est lancé dans aucun projet, et un agent qui en a un s’arrête.',
    );
  });

  // ESC-710 (W6): a Claude Code of WSL is fenced by its sandbox, which Escouade turns on: « Barrière », and what it cuts.
  describe('« Ses fichiers » of Claude Code', () => {
    const rows = () => within(screen.getByRole('list', { name: 'Ses fichiers' })).getAllByRole('listitem');
    const row = (name: string) => rows().find((r) => r.querySelector('.engine')?.textContent === name);
    const kind = (name: string) => row(name)?.querySelector('.kind')?.textContent;
    const privateOne = (sides: { wsl: boolean; native: boolean }) => {
      resetApp({ projects: [project({ private: true })] });
      app.modal = { kind: 'settings' };
      return fakeBackend({ claude_sides: () => sides });
    };

    it('says « Barrière » for a Claude Code of WSL, and what its sandbox cuts', async () => {
      const backend = privateOne({ wsl: true, native: false });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await waitFor(() => expect(kind('Claude Code (WSL)')).toBe('Barrière'));
      expect(backend.called('claude_sides')).toHaveLength(1);
      // No row of a Claude Code of Windows it does not have.
      expect(row('Claude Code')).toBeUndefined();
      expect(row('Claude Code (WSL)')).toHaveTextContent(
        'Escouade active son bac à sable pour un agent clôturé : toutes ses commandes se voient refuser ces chemins, sans repli hors du bac à sable, et l’interop vers cmd.exe et powershell.exe est fermée. Pour ses commandes, il coupe aussi le réseau hors des domaines permis, les sockets Unix (Docker, ssh-agent), un serveur qu’il lance (joignable du bac à sable seul) et l’écriture hors du dossier de l’agent et du .git de son dépôt. Le serveur MCP d’Escouade reste joignable, en réseau miroir de WSL. Il faut bubblewrap et socat dans la distribution : sans eux, Claude Code ne démarre pas.',
      );
    });

    it('keeps « Garde-fou » for a Claude Code of Windows, beside one of WSL', async () => {
      privateOne({ wsl: true, native: true });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await waitFor(() => expect(kind('Claude Code (WSL)')).toBe('Barrière'));
      expect(kind('Claude Code')).toBe('Garde-fou');
      expect(row('Claude Code')).toHaveTextContent(/^Claude Code Garde-fou Sous Windows : refusés à ses outils de fichiers/);
      expect(row('Claude Code')).toHaveTextContent('Escouade n’y active pas son bac à sable.');
    });

    it('is a « Garde-fou » alone when no Claude Code runs in WSL', async () => {
      const backend = privateOne({ wsl: false, native: true });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await waitFor(() => expect(backend.called('claude_sides')).toHaveLength(1));
      expect(kind('Claude Code')).toBe('Garde-fou');
      expect(row('Claude Code (WSL)')).toBeUndefined();
    });
  });

  it('says nothing of it for a project that is not private', () => {
    render(SettingsModal, { page: 'privacy', projectId: 'p1' });
    expect(screen.queryByTestId('private-third-party')).toBeNull();
  });

  // WB-5 (ESC-713): « Réparer la barrière », for a private project, its progress while it runs, then what it did.
  describe('« Réparer la barrière »', () => {
    it('repairs on a click, says where it is, then what it did', async () => {
      resetApp({ projects: [project({ private: true })] });
      app.modal = { kind: 'settings' };
      let done!: (r: { paths: number; objects: number; failed: string[] }) => void;
      const backend = fakeBackend({ barrier_repair: () => new Promise((r) => (done = r)) });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      const button = screen.getByTestId('repair-barrier');
      expect(button).toHaveTextContent('Réparer la barrière');
      expect(screen.getByText(/^Un fichier déplacé dans un dossier refusé depuis le même disque/)).toBeInTheDocument();
      await userEvent.click(button);
      expect(backend.called('barrier_repair')).toHaveLength(1);
      expect(button).toBeDisabled();
      app.barrierRepair = { path: 'C:\projets\client', done: 40, total: 120 };
      const progress = await screen.findByTestId('repair-progress');
      expect(progress).toHaveTextContent('40 sur 120 · C:\projets\client');
      expect(progress.querySelector('progress')).toHaveAttribute('max', '120');
      done({ paths: 3, objects: 120, failed: [] });
      await waitFor(() =>
        expect(screen.getByTestId('repair-done')).toHaveTextContent('3 dossiers refusés repris, 120 fichiers et dossiers parcourus.'),
      );
      expect(screen.queryByTestId('repair-progress')).toBeNull();
      expect(button).not.toBeDisabled();
    });

    it('is not offered for a project that is not private', () => {
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      expect(screen.queryByTestId('repair-barrier')).toBeNull();
    });
  });
});

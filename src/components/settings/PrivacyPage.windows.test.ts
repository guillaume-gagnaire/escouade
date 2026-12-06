import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import type { BarrierStatus } from '../../lib/types';
import { BARE_ENGINE, CLAUDE_ENGINE, CURSOR_ENGINE, fakeBackend, project, resetApp } from '../../test/ipc';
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

  // WB-6 (ESC-716): « Barrière » for Escouade's harnesses under native Windows only when the core says it holds for the
  // project, with what stays a guard; Copilot CLI not started; the barrier's refusal said with its gesture.
  describe('« Ses fichiers » behind the Windows barrier', () => {
    const rows = () => within(screen.getByRole('list', { name: 'Ses fichiers' })).getAllByRole('listitem');
    const row = (name: string) => rows().find((r) => r.querySelector('.engine')?.textContent === name);
    const kind = (name: string) => row(name)?.querySelector('.kind')?.textContent;
    const ALL: BarrierStatus['harnesses'] = (['claude', 'codex', 'opencode', 'copilot', 'cursor', 'vibe', 'agy', 'gemini'] as const).map(
      (id) => ({ id, kind: id === 'copilot' ? 'refused' : 'barrier' }),
    );
    const HOLDS: BarrierStatus = { applies: true, holds: true, refusal: null, takeOwnership: null, harnesses: ALL };
    const REFUSAL =
      'La barrière de « Projet privé » ne peut pas tenir sur E:\\app : son volume (exFAT) ne garde pas de droits d’accès. L’agent n’est pas lancé. Déplace le projet sur un volume NTFS, ou retire « Projet privé ».';
    const privateOne = (
      status: BarrierStatus | null | (() => BarrierStatus | null),
      sides = { wsl: false, native: true },
      more: Record<string, (args: unknown) => unknown> = {},
    ) => {
      resetApp({ projects: [project({ private: true })] });
      app.engines = [
        CLAUDE_ENGINE,
        { ...BARE_ENGINE, id: 'codex', name: 'Codex' },
        { ...BARE_ENGINE, id: 'copilot', name: 'Copilot CLI' },
        CURSOR_ENGINE,
      ];
      app.modal = { kind: 'settings' };
      return fakeBackend({
        claude_sides: () => sides,
        barrier_status: () => (typeof status === 'function' ? status() : status),
        ...more,
      });
    };

    it('says « Barrière » for each harness of Escouade when the core says it holds, with what stays a guard', async () => {
      const backend = privateOne(HOLDS);
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await waitFor(() => expect(kind('Claude Code')).toBe('Barrière'));
      expect(backend.called('barrier_status')[0].args).toEqual({ id: 'p1' });
      const behind =
        'Sous Windows, il tourne derrière la barrière du système, avec tout ce qu’il lance : Windows refuse ces chemins à toutes ses commandes, et il n’écrit que dans le dossier de l’agent, son dossier temporaire et le dossier de son compte.';
      expect(row('Claude Code')).toHaveTextContent(
        `${behind} Reste un garde-fou : ce que Claude Code tient lui-même pour tous les projets dans le dossier de son compte (.claude.json, history.jsonl, file-history, todos…), refusé à ses outils seulement.`,
      );
      expect(kind('Codex')).toBe('Barrière');
      expect(row('Codex')).toHaveTextContent('car sous la barrière Codex tourne sans son propre bac à sable');
      expect(kind('Cursor CLI')).toBe('Barrière');
      expect(row('Cursor CLI')).toHaveTextContent('Son dossier de configuration est à l’agent');
      // Copilot CLI, not started under it.
      expect(kind('Copilot CLI')).toBe('Pas lancé');
      expect(row('Copilot CLI')).toHaveTextContent('Copilot CLI n’est lancé dans aucun projet');
      // SEC-08 revised: a command gets around only what stays a guard; one Windows account per client, one more separation.
      const desc = screen.getByText(/^Les agents des autres projets ne le voient pas/);
      expect(desc).toHaveTextContent(
        'Sous Windows, les agents des harness d’Escouade tournent derrière une barrière du système : Windows refuse à toutes leurs commandes les dossiers des autres projets. Seul ce qui reste un garde-fou (les fichiers qu’un harness tient lui-même pour tous les projets) est une consigne qu’une commande peut contourner. Pour séparer deux clients, un compte Windows par client reste une séparation de plus',
      );
      expect(desc).not.toHaveTextContent('pas un cloisonnement du système');
      // What it does not close, and the entry of the Security tab.
      expect(screen.getByText(/^La barrière ne ferme ni le presse-papiers/)).toHaveTextContent('« Compte inconnu (S-1-9-…) »');
      expect(screen.queryByText(/^Une barrière pour tous les harness demanderait un compte système/)).toBeNull();
      expect(screen.queryByTestId('barrier-refused')).toBeNull();
      // Never the W8 line for a project already private.
      expect(screen.queryByTestId('barrier-on')).toBeNull();
    });

    it('keeps the guards, and says why with the gesture, when the barrier can’t hold', async () => {
      privateOne({ ...HOLDS, holds: false, refusal: REFUSAL });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await waitFor(() =>
        expect(screen.getByTestId('barrier-refused')).toHaveTextContent(`La barrière ne tient pas pour ce projet. ${REFUSAL}`),
      );
      expect(kind('Claude Code')).toBe('Garde-fou');
      expect(row('Codex')).toHaveTextContent('Son bac à sable les refuse à toutes ses commandes');
      expect(screen.getByText(/^Une barrière pour tous les harness demanderait un compte système/)).toBeInTheDocument();
    });

    // ESC-82: a folder of the Administrators group: the right words, and « Prendre la propriété » after the user's consent.
    it('offers « Prendre la propriété » for a folder of the Administrators group, and does it only once agreed', async () => {
      const OWNED =
        'La barrière de « Projet privé » ne peut pas tenir sur C:\\app : son propriétaire est le groupe Administrateurs (il a été créé depuis une fenêtre en administrateur), pas ton compte, et Escouade ne tourne pas en administrateur. L’agent n’est pas lancé. « Prendre la propriété » (sous « Ses fichiers » du projet) te le rend, ou retire « Projet privé ».';
      let status: BarrierStatus = { ...HOLDS, holds: false, refusal: OWNED, takeOwnership: 'C:\\app' };
      const backend = privateOne(() => status, undefined, {
        barrier_take_ownership: () => {
          status = HOLDS;
          return null;
        },
      });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await waitFor(() => expect(screen.getByTestId('barrier-refused')).toHaveTextContent(OWNED));
      const button = screen.getByTestId('take-ownership');
      expect(button).toHaveTextContent('Prendre la propriété');
      await userEvent.click(button);
      // Asked first: nothing done until agreed; cancelled, nothing done.
      expect(screen.getByTestId('take-ownership-confirm')).toHaveTextContent(
        'Escouade fera de ton compte le propriétaire de C:\\app, à la place du groupe Administrateurs. Seul le propriétaire change : les droits d’accès du dossier et ce qu’il contient restent tels quels.',
      );
      expect(backend.called('barrier_take_ownership')).toHaveLength(0);
      await userEvent.click(screen.getByRole('button', { name: 'Annuler' }));
      expect(screen.queryByTestId('take-ownership-confirm')).toBeNull();
      expect(backend.called('barrier_take_ownership')).toHaveLength(0);
      // Agreed: done for that folder, the barrier asked again.
      await userEvent.click(screen.getByTestId('take-ownership'));
      const dialog = screen.getByTestId('take-ownership-confirm').closest('[role="dialog"]') as HTMLElement;
      await userEvent.click(within(dialog).getByRole('button', { name: 'Prendre la propriété' }));
      expect(backend.called('barrier_take_ownership')[0].args).toEqual({ id: 'p1', path: 'C:\\app' });
      await waitFor(() =>
        expect(screen.getByTestId('ownership-taken')).toHaveTextContent(
          'C:\\app est à ton compte : la barrière y tiendra au prochain lancement d’un agent.',
        ),
      );
      expect(screen.queryByTestId('barrier-refused')).toBeNull();
      expect(screen.queryByTestId('take-ownership')).toBeNull();
      await waitFor(() => expect(kind('Claude Code')).toBe('Barrière'));
    });

    it('offers nothing to take for a refusal of another kind', async () => {
      privateOne({ ...HOLDS, holds: false, refusal: REFUSAL });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await screen.findByTestId('barrier-refused');
      expect(screen.queryByTestId('take-ownership')).toBeNull();
    });

    it('is never « Barrière » where the core says it does not apply', async () => {
      const backend = privateOne({ applies: false, holds: false, refusal: null, takeOwnership: null, harnesses: [] });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await waitFor(() => expect(backend.called('barrier_status')).toHaveLength(1));
      expect(kind('Claude Code')).toBe('Garde-fou');
      expect(kind('Copilot CLI')).toBe('Garde-fou');
      expect(screen.getByText(/^Les agents des autres projets ne le voient pas/)).toHaveTextContent('pas un cloisonnement du système');
    });

    it('keeps the barrier of a Claude Code of Windows beside one of WSL', async () => {
      privateOne(HOLDS, { wsl: true, native: true });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      await waitFor(() => expect(kind('Claude Code (WSL)')).toBe('Barrière'));
      await waitFor(() => expect(kind('Claude Code')).toBe('Barrière'));
      expect(row('Claude Code')).not.toHaveTextContent('Escouade n’y active pas son bac à sable');
    });

    it('is said in English', async () => {
      setLang('en');
      privateOne(HOLDS);
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
      const list = () => within(screen.getByRole('list', { name: 'Its files' })).getAllByRole('listitem');
      const en = (name: string) => list().find((r) => r.querySelector('.engine')?.textContent === name);
      await waitFor(() => expect(en('Claude Code')?.querySelector('.kind')).toHaveTextContent('Barrier'));
      expect(en('Claude Code')).toHaveTextContent('On Windows, it runs behind the system’s barrier, with all it starts');
      expect(en('Copilot CLI')?.querySelector('.kind')).toHaveTextContent('Not started');
      expect(screen.getByText(/^The barrier closes neither the clipboard/)).toHaveTextContent('“Unknown account (S-1-9-…)”');
    });
  });

  // W8 (WB-6): switched on here, the line said once, with the pose's progress; nothing to agree to apart.
  describe('« Projet privé » switched on under Windows', () => {
    const LINE =
      'Sous Windows, Escouade pose sur les dossiers des projets une règle de refus pour les agents des autres projets, et une étiquette d’intégrité basse là où ses agents écrivent.';
    const open = (status: BarrierStatus) => {
      resetApp({ projects: [project()] });
      app.modal = { kind: 'settings' };
      app.barrierPose = {};
      fakeBackend({ barrier_status: () => status });
      render(SettingsModal, { page: 'privacy', projectId: 'p1' });
    };
    const HOLDS: BarrierStatus = {
      applies: true,
      holds: true,
      refusal: null,
      takeOwnership: null,
      harnesses: [{ id: 'claude', kind: 'barrier' }],
    };

    it('says its line once, then the pose as it goes, then its end', async () => {
      open(HOLDS);
      await fireEvent.click(screen.getByRole('switch', { name: 'Projet privé' }));
      const said = await screen.findByTestId('barrier-on');
      expect(said).toHaveTextContent(LINE);
      expect(within(said).queryByRole('button')).toBeNull();
      app.barrierPose = { p1: { path: null, done: 0, total: 0, finished: false, refusal: null } };
      await waitFor(() => expect(said).toHaveTextContent('Pose de la règle…'));
      app.barrierPose = { p1: { path: 'C:\\app', done: 1200, total: 48000, finished: false, refusal: null } };
      await waitFor(() => expect(said).toHaveTextContent('Pose de la règle : 1200 sur 48000 éléments'));
      expect(said.querySelector('progress')).toHaveAttribute('max', '48000');
      app.barrierPose = { p1: { path: null, done: 0, total: 0, finished: true, refusal: null } };
      await waitFor(() => expect(said).toHaveTextContent('Règle posée.'));
      // Switched off: gone; on again, said again.
      await fireEvent.click(screen.getByRole('switch', { name: 'Projet privé' }));
      expect(screen.queryByTestId('barrier-on')).toBeNull();
    });

    it('says nothing of it where the barrier does not apply', async () => {
      open({ applies: false, holds: false, refusal: null, takeOwnership: null, harnesses: [] });
      await fireEvent.click(screen.getByRole('switch', { name: 'Projet privé' }));
      await screen.findByTestId('private-third-party');
      expect(screen.queryByTestId('barrier-on')).toBeNull();
    });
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

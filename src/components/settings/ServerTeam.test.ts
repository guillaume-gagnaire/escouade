// The server enters the team as a machine, and its team's Overseer, without a terminal (ESC-34): on a server's space,
// Réglages › Général has « L'équipe de … » (the code, the name, a confirmation, the six words) and Réglages › Overseer
// has « Overseer d'équipe de … » (on, off, stopped, its harness and its model, what it does); never on this computer's
// own space.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import { BARE_ENGINE, CLAUDE_ENGINE, fakeBackend, resetApp, usableEngines } from '../../test/ipc';
import SettingsModal from '../modals/SettingsModal.svelte';
import ServerTeam from './ServerTeam.svelte';
import ServerTeamOverseer from './ServerTeamOverseer.svelte';

vi.mock('../../lib/terminals', () => ({ launchLog: () => ({}), disposeLog() {} }));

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

const WORDS = ['ancre', 'balise', 'cobalt', 'dune', 'érable', 'falaise'];

function server(on: boolean) {
  connection.server = on ? TRAVAIL : null;
  connection.state = on ? 'open' : 'local';
}

interface OverseerState {
  enabled: boolean;
  stopped: boolean;
  engine: string;
  model: string;
  text: string;
}

/** A server that keeps its team's Overseer as `escouade-server team overseer` does. */
function overseerBackend(start: Partial<OverseerState> = {}) {
  let s: OverseerState = {
    enabled: false,
    stopped: false,
    engine: 'claude',
    model: 'haiku',
    text: 'Overseer d’équipe : éteint.',
    ...start,
  };
  return fakeBackend({
    server_update_state: () => null,
    server_overview: () => null,
    server_logs: () => ({ lines: [], more: false }),
    server_team_overseer: () => s,
    server_team_overseer_set: (a: { what: string; engine?: string; model?: string }) => {
      if (a.what === 'on') s = { ...s, enabled: true, stopped: false, engine: a.engine!, model: a.model! };
      if (a.what === 'off') s = { ...s, enabled: false };
      if (a.what === 'stop') s = { ...s, stopped: true };
      s.text = s.enabled ? 'Overseer d’équipe : allumé.\n\nACME : tient le bail' : 'Overseer d’équipe : éteint.';
      return s;
    },
  });
}

describe('Réglages of a server: the team’s machine and its Overseer (ESC-34)', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
  });
  afterEach(() => {
    cleanup();
    server(false);
  });

  it('enters the team by the administrator’s code, after a confirmation, and shows the six words', async () => {
    server(true);
    let asks = 0;
    const backend = fakeBackend({
      server_team_pair: () => 'r1',
      server_team_pair_answer: () => (++asks < 2 ? null : { id: 'r1', team: 'ACME', words: WORDS, error: null }),
    });
    render(ServerTeam, { name: 'Travail', every: 10 });
    const group = screen.getByTestId('server-team');
    expect(group).toHaveTextContent('L’équipe de Travail');
    expect(group).toHaveTextContent('« Inscrire une machine de l’équipe »');
    const enter = within(group).getByRole('button', { name: 'Entrer dans l’équipe…' });
    expect(enter).toBeDisabled();
    await userEvent.type(within(group).getByLabelText('Serveur d’équipe'), 'team.acme.fr');
    await userEvent.type(within(group).getByLabelText('Code'), 'K7Q4M2XZ');
    const name = within(group).getByLabelText('Nom de l’équipe sur ce serveur');
    expect(name).toHaveValue('');
    await userEvent.clear(name);
    await userEvent.type(name, 'ACME');

    // Nothing goes before the confirmation.
    await userEvent.click(enter);
    const dialog = within(group).getByRole('alertdialog', { name: 'Faire entrer Travail dans l’équipe ?' });
    expect(dialog).toHaveTextContent('team.acme.fr');
    expect(backend.called('server_team_pair')).toHaveLength(0);
    await userEvent.click(within(dialog).getByRole('button', { name: 'Annuler' }));
    expect(within(group).queryByRole('alertdialog')).toBeNull();
    await userEvent.click(enter);
    await userEvent.click(within(group).getByRole('button', { name: 'Entrer' }));
    expect(backend.called('server_team_pair')[0]?.args).toEqual({ server: 'team.acme.fr', code: 'K7Q4M2XZ', name: 'ACME' });

    const words = await within(group).findByTestId('server-team-words');
    expect(words).toHaveTextContent('Demande envoyée à l’équipe « ACME ».');
    expect(words).toHaveTextContent(WORDS.join(' '));
    expect(words).toHaveTextContent('puis clique sur « Mots identiques »');
    expect(backend.called('server_team_pair_answer').every((c) => c.args.id === 'r1')).toBe(true);
    // The code is gone from its field: it served once.
    expect(within(group).getByLabelText('Code')).toHaveValue('');
  });

  it('says the server’s refusal, and gives up waiting on « Annuler »', async () => {
    server(true);
    const backend = fakeBackend({
      server_team_pair: () => 'r2',
      server_team_pair_answer: () => ({ id: 'r2', team: null, words: [], error: 'Ce code n’est pas le bon.' }),
    });
    render(ServerTeam, { name: 'Travail', every: 10 });
    const group = screen.getByTestId('server-team');
    await userEvent.type(within(group).getByLabelText('Serveur d’équipe'), 'team.acme.fr');
    await userEvent.type(within(group).getByLabelText('Code'), 'XXXX');
    await userEvent.click(within(group).getByRole('button', { name: 'Entrer dans l’équipe…' }));
    await userEvent.click(within(group).getByRole('button', { name: 'Entrer' }));
    expect(await within(group).findByRole('alert')).toHaveTextContent('Refusé : Ce code n’est pas le bon.');
    expect(within(group).queryByTestId('server-team-words')).toBeNull();

    // A server that waits: « Annuler » drops the request.
    cleanup();
    const waits = fakeBackend({ server_team_pair: () => 'r3', server_team_pair_answer: () => null, server_team_pair_cancel: () => null });
    render(ServerTeam, { name: 'Travail', every: 10 });
    const again = screen.getByTestId('server-team');
    await userEvent.type(within(again).getByLabelText('Serveur d’équipe'), 'team.acme.fr');
    await userEvent.type(within(again).getByLabelText('Code'), 'K7Q4M2XZ');
    await userEvent.click(within(again).getByRole('button', { name: 'Entrer dans l’équipe…' }));
    await userEvent.click(within(again).getByRole('button', { name: 'Entrer' }));
    const waiting = await within(again).findByTestId('server-team-waiting');
    expect(waiting).toHaveTextContent('En attente de l’administrateur…');
    expect(within(again).getByLabelText('Code')).toBeDisabled();
    await userEvent.click(within(waiting).getByRole('button', { name: 'Annuler' }));
    expect(waits.called('server_team_pair_cancel')[0]?.args).toEqual({ id: 'r3' });
    expect(within(again).queryByTestId('server-team-waiting')).toBeNull();
    expect(backend.called('server_team_pair_cancel')).toHaveLength(0);
  });

  it('turns the team’s Overseer on with its harness and model, stops it, turns it off, each confirmed', async () => {
    server(true);
    app.engines = [CLAUDE_ENGINE, BARE_ENGINE];
    usableEngines('claude', 'codex');
    const backend = overseerBackend();
    render(ServerTeamOverseer, { name: 'Travail' });
    const group = await screen.findByTestId('server-team-overseer');
    expect(group).toHaveTextContent('Overseer d’équipe de Travail');
    expect(within(group).getByTestId('team-overseer-state')).toHaveTextContent('Éteint');
    expect(within(group).getByTestId('team-overseer-text')).toHaveTextContent('Overseer d’équipe : éteint.');
    expect(within(group).queryByRole('button', { name: 'Éteindre…' })).toBeNull();
    expect(within(group).getByLabelText('Modèle')).toHaveValue('haiku');

    await userEvent.click(within(group).getByRole('button', { name: 'Allumer…' }));
    const on = within(group).getByRole('alertdialog', { name: 'Allumer l’Overseer d’équipe sur Travail ?' });
    expect(on).toHaveTextContent('haiku');
    expect(backend.called('server_team_overseer_set')).toHaveLength(0);
    await userEvent.click(within(on).getByRole('button', { name: 'Allumer' }));
    await vi.waitFor(() => expect(within(group).getByTestId('team-overseer-state')).toHaveTextContent('Allumé'));
    expect(backend.called('server_team_overseer_set')[0]?.args).toEqual({ what: 'on', engine: 'claude', model: 'haiku' });
    expect(within(group).getByTestId('team-overseer-text')).toHaveTextContent('ACME : tient le bail');

    // Stopped without the server: it says so, and « Allumer… » starts it again.
    await userEvent.click(within(group).getByRole('button', { name: 'Arrêter…' }));
    const stop = within(group).getByRole('alertdialog', { name: 'Arrêter l’Overseer d’équipe ?' });
    await userEvent.click(within(stop).getByRole('button', { name: 'Arrêter' }));
    await vi.waitFor(() => expect(within(group).getByTestId('team-overseer-state')).toHaveTextContent('Arrêté'));
    expect(backend.called('server_team_overseer_set').at(-1)?.args).toEqual({ what: 'stop' });
    expect(within(group).getByRole('button', { name: 'Allumer…' })).toBeEnabled();

    await userEvent.click(within(group).getByRole('button', { name: 'Éteindre…' }));
    const off = within(group).getByRole('alertdialog', { name: 'Éteindre l’Overseer d’équipe ?' });
    expect(off).toHaveTextContent('rend le bail');
    await userEvent.click(within(off).getByRole('button', { name: 'Éteindre' }));
    await vi.waitFor(() => expect(within(group).getByTestId('team-overseer-state')).toHaveTextContent('Éteint'));
    expect(backend.called('server_team_overseer_set').at(-1)?.args).toEqual({ what: 'off' });
    expect(within(group).queryByRole('button', { name: 'Éteindre…' })).toBeNull();
  });

  it('applies another harness to an Overseer that runs, and says a refusal', async () => {
    server(true);
    app.engines = [CLAUDE_ENGINE, BARE_ENGINE];
    usableEngines('claude', 'codex');
    const backend = overseerBackend({ enabled: true, text: 'Overseer d’équipe : allumé.' });
    render(ServerTeamOverseer, { name: 'Travail' });
    const group = await screen.findByTestId('server-team-overseer');
    expect(within(group).queryByRole('button', { name: 'Appliquer…' })).toBeNull();
    await userEvent.selectOptions(within(group).getByLabelText('Harness'), 'codex');
    await userEvent.click(within(group).getByRole('button', { name: 'Appliquer…' }));
    await userEvent.click(within(group).getByRole('button', { name: 'Allumer' }));
    await vi.waitFor(() => expect(backend.called('server_team_overseer_set')).toHaveLength(1));
    expect(backend.called('server_team_overseer_set')[0]?.args.engine).toBe('codex');

    cleanup();
    fakeBackend({
      server_team_overseer: () => {
        throw new Error('Seul un poste appairé administre le serveur : pas un téléphone.');
      },
    });
    render(ServerTeamOverseer, { name: 'Travail' });
    expect(await screen.findByRole('alert')).toHaveTextContent('Refusé : Error: Seul un poste appairé administre le serveur');
  });

  it('sits in Réglages › Général and › Overseer of a server’s space, never of this computer’s', async () => {
    server(true);
    overseerBackend();
    app.modal = { kind: 'settings', page: 'general' };
    render(SettingsModal, { page: 'general' });
    expect(await screen.findByTestId('server-team')).toHaveTextContent('L’équipe de Travail');
    cleanup();
    app.modal = { kind: 'settings', page: 'overseer' };
    render(SettingsModal, { page: 'overseer' });
    expect(await screen.findByTestId('server-team-overseer')).toBeInTheDocument();

    cleanup();
    server(false);
    const backend = overseerBackend();
    render(SettingsModal, { page: 'overseer' });
    await vi.waitFor(() => expect(screen.getAllByText(/Overseer/).length).toBeGreaterThan(0));
    expect(screen.queryByTestId('server-team-overseer')).toBeNull();
    expect(backend.called('server_team_overseer')).toHaveLength(0);
    cleanup();
    render(SettingsModal, { page: 'general' });
    await vi.waitFor(() => expect(screen.getAllByText(/Escouade/).length).toBeGreaterThan(0));
    expect(screen.queryByTestId('server-team')).toBeNull();
  });

  it('speaks English too', async () => {
    setLang('en');
    server(true);
    overseerBackend({ text: 'Team’s Overseer: off.' });
    render(ServerTeam, { name: 'Travail' });
    expect(screen.getByTestId('server-team')).toHaveTextContent('The team of Travail');
    cleanup();
    render(ServerTeamOverseer, { name: 'Travail' });
    const group = await screen.findByTestId('server-team-overseer');
    expect(group).toHaveTextContent('Team’s Overseer of Travail');
    expect(within(group).getByRole('button', { name: 'Turn on…' })).toBeInTheDocument();
  });
});

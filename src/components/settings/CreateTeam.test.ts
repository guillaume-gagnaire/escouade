// « Créer une équipe » in Réglages › Serveurs (MT-4, docs/TEAM-MULTI.md § 6.2, design/team-multi `creer`), with the head of
// the settings: the name and its plate, what comes next, no token; the refusals of the server said; the 24 words noted;
// the end, with the team code and an invitation.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { creating, openServers } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import { teams, type TeamView } from '../../lib/teams.svelte';
import { fill } from '../../test/fill';
import { fakeBackend, resetApp } from '../../test/ipc';
import SettingsModal from '../modals/SettingsModal.svelte';

const SIX = ['alpha', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot'];
const WORDS = Array.from({ length: 24 }, (_, i) => `mot${i + 1}`);
const ID = '00112233445566778899aabbccddeeff';

const team = (over: Partial<TeamView> = {}): TeamView => ({
  id: ID,
  name: 'Atlas',
  server: 'team.acme.fr',
  joined: true,
  role: 'admin',
  admins: 1,
  members: 1,
  epoch: 0,
  fingerprint: SIX,
  head: [],
  escrow: null,
  keysInFile: false,
  recoveryConfirmed: false,
  wordsPending: true,
  recoveryOutdated: false,
  recoveryStale: false,
  alarm: null,
  invitations: [],
  admissions: [],
  refusals: [],
  joinWords: [],
  snapshotAlerts: [],
  dropAlerts: [],
  nullAlerts: [],
  lastError: null,
  ...over,
});

const CODE_VIEW = {
  admin: true,
  name: 'Atlas',
  server: 'team.acme.fr',
  link: null,
  view: { holds: true, unreadable: false, code: null, ended: [] },
};

function backend(over: Record<string, (a: any) => unknown> = {}) {
  return fakeBackend({
    team_list: () => [],
    servers_view: () => ({ servers: [], active: null, tokensInFile: false, thisDevice: 'D' }),
    team_create: () => ({ team: team(), words: WORDS }),
    team_confirm_words: (a: { typed: [number, string][] }) => a.typed.every(([i, w]) => w === WORDS[i]),
    team_code: () => CODE_VIEW,
    ...over,
  });
}

function open() {
  openServers('create', 'team.acme.fr');
  render(SettingsModal, { props: { page: 'servers' } });
}

describe('« Créer une équipe » under its server', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    teams.list = [];
    teams.loaded = false;
  });
  afterEach(cleanup);

  it('says where, its first administrator, the plate of the name and the three steps; no token anywhere', async () => {
    const be = backend();
    open();
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Créer une équipe');
    expect(screen.getByText('Sur team.acme.fr. Tu en seras le premier administrateur.')).toBeInTheDocument();
    expect(screen.getByTestId('create-back')).toHaveTextContent(/Serveurs.*team\.acme\.fr/);
    const go = screen.getByRole('button', { name: 'Continuer' });
    expect(go).toBeDisabled();
    await fill(screen.getByLabelText('Nom de l’équipe'), 'atlas du nord');
    expect(screen.getByTestId('team-create-plaque')).toHaveTextContent(/^A$/);
    const steps = within(screen.getByRole('region', { name: 'Ensuite' })).getAllByRole('listitem');
    expect(steps.map((s) => s.querySelector('b')!.textContent)).toEqual(['Le nom', 'La clé de secours', 'Le code d’équipe']);
    expect(steps[0]).toHaveTextContent('Chiffré : team.acme.fr ne le voit pas.');
    expect(steps[0]).toHaveAttribute('aria-current', 'step');
    expect(screen.getByTestId('create-team').textContent).not.toMatch(/[Jj]eton/);
    await userEvent.click(go);
    expect(be.called('team_create')[0].args).toEqual({
      server: 'team.acme.fr',
      name: 'atlas du nord',
      escrowPublic: null,
      escrowHolder: null,
    });
  });

  it('a server that refuses is said, the name kept; « Annuler » goes back to the list', async () => {
    const refusal = 'Ce serveur ne te laisse pas créer d’équipe : demande l’accès à son propriétaire, ou installe ton propre serveur.';
    backend({
      team_create: () => {
        throw refusal;
      },
    });
    open();
    await fill(screen.getByLabelText('Nom de l’équipe'), 'Atlas');
    await userEvent.click(screen.getByRole('button', { name: 'Continuer' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(refusal);
    expect(screen.getByLabelText('Nom de l’équipe')).toHaveValue('Atlas');
    await userEvent.click(screen.getByRole('button', { name: 'Annuler' }));
    expect(creating.open).toBe(false);
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
  });

  it('shows the 24 words once, asks three of them back, then gives the team code or invites', async () => {
    const be = backend();
    open();
    await fill(screen.getByLabelText('Nom de l’équipe'), 'Atlas');
    await userEvent.click(screen.getByRole('button', { name: 'Continuer' }));
    // The words, numbered, and the team's six words for the same sheet (SR2-09: the recovery asks for both).
    const grid = await screen.findByRole('list', { name: 'La clé de secours' });
    expect(within(grid).getAllByRole('listitem')).toHaveLength(24);
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('La clé de secours');
    const sheet = screen.getByRole('group', { name: 'Les six mots de l’équipe' });
    for (const w of SIX) expect(within(sheet).getByText(w)).toBeInTheDocument();
    const next = screen.getByRole('button', { name: 'Continuer' });
    expect(next).toBeDisabled();
    await userEvent.click(screen.getByLabelText('J’ai noté les 24 mots et les six mots de l’équipe'));
    await userEvent.click(next);
    const inputs = screen.getAllByLabelText(/Mot n° \d+/);
    expect(inputs).toHaveLength(3);
    const asked = inputs.map((i) => Number(i.closest('label')!.textContent!.match(/\d+/)![0]) - 1);
    await fill(inputs[0], 'faux');
    await fill(inputs[1], WORDS[asked[1]]);
    await fill(inputs[2], WORDS[asked[2]]);
    await userEvent.click(screen.getByRole('button', { name: 'Confirmer' }));
    expect(await screen.findByText('Mots incorrects. Vérifie ta copie.')).toBeInTheDocument();
    await fill(inputs[0], WORDS[asked[0]]);
    be.calls.length = 0;
    await userEvent.click(screen.getByRole('button', { name: 'Confirmer' }));
    expect(be.called('team_confirm_words')[0].args).toEqual({ team: ID, typed: asked.map((p) => [p, WORDS[p]]) });
    // The end: the six words, a second administrator advised, the code in place, or a person invited.
    expect(await screen.findByRole('heading', { level: 1, name: 'L’équipe est prête' })).toBeInTheDocument();
    for (const w of SIX) expect(screen.getByText(w)).toBeInTheDocument();
    expect(screen.getByText(/Invite un second administrateur/)).toBeInTheDocument();
    expect(screen.queryByTestId('team-code')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Donner le code d’équipe' }));
    expect(await screen.findByTestId('team-code')).toBeInTheDocument();
    expect(be.called('team_code')[0].args).toEqual({ team: ID });
    await userEvent.click(screen.getByRole('button', { name: 'Inviter une personne' }));
    expect(app.modal).toEqual({ kind: 'team', step: 'invite', teamId: ID });
  });

  it('adds an escrow key made here, its secret shown once for its holder', async () => {
    const be = backend({
      team_escrow_new: (a: { holder: string }) => ({
        public: 'escouade-escrow-team:2:PUB.ANC',
        secret: 'escouade-escrow-secret:1:SEC',
        holder: a.holder,
      }),
    });
    open();
    await fill(screen.getByLabelText('Nom de l’équipe'), 'Atlas');
    await userEvent.click(screen.getByLabelText('Ajouter une clé de séquestre de l’organisation'));
    expect(screen.getByText(/L’organisation pourra lire tout le contenu. Chaque membre en est informé/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Continuer' })).toBeDisabled();
    await fill(screen.getByLabelText('Qui la détient'), 'le RSSI');
    await userEvent.click(screen.getByRole('button', { name: 'Créer la paire ici' }));
    expect(await screen.findByText('escouade-escrow-secret:1:SEC')).toBeInTheDocument();
    expect(screen.getByLabelText('Sa moitié pour l’équipe')).toHaveValue('escouade-escrow-team:2:PUB.ANC');
    await userEvent.click(screen.getByRole('button', { name: 'Continuer' }));
    expect(be.called('team_create')[0].args).toMatchObject({ escrowPublic: 'escouade-escrow-team:2:PUB.ANC', escrowHolder: 'le RSSI' });
  });
});

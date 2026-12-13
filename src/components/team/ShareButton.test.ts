import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import { teamShareRuns, type FollowUps, type ShareDone } from '../../lib/team-share.svelte';
import { teams, type TeamView } from '../../lib/teams.svelte';
import type { Project } from '../../lib/types';
import { fakeBackend, project, resetApp, ticket } from '../../test/ipc';
import { ACME, sharePreview } from '../../test/team-share';
import ProjectTile from '../ProjectTile.svelte';
import TitleBar from '../TitleBar.svelte';
import ShareButton from './ShareButton.svelte';

// « Partager » in the title bar (TU-4, direction C of docs/TEAM-UX.md): the button in its states (no team, a project of
// this device, shared, a member), read from this device alone; its bubble (the line of what goes, the detail, what
// stops it), the four steps as they go, the taking up after a stop, what is left after (commit, `git rm`), « Inviter »,
// the keyboard; and the plate of the team on the project's tile.

const BOARD = 'dd'.repeat(16);
const team = (over: Partial<TeamView> = {}) =>
  ({ id: ACME, name: 'Acme', server: 'team.acme.fr', joined: true, role: 'admin', members: 5, ...over }) as TeamView;
const FACT = project({ id: 'p1', name: 'facturation' });
const SHARED: Project = { ...FACT, team: ACME, teamProject: BOARD };
const FOLLOW: FollowUps = {
  commit: {
    path: '.escouade.yml',
    new: false,
    diff: 'diff --git a/.escouade.yml b/.escouade.yml\n--- a/.escouade.yml\n+++ b/.escouade.yml\n@@ -1 +1,4 @@\n harness: claude\n+team:\n+  server: https://team.acme.fr\n',
  },
  remove: {
    folder: '.escouade/tickets',
    tracked: ['.escouade/tickets/a.yml', '.escouade/tickets/b.yml'],
    command: 'git rm -r -- .escouade/tickets',
  },
};
const done = (): ShareDone => ({
  project: SHARED,
  item: 'ee'.repeat(16),
  steps: [],
  poured: { imported: 1, already: 0, locals: 1, files: ['a.yml'], folder: '.escouade/tickets', docs: [] },
  followUps: FOLLOW,
});

function setUp(p: Project = FACT, list: TeamView[] = [team()]) {
  resetApp({
    projects: [p],
    tickets: [ticket({ id: 'a', team: { holder: { name: 'Claire Martin', mine: false }, writtenBy: [] } as never })],
  });
  app.settings = { ...app.settings, userName: 'Léa Moreau' };
  teams.list = list;
  teams.loaded = true;
}

const open = () => userEvent.click(screen.getByTestId('share-button'));

describe('« Partager » in the title bar (TU-4)', () => {
  beforeEach(() => {
    setLang('fr');
    app.modal = null;
    teamShareRuns.clear('p1');
  });

  it('is no button on a device of no team, nor while it waits to be let in', () => {
    fakeBackend();
    setUp(FACT, []);
    render(ShareButton, { project: FACT });
    expect(screen.queryByTestId('share-button')).toBeNull();
    teams.list = [team({ joined: false, role: 'none' })];
    expect(screen.queryByTestId('share-button')).toBeNull();
  });

  it('says « Partager » for a project of this device, and the team and its faces once shared, without the server', async () => {
    const b = fakeBackend();
    setUp();
    const { rerender } = render(ShareButton, { project: FACT });
    const button = screen.getByTestId('share-button');
    expect(button).toHaveTextContent('Partager');
    expect(button).toHaveAttribute('data-state', 'share');
    expect(button).toHaveAccessibleName('Partager facturation');
    await rerender({ project: SHARED });
    expect(button).toHaveAttribute('data-state', 'shared');
    expect(button).toHaveTextContent('Acme');
    expect(button).toHaveAccessibleName('facturation est partagé avec Acme');
    // Léa first, then Claire, who holds a ticket of the team; the other three members counted.
    expect(within(button).getByTestId('faces')).toHaveTextContent(/^LM\s*CM\s*\+3$/);
    // Nothing asked of the backend to say it.
    expect(b.calls.map((c) => c.cmd)).toEqual([]);
  });

  it('opens its bubble: « Rien que toi », the team, « Partager avec Acme » and the line of what goes and what stays', async () => {
    const b = fakeBackend({ team_share_preview: () => sharePreview() });
    setUp();
    render(ShareButton, { project: FACT });
    await open();
    const bubble = await screen.findByRole('dialog', { name: 'Partager facturation' });
    expect(b.called('team_share_preview')[0]?.args).toEqual({ project: 'p1', team: ACME });
    expect(bubble).toHaveTextContent('Rien que toi · pour l’instant');
    expect(bubble).toHaveTextContent('Acme · team.acme.fr');
    expect(bubble).toHaveTextContent(
      'Part chez Acmeles tickets et la mémoire partagée, chiffrés sur ce poste. Reste icile code et la spec (ils restent dans Git), les conversations, les comptes, les pièces jointes.',
    );
    expect(await within(bubble).findByRole('button', { name: 'Partager avec Acme' })).toBeEnabled();
    expect(within(bubble).getByRole('button', { name: 'Ouvrir Acme' })).toBeInTheDocument();
  });

  it('chooses the team when this device is in several', async () => {
    const b = fakeBackend({ team_share_preview: (a) => sharePreview({ team: a.team, teamName: a.team === ACME ? 'Acme' : 'Globex' }) });
    setUp(FACT, [team(), team({ id: 'bb'.repeat(16), name: 'Globex', server: 'team.globex.io' })]);
    render(ShareButton, { project: FACT });
    await open();
    const select = await screen.findByRole('combobox', { name: 'Équipe' });
    await userEvent.selectOptions(select, 'bb'.repeat(16));
    await screen.findByRole('button', { name: 'Partager avec Globex' });
    expect(b.called('team_share_preview').map((c) => c.args.team)).toEqual([ACME, 'bb'.repeat(16)]);
  });

  it('« Voir le détail » shows the four steps, the address read and the choice between the remotes, what is poured checked, who has access', async () => {
    const remotes = sharePreview().repos[0].remotes;
    const two = sharePreview({
      repos: [
        {
          folder: '',
          address: remotes[0].url,
          remotes: [...remotes, { ...remotes[0], name: 'github', url: 'https://github.com/acme/facturation.git', scheme: 'https' }],
        },
      ],
    });
    const b = fakeBackend({ team_share_preview: () => two, team_share: () => done() });
    setUp();
    render(ShareButton, { project: FACT });
    await open();
    await userEvent.click(await screen.findByTestId('share-detail'));
    const detail = screen.getByRole('dialog', { name: 'Partager facturation : le détail' });
    const steps = within(detail)
      .getAllByRole('listitem')
      .filter((li) => li.classList.contains('prow'));
    expect(steps.map((s) => s.querySelector('b')?.textContent)).toEqual([
      'Ajouter à la liste de l’équipe Acme',
      'Rattacher le projet',
      'Inscrire le Kanban',
      'Verser',
    ]);
    expect(steps[1]).toHaveTextContent('La clé team s’ajoute à .escouade.yml. Tu la commites.');
    expect(steps[2]).toHaveTextContent('Les 4 autres membres le verront.');
    // One file not poured yet and one ticket of this machine that can be read; the shared memory. The spec and the
    // decisions stay in the repository, with the code (ESC-848): never named.
    expect(within(detail).getByRole('checkbox', { name: '2 tickets' })).toBeChecked();
    const docs = within(detail).getByRole('checkbox', { name: 'La mémoire partagée : 1 note' });
    expect(detail.textContent).not.toMatch(/docs|spec|décision/i);
    expect(docs).toBeChecked();
    expect(within(detail).getByTestId('share-access')).toHaveTextContent(/^Accès\s*Toute l’équipe · 5/);
    expect(detail).toHaveTextContent('Rien ne part avant « Partager ».');
    // The address: the origin by default, another remote chosen.
    const address = within(detail).getByRole('combobox', { name: 'Adresse du dépôt' });
    expect(address).toHaveValue('git@github.com:acme/facturation.git');
    await userEvent.selectOptions(address, 'https://github.com/acme/facturation.git');
    await userEvent.click(docs);
    await userEvent.click(within(detail).getByTestId('share-submit'));
    await waitFor(() => expect(b.called('team_share')).toHaveLength(1));
    expect(b.called('team_share')[0].args).toEqual({
      project: 'p1',
      team: ACME,
      choice: { address: 'https://github.com/acme/facturation.git', files: true, tickets: ['l1'], docs: false },
    });
  });

  it('says what stops it, with its reason, and no button when a member cannot propose either', async () => {
    fakeBackend({
      team_share_preview: () =>
        sharePreview({
          admin: false,
          blocks: [
            { kind: 'member', reason: 'Seul un administrateur de Acme partage un projet.', stops: true },
            { kind: 'private', reason: 'Projet privé : il ne quitte pas ce poste.', stops: true },
            { kind: 'docsInRepo', reason: 'Acme garde sa mémoire partagée dans le dépôt : elle ne part pas, le reste oui.', stops: false },
          ],
        }),
    });
    setUp(FACT, [team({ role: 'member' })]);
    render(ShareButton, { project: FACT });
    await open();
    const blocks = await screen.findByRole('list', { name: 'Ce qui bloque' });
    expect(blocks).toHaveTextContent('Seul un administrateur de Acme partage un projet.');
    expect(blocks).toHaveTextContent('Projet privé : il ne quitte pas ce poste.');
    expect(blocks).toHaveTextContent('Acme garde sa mémoire partagée dans le dépôt');
    expect(screen.queryByRole('button', { name: 'Partager avec Acme' })).toBeNull();
    expect(screen.queryByRole('button', { name: /Proposer/ })).toBeNull();
  });

  const MEMBER = [{ kind: 'member' as const, reason: 'Seul un administrateur de Globex partage un projet.', stops: true }];
  const mine = (state: 'pending' | 'accepted' | 'refused', reason = '') => ({
    team: ACME,
    id: 'pp'.repeat(16),
    name: 'facturation',
    choice: { address: null, files: true, tickets: ['l1'], docs: true },
    state,
    reason,
    at: 1,
  });

  it('a member proposes the project to the team, by its name: nothing else goes, and the bubble says it waits', async () => {
    const b = fakeBackend({
      team_share_preview: () => sharePreview({ teamName: 'Globex', admin: false, blocks: MEMBER }),
      team_share_propose: () => mine('pending'),
    });
    setUp(FACT, [team({ role: 'member', name: 'Globex' })]);
    render(ShareButton, { project: FACT });
    await open();
    const bubble = await screen.findByRole('dialog', { name: 'Partager facturation' });
    const go = await within(bubble).findByRole('button', { name: 'Proposer à Globex' });
    // The rule is said by the button: no « Ce qui bloque » for it.
    expect(within(bubble).queryByRole('list', { name: 'Ce qui bloque' })).toBeNull();
    expect(within(bubble).queryByRole('button', { name: 'Partager avec Globex' })).toBeNull();
    await userEvent.click(go);
    await waitFor(() => expect(b.called('team_share_propose')).toHaveLength(1));
    expect(b.called('team_share_propose')[0].args).toEqual({
      project: 'p1',
      team: ACME,
      choice: { address: 'git@github.com:acme/facturation.git', files: true, tickets: ['l1'], docs: true },
    });
    expect(b.called('team_share')).toHaveLength(0);
    expect(await within(bubble).findByTestId('share-proposal')).toHaveTextContent('Proposé à Globex · en attente');
    expect(within(bubble).queryByRole('button', { name: 'Proposer à Globex' })).toBeNull();
  });

  it('a member proposes from the detail too, what they unticked left out; « Rien ne part avant la réponse d’un administrateur. »', async () => {
    const b = fakeBackend({
      team_share_preview: () => sharePreview({ admin: false, blocks: MEMBER }),
      team_share_propose: () => mine('pending'),
    });
    setUp(FACT, [team({ role: 'member' })]);
    render(ShareButton, { project: FACT });
    await open();
    await userEvent.click(await screen.findByTestId('share-detail'));
    const detail = screen.getByRole('dialog', { name: 'Partager facturation : le détail' });
    expect(detail).toHaveTextContent('Rien ne part avant la réponse d’un administrateur.');
    expect(within(detail).queryByTestId('share-submit')).toBeNull();
    await userEvent.click(within(detail).getByRole('checkbox', { name: /^La mémoire partagée/ }));
    await userEvent.click(within(detail).getByRole('button', { name: 'Proposer à Acme' }));
    await waitFor(() => expect(b.called('team_share_propose')).toHaveLength(1));
    expect(b.called('team_share_propose')[0].args.choice).toMatchObject({ docs: false, files: true });
    expect(await screen.findByTestId('share-proposal')).toHaveTextContent('Proposé à Acme · en attente');
  });

  it('says where the proposal is: accepted, or refused with its reason and proposed again', async () => {
    let state = mine('accepted');
    fakeBackend({
      team_share_preview: () => sharePreview({ admin: false, blocks: MEMBER, proposal: state }),
      team_share_propose: () => mine('pending'),
    });
    setUp(FACT, [team({ role: 'member' })]);
    const { unmount } = render(ShareButton, { project: FACT });
    await open();
    expect(await screen.findByTestId('share-proposal')).toHaveTextContent('Accepté par Acme · le partage suit');
    expect(screen.queryByRole('button', { name: 'Proposer à Acme' })).toBeNull();
    unmount();

    state = mine('refused', 'Pas avant la fin du trimestre.');
    render(ShareButton, { project: FACT });
    await open();
    const said = await screen.findByTestId('share-proposal');
    expect(said).toHaveTextContent('Refusé par Acme : Pas avant la fin du trimestre.');
    await userEvent.click(screen.getByRole('button', { name: 'Proposer à Acme' }));
    await waitFor(() => expect(screen.getByTestId('share-proposal')).toHaveTextContent('Proposé à Acme · en attente'));
  });

  it('says a proposal refused by the server, and keeps the button', async () => {
    fakeBackend({
      team_share_preview: () => sharePreview({ admin: false, blocks: MEMBER }),
      team_share_propose: () => {
        throw new Error('Serveur injoignable');
      },
    });
    setUp(FACT, [team({ role: 'member' })]);
    render(ShareButton, { project: FACT });
    await open();
    await userEvent.click(await screen.findByRole('button', { name: 'Proposer à Acme' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Serveur injoignable');
    expect(screen.getByRole('button', { name: 'Proposer à Acme' })).toBeEnabled();
  });

  it('speaks English to a member', async () => {
    setLang('en');
    fakeBackend({
      team_share_preview: () => sharePreview({ admin: false, blocks: MEMBER, proposal: mine('refused') }),
    });
    setUp(FACT, [team({ role: 'member' })]);
    render(ShareButton, { project: FACT });
    await open();
    expect(await screen.findByTestId('share-proposal')).toHaveTextContent('Refused by Acme');
    expect(screen.getByRole('button', { name: 'Propose to Acme' })).toBeEnabled();
  });

  it('ticks the four steps one by one, then says who has access and what is left to do', async () => {
    let finish: (d: ShareDone) => void = () => {};
    const b = fakeBackend({
      team_share_preview: () => sharePreview(),
      team_share: () => new Promise<ShareDone>((r) => (finish = r)),
    });
    setUp();
    render(ShareButton, { project: FACT });
    await open();
    await userEvent.click(await screen.findByRole('button', { name: 'Partager avec Acme' }));
    const progress = await screen.findByTestId('share-progress');
    const status = () => [...progress.querySelectorAll('[data-step]')].map((x) => x.getAttribute('data-status'));
    const ev = (step: 'list' | 'attach' | 'board' | 'pour', s: 'running' | 'done' | 'already') =>
      teamShareRuns.take({ type: 'teamShare', projectId: 'p1', team: ACME, step, status: s, error: null });
    ev('list', 'running');
    await waitFor(() => expect(status()).toEqual(['running', 'waiting', 'waiting', 'waiting']));
    ev('list', 'done');
    ev('attach', 'running');
    await waitFor(() => expect(status()).toEqual(['done', 'running', 'waiting', 'waiting']));
    expect(progress).toHaveTextContent('Fait');
    ev('attach', 'done');
    ev('board', 'already');
    ev('pour', 'done');
    await waitFor(() => expect(status()).toEqual(['done', 'done', 'already', 'done']));
    finish(done());
    // Shared: who has access, the two things left to the user, « Inviter ».
    const bubble = await screen.findByRole('dialog', { name: 'facturation est partagé avec Acme' });
    expect(app.projects[0].teamProject).toBe(BOARD);
    expect(within(bubble).getByTestId('share-people')).toHaveTextContent('Léa Moreau (toi)');
    expect(within(bubble).getByTestId('share-people')).toHaveTextContent('Claire Martin');
    expect(within(bubble).getByTestId('share-people')).toHaveTextContent('et 3 autres membres');
    expect(within(bubble).getByTestId('share-people')).toHaveTextContent('Toute l’équipe y a accès : 5 membres.');
    expect(within(bubble).getByTestId('share-commit')).toHaveTextContent('.escouade.yml modifié');
    expect(within(bubble).getByTestId('share-remove')).toHaveTextContent('2 fichiers à retirer du dépôt quand tu veux.');
    // Nothing committed nor removed by the gesture.
    expect(b.calls.map((c) => c.cmd).filter((c) => /commit|rm/.test(c))).toEqual([]);
  });

  it('a stop says where and why, and « Reprendre le partage » takes it up', async () => {
    let calls = 0;
    const b = fakeBackend({
      team_share_preview: () =>
        calls
          ? sharePreview({
              resume: {
                team: ACME,
                choice: { files: true, tickets: [], docs: true },
                item: 'ee'.repeat(16),
                done: ['list'],
                stopped: { step: 'attach', error: 'serveur injoignable' },
                at: 1,
              },
            })
          : sharePreview(),
      team_share: () => {
        calls++;
        teamShareRuns.take({ type: 'teamShare', projectId: 'p1', team: ACME, step: 'list', status: 'done', error: null });
        teamShareRuns.take({
          type: 'teamShare',
          projectId: 'p1',
          team: ACME,
          step: 'attach',
          status: 'failed',
          error: 'serveur injoignable',
        });
        throw 'Le partage s’est arrêté à l’étape « rattacher » : serveur injoignable.';
      },
      team_share_resume: () => done(),
    });
    setUp();
    render(ShareButton, { project: FACT });
    await open();
    await userEvent.click(await screen.findByRole('button', { name: 'Partager avec Acme' }));
    expect(await screen.findByTestId('share-stopped')).toHaveTextContent('Arrêté à « Rattacher le projet » : serveur injoignable');
    await userEvent.click(screen.getByRole('button', { name: 'Reprendre le partage' }));
    await waitFor(() => expect(b.called('team_share_resume')[0]?.args).toEqual({ project: 'p1' }));
    await screen.findByRole('dialog', { name: 'facturation est partagé avec Acme' });
  });

  it('offers to take up a share that stopped in another session', async () => {
    fakeBackend({
      team_share_preview: () =>
        sharePreview({
          resume: {
            team: ACME,
            choice: { files: true, tickets: [], docs: true },
            item: null,
            done: ['list'],
            stopped: { step: 'board', error: 'refusé par le serveur' },
            at: 1,
          },
        }),
    });
    setUp();
    render(ShareButton, { project: FACT });
    await open();
    expect(await screen.findByTestId('share-resume-band')).toHaveTextContent(
      'Le partage avec Acme s’est arrêté à « Inscrire le Kanban » : refusé par le serveur',
    );
    expect(screen.getByRole('button', { name: 'Reprendre le partage' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Partager avec Acme' })).toBeNull();
  });

  it('once shared: the diff of .escouade.yml, the app’s commit, the command to copy, « Inviter dans Acme »', async () => {
    const b = fakeBackend({ team_share_follow_ups: () => FOLLOW, team_share_preview: () => sharePreview({ shared: true }) });
    setUp(SHARED);
    render(ShareButton, { project: SHARED });
    await open();
    const bubble = await screen.findByRole('dialog', { name: 'facturation est partagé avec Acme' });
    await waitFor(() => expect(b.called('team_share_follow_ups')[0]?.args).toEqual({ project: 'p1' }));
    await userEvent.click(await within(bubble).findByRole('button', { name: 'Voir le diff' }));
    const diff = within(bubble).getByTestId('share-diff-text');
    expect(diff).toHaveTextContent('+team:');
    expect(diff.querySelector('.a')).toHaveTextContent('+team:');
    const copied: string[] = [];
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText: async (s: string) => void copied.push(s) },
    });
    await userEvent.click(within(bubble).getByRole('button', { name: 'Copier git rm -r -- .escouade/tickets' }));
    expect(copied).toEqual(['git rm -r -- .escouade/tickets']);
    await userEvent.click(within(bubble).getByRole('button', { name: 'Commiter…' }));
    expect(app.modal).toEqual({ kind: 'commit', projectId: 'p1', agentId: null });
    expect(screen.queryByTestId('share-bubble')).toBeNull();
    await open();
    await userEvent.click(await screen.findByRole('button', { name: 'Inviter dans Acme' }));
    expect(app.modal).toEqual({ kind: 'team', step: 'invite', teamId: ACME });
  });

  it('« Ramener en local » (MT-0): the confirmation says what is written and what is lost, then the project is local', async () => {
    const lost = ['l’historique des opérations du journal', 'les prises en cours', 'le fil de l’Overseer d’équipe'];
    const b = fakeBackend({
      team_share_follow_ups: () => FOLLOW,
      team_share_preview: () => sharePreview({ shared: true }),
      team_home_preview: () => ({
        project: 'p1',
        name: 'facturation',
        team: ACME,
        teamName: 'Acme',
        folder: '.escouade/tickets',
        tickets: [
          { id: 'k7m2pq9x', key: 'FAC-1', title: 'Le bail', column: 'todo', same: false },
          { id: 'r4tz8wn3', key: 'FAC-2', title: 'La reprise', column: 'review', same: false },
        ],
        locals: 1,
        docs: ['spec/produit/regles.md'],
        docsSame: 0,
        docsLeft: [],
        memories: [{ name: 'licornes', same: false }],
        teamKey: true,
        lost,
        nothing: false,
      }),
      team_home: () => ({
        project: FACT,
        folder: '.escouade/tickets',
        tickets: 2,
        ticketsSame: 0,
        docs: ['spec/produit/regles.md'],
        docsSame: 0,
        docsLeft: [],
        memories: 1,
        memoriesSame: 0,
        teamKey: true,
      }),
    });
    setUp(SHARED);
    render(ShareButton, { project: SHARED });
    await open();
    await userEvent.click(await screen.findByTestId('share-home'));
    const bubble = await screen.findByRole('dialog', { name: 'Ramener facturation en local' });
    const written = await within(bubble).findByTestId('share-home-written');
    expect(written).toHaveTextContent('2 tickets dans .escouade/tickets/, ids gardés');
    expect(written).toHaveTextContent('1 page de spec, décision ou document sous .escouade/');
    expect(written).toHaveTextContent('1 souvenir dans .escouade/memory/, avec sa provenance');
    expect(written).toHaveTextContent('1 ticket « Ne pas partager » reste sur ce poste');
    expect(written).toHaveTextContent('La clé team de .escouade.yml est retirée');
    expect(bubble).toHaveTextContent('Le serveur de Acme n’est pas touché');
    const gone = within(bubble).getByTestId('share-home-lost');
    for (const l of lost) expect(gone).toHaveTextContent(l);
    expect(b.called('team_home')).toEqual([]);
    // Échap goes back to the bubble, nothing done.
    await userEvent.keyboard('{Escape}');
    expect(screen.getByTestId('share-bubble')).toHaveAttribute('data-view', 'shared');
    await userEvent.click(screen.getByTestId('share-home'));
    await userEvent.click(await screen.findByTestId('share-home-go'));
    await waitFor(() => expect(b.called('team_home')[0]?.args).toEqual({ project: 'p1' }));
    await waitFor(() => expect(screen.queryByTestId('share-bubble')).toBeNull());
    expect(app.projects.find((p) => p.id === 'p1')?.team ?? null).toBeNull();
  });

  it('closes on Échap, the focus back on the button; the detail goes back to the bubble first', async () => {
    fakeBackend({ team_share_preview: () => sharePreview() });
    setUp();
    render(ShareButton, { project: FACT });
    await open();
    await userEvent.click(await screen.findByTestId('share-detail'));
    expect(screen.getByTestId('share-bubble')).toHaveAttribute('data-view', 'detail');
    await userEvent.keyboard('{Escape}');
    expect(screen.getByTestId('share-bubble')).toHaveAttribute('data-view', 'entry');
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByTestId('share-bubble')).toBeNull();
    expect(screen.getByTestId('share-button')).toHaveFocus();
    expect(screen.getByTestId('share-button')).toHaveAttribute('aria-expanded', 'false');
  });

  it('sits in the title bar, which lets the editor lose its label when narrow', () => {
    fakeBackend();
    setUp();
    const { container } = render(TitleBar);
    expect(screen.getByTestId('share-button')).toBeInTheDocument();
    expect(container.querySelector('header.bar')).toHaveClass('sharing');
    teams.list = [];
  });

  it('puts the team’s plate in the corner of the tile of a shared project', () => {
    fakeBackend();
    setUp(SHARED);
    const props = {
      state: { attention: [], alert: null, waiting: 0, running: 0, changes: 0 },
      selected: false,
      shortcut: null,
      focusable: true,
      onclick: () => {},
      oncontextmenu: () => {},
      onauxclick: () => {},
      onkeydown: () => {},
      ondragstart: () => {},
      ondragover: () => {},
      ondrop: () => {},
      ondragend: () => {},
    };
    const { rerender } = render(ProjectTile, { project: SHARED, ...props } as never);
    expect(screen.getByTestId('tile-team')).toHaveTextContent('A');
    expect(screen.getByRole('tab')).toHaveAccessibleName('facturation, partagé avec Acme');
    void rerender({ project: FACT, ...props } as never);
  });
});

import { describe, expect, it } from 'vitest';
import { choiceOf, facesOf, initialsOf, shareButton, shareTeams, teamShareRuns, runDone } from './team-share.svelte';
import type { TeamView } from './teams.svelte';
import { project, ticket } from '../test/ipc';
import { ACME, sharePreview as preview } from '../test/team-share';

// « Partager » in the title bar (TU-4): what its button says from this device alone, the faces, the choice the checks
// make, the steps as they go.

const team = (over: Partial<TeamView> = {}) =>
  ({ id: ACME, name: 'Acme', server: 'team.acme.fr', joined: true, role: 'admin', members: 5, ...over }) as TeamView;

describe('« Partager » from this device alone (TU-4)', () => {
  it('writes the initials of a name', () => {
    expect(initialsOf('Léa Moreau')).toBe('LM');
    expect(initialsOf('  hugo  ')).toBe('H');
    expect(initialsOf('Jean-Paul de la Tour')).toBe('JT');
    expect(initialsOf('')).toBe('?');
  });

  it('knows the faces by the names the team’s Kanban carries, its user first, once each', () => {
    const tickets = [
      // The author of a ticket's file may be no member: not taken.
      ticket({ id: 'a', shared: { author: { name: 'Carol Petit', id: 'c' }, takenBy: null, updatedBy: null, mine: false } as never }),
      ticket({ id: 'b', team: { holder: { name: 'Hugo Lefèvre', mine: false }, assigneeName: 'Inès Roux', assignedMe: false } as never }),
      ticket({ id: 'd', team: { holder: null, writtenBy: ['Claire Martin', 'léa moreau'], assignedBy: 'Hugo Lefèvre' } as never }),
      ticket({ id: 'c', projectId: 'p2', team: { holder: { name: 'Ailleurs', mine: false } } as never }),
    ];
    expect(facesOf('p1', tickets, 'Léa Moreau').map((f) => [f.initials, f.me])).toEqual([
      ['LM', true],
      ['HL', false],
      ['IR', false],
      ['CM', false],
    ]);
  });

  it('is no button without a team, « Partager » for a project of this device, the team and its faces once shared', () => {
    const p = project({ name: 'facturation' });
    expect(shareButton(p, [], [], 'Léa Moreau')).toBeNull();
    // A team not joined yet, or a recovery: no gesture.
    expect(shareButton(p, [team({ joined: false }), team({ role: 'recovery' })], [], 'Léa')).toBeNull();
    expect(shareButton(p, [team()], [], 'Léa')).toMatchObject({ kind: 'share' });
    // Attached but its Kanban still this device's: not shared yet.
    expect(shareButton({ ...p, team: ACME }, [team()], [], 'Léa')).toMatchObject({ kind: 'share' });
    const shared = shareButton({ ...p, team: ACME, teamProject: 'dd'.repeat(16) }, [team()], [], 'Léa Moreau');
    expect(shared).toMatchObject({ kind: 'shared', team: { name: 'Acme' }, more: 4 });
    expect(shared?.kind === 'shared' && shared.faces.map((f) => f.initials)).toEqual(['LM']);
    expect(shareTeams([team(), team({ id: 'x', role: 'member' }), team({ id: 'y', role: 'none' })]).map((x) => x.id)).toEqual([ACME, 'x']);
  });

  it('makes the choice of the checks: the tickets of the files and those of this machine together, the docs', () => {
    const p = preview();
    expect(choiceOf(p, { tickets: true, docs: true })).toEqual({
      address: 'git@github.com:acme/facturation.git',
      files: true,
      tickets: ['l1'],
      docs: true,
    });
    expect(choiceOf(p, { tickets: false, docs: false, address: 'https://github.com/acme/facturation.git' })).toEqual({
      address: 'https://github.com/acme/facturation.git',
      files: false,
      tickets: [],
      docs: false,
    });
  });

  it('follows the steps as they go, a stop and its taking up', () => {
    teamShareRuns.start('p9', ACME);
    const ev = (
      step: 'list' | 'attach' | 'board' | 'pour',
      status: 'running' | 'done' | 'already' | 'failed',
      error: string | null = null,
    ) => teamShareRuns.take({ type: 'teamShare', projectId: 'p9', team: ACME, step, status, error });
    ev('list', 'running');
    ev('list', 'done');
    ev('attach', 'running');
    expect(teamShareRuns.runs.p9.steps).toEqual({ list: 'done', attach: 'running' });
    ev('attach', 'failed', 'hors ligne');
    expect(teamShareRuns.runs.p9).toMatchObject({ running: false, failed: { step: 'attach', error: 'hors ligne' } });
    // Taken up: what was done comes back « already ».
    teamShareRuns.start('p9', ACME, ['list']);
    ev('attach', 'running');
    expect(teamShareRuns.runs.p9.failed).toBeNull();
    ev('attach', 'done');
    ev('board', 'already');
    ev('pour', 'done');
    expect(runDone(teamShareRuns.runs.p9)).toBe(true);
    expect(teamShareRuns.runs.p9.running).toBe(false);
    teamShareRuns.clear('p9');
  });
});

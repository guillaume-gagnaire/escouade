// The team servers of Réglages › Serveurs (MT-7): this computer's teams by their server, and what « Rejoindre avec un
// code » reads in what is pasted.

import { describe, expect, it } from 'vitest';
import { readJoin, teamServers } from './team-servers';
import type { TeamView } from './teams.svelte';

const team = (over: Partial<TeamView>): TeamView =>
  ({
    id: over.name ?? 'x',
    name: 'x',
    server: 'team.acme.fr',
    joined: true,
    role: 'member',
    members: 1,
    lastError: null,
    ...over,
  }) as TeamView;

describe('teamServers', () => {
  it('groups the teams by server, entered by name, the requests waiting apart', () => {
    const groups = teamServers([
      team({ name: 'Lab', joined: false, role: 'none' }),
      team({ name: 'Bureau d’études' }),
      team({ name: 'Perso', server: 'equipe.example.net' }),
      team({ name: 'Acme', role: 'admin' }),
    ]);
    expect(groups.map((g) => g.host)).toEqual(['equipe.example.net', 'team.acme.fr']);
    const acme = groups[1];
    expect(acme.teams.map((t) => t.name)).toEqual(['Acme', 'Bureau d’études']);
    expect(acme.pending.map((t) => t.name)).toEqual(['Lab']);
    expect(acme.state).toBe('ok');
    expect(acme.error).toBeNull();
  });

  it('says a server unreachable when a team could not be read, and of before when one is legacy', () => {
    expect(teamServers([team({ name: 'Acme', lastError: 'Le serveur d’équipe ne répond pas' })])[0]).toMatchObject({
      state: 'unreachable',
      error: 'Le serveur d’équipe ne répond pas',
    });
    expect(teamServers([team({ name: 'Acme', legacy: true })])[0].state).toBe('before');
  });

  it('says what one of its teams says of the server: proved again, a refused device still to take out', () => {
    expect(teamServers([team({ name: 'Acme' })])[0]).toMatchObject({ pinsLost: false, accountOwed: false });
    expect(teamServers([team({ name: 'Acme', pinsLost: true }), team({ name: 'Lab', accountOwed: true })])[0]).toMatchObject({
      pinsLost: true,
      accountOwed: true,
    });
  });

  it('has no server for no team', () => {
    expect(teamServers([])).toEqual([]);
    // One claimed, without a team yet (MT-10): there, with its role.
    const mine = { server: 'neuf.acme.fr', role: 'owner' as const, recoveries: [], entries: [], certificateChanged: true };
    expect(teamServers([], [mine])).toMatchObject([
      { host: 'neuf.acme.fr', teams: [], pending: [], managed: mine, certificateChanged: true },
    ]);
  });
});

describe('readJoin', () => {
  it('reads an invitation link, kept whole', () => {
    const link = 'escouade://team/join/team.acme.fr/00112233445566778899aabbccddeeff#s=AAAA&t=BBBB';
    expect(readJoin(`  ${link} `)).toEqual({ kind: 'link', link });
  });

  it('reads a team code typed loosely, and its link with its server', () => {
    expect(readJoin('k7q4-m2xz-8prt-w9hb')).toEqual({ kind: 'code', code: 'K7Q4M2XZ8PRTW9HB', server: null });
    expect(readJoin('K7Q4 M2XZ 8PRT W9HB')).toEqual({ kind: 'code', code: 'K7Q4M2XZ8PRTW9HB', server: null });
    // A link goes whole: the core checks the team it names.
    const link = 'escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB/0123456789ABCDEF';
    expect(readJoin(` ${link} `)).toEqual({ kind: 'code', code: link, server: 'team.acme.fr' });
  });

  it('knows nothing else', () => {
    expect(readJoin('')).toEqual({ kind: 'empty' });
    expect(readJoin('K7Q4-M2XZ')).toEqual({ kind: 'bad' });
    expect(readJoin('https://team.acme.fr/join/0011#s=AA')).toEqual({ kind: 'bad' });
    expect(readJoin('escouade://team/code/team.acme.fr/court')).toEqual({ kind: 'bad' });
    // Cut on its way: not a link of before.
    expect(readJoin('escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB/0123')).toEqual({ kind: 'bad' });
  });

  it('tells a link of before, which does not say its team, from a code typed (ESC-910)', () => {
    expect(readJoin('escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB')).toEqual({ kind: 'oldLink' });
  });
});

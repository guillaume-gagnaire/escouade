// The entries of the teams of before, moved by MT-7 (docs/TEAM-MULTI.md § 12.2): each leads to its gesture in
// Réglages › Serveurs. The others are tested where they are: « + » of the rail (ProjectRail.test.ts), the work area
// with no project (Welcome.test.ts), « Toutes les équipes » (TeamWindow.test.ts, TeamModal.test.ts), the window
// « Équipes » gone into Serveurs (ServersPage.test.ts), the link `escouade://team/join/…` unchanged (deeplink.test.ts).

import { beforeEach, describe, expect, it } from 'vitest';
import { go } from './discover.svelte';
import { adding, joining, openServers } from './servers.svelte';
import { app } from './state.svelte';
import { fakeBackend, resetApp } from '../test/ipc';

describe('the entries of the teams, in Réglages › Serveurs (MT-7)', () => {
  beforeEach(() => {
    resetApp();
    fakeBackend();
    adding.open = false;
    joining.open = false;
  });

  it('Aide › « À découvrir » › the team: Réglages › Serveurs', () => {
    go('team');
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    expect(adding.open).toBe(false);
    expect(joining.open).toBe(false);
  });

  it('opens Serveurs on the list, on « Ajouter un serveur », or on « Rejoindre avec un code » under a server', () => {
    adding.open = true;
    openServers();
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    expect(adding.open).toBe(false);
    openServers('add');
    expect(adding.open).toBe(true);
    expect(joining.open).toBe(false);
    openServers('join', 'team.acme.fr');
    expect(adding.open).toBe(false);
    expect(joining).toEqual({ open: true, server: 'team.acme.fr', code: '', team: '' });
    openServers('join');
    expect(joining).toEqual({ open: true, server: '', code: '', team: '' });
  });
});

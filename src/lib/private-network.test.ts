// The logic of Réglages de l'espace › Réseau privé and Réglages du projet › Réseau privé (RP-5): hosts and ceilings as the
// gate judges them, a connector's state and version, the code's countdown and command, the journal filtered, and where
// the list the `.escouade.yml` proposes stands against its fingerprint.

import { describe, expect, it } from 'vitest';
import {
  channelLine,
  countdown,
  fBytes,
  filterJournal,
  hostPort,
  inCeiling,
  isUnder,
  outside,
  pairCommand,
  pairedSince,
  parseHostPort,
  proposalState,
  readCeiling,
  shapeHost,
  toggled,
  versionNote,
  type ConnectorView,
  type JournalEntry,
  type NetworkStatus,
} from './private-network';

const connector = (over: Partial<ConnectorView> = {}): ConnectorView => ({
  id: 'c1',
  name: 'Acme',
  pairedAt: 1000,
  state: 'connected',
  since: 2000,
  ceiling: ['gitlab.acme.internal:22', '*.npm.acme.internal:443', '10.20.0.0/16'],
  ...over,
});

describe('hosts and ceilings', () => {
  it('puts a host in shape and reads host:port as the gate does', () => {
    expect(shapeHost('  GitLab.Acme.Internal. ')).toBe('gitlab.acme.internal');
    expect(parseHostPort('GitLab.Acme.Internal.:22')).toEqual({ host: 'gitlab.acme.internal', port: 22 });
    expect(parseHostPort('[fd00::5]:2222')).toEqual({ host: 'fd00::5', port: 2222 });
    expect(hostPort({ host: 'fd00::5', port: 2222 })).toBe('[fd00::5]:2222');
    for (const bad of ['gitlab', 'gitlab:0', 'gitlab:70000', '*.acme.internal:22', 'fd00::5:22', 'a b:22', ':22']) {
      expect(parseHostPort(bad), bad).toBeNull();
    }
  });

  it('reads a ceiling into its exact hosts, its patterns and its ranges', () => {
    const c = readCeiling(connector().ceiling);
    expect(c.exact).toEqual([{ host: 'gitlab.acme.internal', port: 22 }]);
    expect(c.patterns).toEqual([{ suffix: 'npm.acme.internal', port: 443 }]);
    expect(c.ranges).toEqual(['10.20.0.0/16']);
  });

  it('lets through what the ceiling holds, a name under a pattern but never the suffix itself', () => {
    const lines = connector().ceiling;
    expect(inCeiling(lines, { host: 'gitlab.acme.internal', port: 22 })).toBe(true);
    expect(inCeiling(lines, { host: 'gitlab.acme.internal', port: 443 })).toBe(false);
    expect(inCeiling(lines, { host: 'registry.npm.acme.internal', port: 443 })).toBe(true);
    expect(inCeiling(lines, { host: 'npm.acme.internal', port: 443 })).toBe(false);
    expect(isUnder('Registry.NPM.acme.internal', 'npm.acme.internal')).toBe(true);
    expect(isUnder('evilnpm.acme.internal', 'npm.acme.internal')).toBe(false);
  });

  it('ticks a host in and out, and finds those out of their ceiling or of a connector removed', () => {
    const h = { host: 'gitlab.acme.internal', port: 22 };
    const on = toggled([], 'c1', h, true);
    expect(on).toEqual([{ ...h, connector: 'c1' }]);
    expect(toggled(on, 'c1', h, true)).toHaveLength(1);
    expect(toggled(on, 'c1', h, false)).toEqual([]);
    const hosts = [
      { ...h, connector: 'c1' },
      { host: 'wiki.acme.internal', port: 443, connector: 'c1' },
      { host: 'x.internal', port: 22, connector: 'gone' },
    ];
    expect(outside(hosts, [connector()]).map(hostPort)).toEqual(['wiki.acme.internal:443', 'x.internal:22']);
    // A ceiling not received yet says nothing.
    expect(outside(hosts.slice(0, 2), [connector({ ceiling: [] })])).toEqual([]);
  });
});

describe('a connector', () => {
  it('says its channel and what its version calls for', () => {
    expect(channelLine(connector())).toEqual({ key: 'connected', at: 2000 });
    expect(channelLine(connector({ state: 'down', since: 5000 }))).toEqual({ key: 'down', at: 5000 });
    expect(channelLine(connector({ state: 'never', since: undefined }))).toEqual({ key: 'never' });
    expect(versionNote(connector({ versionState: 'current' }))).toBeNull();
    expect(versionNote(connector({ versionState: 'outdated' }))).toBe('outdated');
    expect(versionNote(connector({ versionState: 'tooOld' }))).toBe('tooOld');
    expect(versionNote(connector())).toBeNull();
  });

  it('gives the command of the pairing and counts its 10 minutes down', () => {
    expect(pairCommand('wss://escouade.exemple.fr:8443/connector', '8NUC-W6HS')).toBe(
      'escouade-connector pair wss://escouade.exemple.fr:8443/connector 8NUC-W6HS',
    );
    expect(countdown(600_000, 0)).toBe('10:00');
    expect(countdown(600_000, 1_000)).toBe('9:59');
    expect(countdown(600_000, 599_500)).toBe('0:01');
    expect(countdown(600_000, 600_000)).toBeNull();
    const status = { connectors: [connector({ pairedAt: 10_000 })] } as NetworkStatus;
    expect(pairedSince(status, 'Acme', 10_000)).toBe(true);
    expect(pairedSince(status, 'Acme', 20_000)).toBe(false);
    expect(pairedSince(status, 'Autre', 0)).toBe(false);
  });

  it('writes sizes short', () => {
    expect(fBytes(512, 'fr')).toBe('512 o');
    expect(fBytes(2048, 'en')).toBe('2 KiB');
  });
});

describe('the journal', () => {
  const e = (over: Partial<JournalEntry>): JournalEntry => ({
    at: 1,
    host: 'gitlab.acme.internal',
    port: 22,
    agent: 'a1',
    project: 'p1',
    by: 'socks',
    route: 'connector',
    connector: 'c1',
    allowed: true,
    up: 0,
    down: 0,
    ms: 0,
    ...over,
  });
  const entries = [
    e({ at: 1 }),
    e({
      at: 3,
      host: 'nexus.acme.internal',
      port: 443,
      allowed: false,
      route: 'refused',
      reason: 'nexus.acme.internal:443 n’est pas dans la liste du projet Démo',
    }),
    e({ at: 2, host: 'registry.npmjs.org', port: 443, route: 'direct', connector: undefined, project: 'p2' }),
  ];
  const all = { show: 'all' as const, text: '', connector: '' };

  it('lists the newest first, the allowed or the refused, of a connector', () => {
    expect(filterJournal(entries, all).map((x) => x.at)).toEqual([3, 2, 1]);
    expect(filterJournal(entries, { ...all, show: 'refused' }).map((x) => x.host)).toEqual(['nexus.acme.internal']);
    expect(filterJournal(entries, { ...all, show: 'allowed' })).toHaveLength(2);
    expect(filterJournal(entries, { ...all, connector: 'c1' })).toHaveLength(2);
  });

  it('finds by host, by the project’s name and by the reason of a refusal', () => {
    const names = (id: string) => ({ p1: 'Démo', p2: 'Site' })[id] ?? id;
    expect(filterJournal(entries, { ...all, text: 'npmjs' }, names)).toHaveLength(1);
    expect(filterJournal(entries, { ...all, text: 'site' }, names).map((x) => x.project)).toEqual(['p2']);
    expect(filterJournal(entries, { ...all, text: 'liste démo' }, names)).toHaveLength(1);
    expect(filterJournal(entries, { ...all, text: 'nothing' }, names)).toEqual([]);
  });
});

describe('the list the .escouade.yml proposes', () => {
  const proposal = (accepted: boolean) => ({ by: 'repository' as const, hash: 'abc', hosts: [], accepted });
  it('is none, waits for the accord by its fingerprint, is accepted, or is imposed', () => {
    expect(proposalState(null)).toBe('none');
    expect(proposalState({ hosts: [] })).toBe('none');
    expect(proposalState({ hosts: [], proposal: proposal(false) })).toBe('pending');
    expect(proposalState({ hosts: [], proposal: proposal(true) })).toBe('accepted');
    expect(proposalState({ hosts: [], fixedBy: 'Acme', fixed: [] })).toBe('fixed');
  });
});

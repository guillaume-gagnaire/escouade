import { afterEach, describe, expect, it } from 'vitest';
import { setLang } from './i18n';
import { setLocks } from './locks.svelte';
import { file, settings, version } from '../test/team-settings';
import {
  initials,
  labelOf,
  memberName,
  membersLine,
  placeOf,
  seenText,
  settingLines,
  sortMembers,
  tabsOf,
  valueText,
  versionLine,
  waitingOf,
  type TeamMemberView,
} from './team-window';

const DAY = 86_400;
const NOW_MS = Date.UTC(2026, 11, 4, 15, 0);
const midnight = (daysAgo: number) => Math.floor(NOW_MS / 1000 / DAY) * DAY - daysAgo * DAY;

const member = (over: Partial<TeamMemberView>): TeamMemberView => ({
  id: 'aa'.repeat(16),
  name: null,
  role: 'member',
  me: false,
  devices: [],
  ...over,
});

afterEach(() => {
  setLang('fr');
  setLocks(undefined);
});

describe('the window of the team (TU-5)', () => {
  it('shows « Administration » to the administrators alone', () => {
    expect(tabsOf({ role: 'admin' })).toEqual(['members', 'projects', 'settings', 'admin']);
    expect(tabsOf({ role: 'member' })).toEqual(['members', 'projects', 'settings']);
    expect(tabsOf({ role: 'recovery' })).toEqual(['members', 'projects', 'settings']);
  });

  it('opens the steps of before at their tab: the costs in « Administration » for an administrator, in « Réglages » for a member', () => {
    expect(placeOf('home', true)).toEqual({ tab: 'members', sub: null, part: null });
    expect(placeOf('projects', false)).toEqual({ tab: 'projects', sub: null, part: null });
    expect(placeOf('overseer', false)).toEqual({ tab: 'projects', sub: 'overseer', part: null });
    expect(placeOf('settings', false)).toEqual({ tab: 'settings', sub: 'history', part: null });
    expect(placeOf('plugins', true)).toEqual({ tab: 'settings', sub: 'plugins', part: null });
    expect(placeOf('costs', true)).toEqual({ tab: 'admin', sub: null, part: 'costs' });
    expect(placeOf('breakers', true)).toEqual({ tab: 'admin', sub: null, part: 'breakers' });
    expect(placeOf('costs', false)).toEqual({ tab: 'settings', sub: 'costs', part: null });
    expect(placeOf('audit', false)).toEqual({ tab: 'settings', sub: 'audit', part: null });
  });

  it('counts the requests to enter of a team that reads, none in an alarm or before entering', () => {
    const admissions = [{ invitation: 'a', kind: 'member' as const, role: 'member' as const, words: [], member: '' }];
    expect(waitingOf({ joined: true, alarm: null, admissions })).toBe(1);
    expect(waitingOf({ joined: true, alarm: null, admissions: [] })).toBe(0);
    expect(waitingOf({ joined: false, alarm: null, admissions })).toBe(0);
    expect(waitingOf({ joined: true, alarm: { kind: 'fork', epoch: 1, at: 0 }, admissions })).toBe(0);
  });

  it('writes initials and names, a member without one by the start of their id', () => {
    expect(initials('Acme', 1)).toBe('A');
    expect(initials('Léa Moreau')).toBe('LM');
    expect(initials('  ')).toBe('?');
    expect(memberName(member({ name: 'Inès Roux' }))).toBe('Inès Roux');
    expect(memberName(member({}))).toBe('Membre aaaaaaaa');
    expect(memberName(member({ role: 'service' }))).toBe('Machine aaaaaaaa');
  });

  it('says the last passage by the day, as the server keeps it', () => {
    expect(seenText(midnight(0), NOW_MS)).toBe('vu aujourd’hui');
    expect(seenText(midnight(1), NOW_MS)).toBe('vu hier');
    expect(seenText(midnight(12), NOW_MS)).toBe('vu il y a 12 j');
    expect(seenText(null, NOW_MS)).toBe('pas encore vu');
    setLang('en');
    expect(seenText(midnight(3), NOW_MS)).toBe('seen 3 d ago');
  });

  it('puts this device’s member first, then the administrators, the machines apart; counts people and devices', () => {
    const list = [
      member({ id: '01', name: 'Paul', devices: [{ id: 'd1', kind: 'phone', lastSeen: null, me: false }] }),
      member({ id: '02', name: 'Hugo', role: 'admin' }),
      member({ id: '03', name: 'Léa', role: 'admin', me: true, devices: [{ id: 'd2', kind: 'desktop', lastSeen: null, me: true }] }),
      member({ id: '04', role: 'service' }),
    ];
    const { people, machines } = sortMembers(list);
    expect(people.map((m) => m.name)).toEqual(['Léa', 'Hugo', 'Paul']);
    expect(machines.map((m) => m.id)).toEqual(['04']);
    expect(membersLine(people)).toBe('3 membres, 2 appareils.');
  });
});

describe('the team’s settings in words (TU-5)', () => {
  it('names a key by the row of the register it sets, else by a name of its own, else as it is', () => {
    setLocks({ locks: {}, rows: { telemetry: ['telemetry.enabled'] }, warnings: [] });
    expect(labelOf('telemetry.enabled')).toEqual({ label: 'Statistiques d’usage', raw: false });
    expect(labelOf('proxy.url')).toEqual({ label: 'Proxy', raw: false });
    expect(labelOf('worktree.setup')).toEqual({ label: 'worktree.setup', raw: true });
  });

  it('writes values in words', () => {
    expect(valueText(true)).toBe('Oui');
    expect(valueText(false)).toBe('Non');
    expect(valueText(['sonnet', 'opus'])).toBe('sonnet, opus');
    expect(valueText([])).toBe('aucun');
    expect(valueText(3)).toBe('3');
  });

  it('lists what is imposed, recommended and asked of this device, with the reason, the author and the consent', () => {
    setLocks({ locks: {}, rows: { telemetry: ['telemetry.enabled'] }, warnings: [] });
    const v1 = version(1, file({ enforced: { 'telemetry.enabled': false } }), { by: 'Claire Martin' });
    const v2 = version(2, file({ enforced: { 'telemetry.enabled': false }, defaults: { 'effort.default': 'medium' } }), {
      by: 'Hugo Lefèvre',
      status: { kind: 'applied' },
    });
    const s = settings(
      [v1, v2],
      {},
      {
        effective: {
          enforced: { 'telemetry.enabled': false },
          defaults: { 'effort.default': 'medium' },
          accepted: { 'proxy.url': 'http://proxy.acme.fr:3128' },
          pending: [{ part: 'proposed', key: 'worktree.setup', value: 'npm ci', sort: 'executable', fingerprint: 'f' }],
          unknown: [],
          reasons: { 'telemetry.enabled': 'Pas de données hors de la maison.' },
        },
      },
    );
    const lines = settingLines(s);
    expect(lines.enforced).toEqual([
      expect.objectContaining({
        label: 'Statistiques d’usage',
        value: 'Non',
        reason: 'Pas de données hors de la maison.',
        by: 'Claire Martin',
        consent: null,
      }),
    ]);
    expect(lines.defaults).toEqual([expect.objectContaining({ key: 'effort.default', value: 'medium', by: 'Hugo Lefèvre' })]);
    expect(lines.asked.map((l) => [l.key, l.consent])).toEqual([
      ['worktree.setup', 'pending'],
      ['proxy.url', 'accepted'],
    ]);
    expect(lines.asked[1].label).toBe('Proxy');
    expect(versionLine(s, (v2.at + 60) * 1000)).toMatch(/^Version 2, écrite par Hugo Lefèvre le \d+ \S+ · 1 signature$/);
  });

  it('has no version line before the team’s first settings', () => {
    expect(versionLine(settings([]))).toBeNull();
  });
});

// @vitest-environment node
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { END, START, compare, isExcluded, readmeSection, tally, withSection } from '../../scripts/contributors.mjs';
import { CONTRIBUTORS, EXCLUDED, REPO_SLUG, SET_ASIDE } from '../app/data/contributors';

const item = (number: number, login: string, pull = false, type = 'User') => ({ number, login, type, pull });

describe('the contributors script', () => {
  it('leaves out the bots, the AI co-authors and the maintainer', () => {
    expect(isExcluded('dependabot[bot]', 'Bot', EXCLUDED)).toBe(true);
    expect(isExcluded('renovate[bot]', 'User', EXCLUDED)).toBe(true);
    expect(isExcluded('some-app', 'Bot', EXCLUDED)).toBe(true);
    expect(isExcluded('claude', 'User', EXCLUDED)).toBe(true);
    expect(isExcluded('Guillaume-Gagnaire', 'User', EXCLUDED)).toBe(true);
    expect(isExcluded('Metalzoid', 'User', EXCLUDED)).toBe(false);
  });

  it('counts the pull requests and the issues of each author apart', () => {
    const t = tally(
      [item(3, 'a', true), item(1, 'a'), item(2, 'a', true), item(4, 'dependabot[bot]', true, 'Bot'), item(5, 'guillaume-gagnaire')],
      EXCLUDED,
    );
    expect([...t.values()]).toEqual([{ login: 'a', pulls: [2, 3], issues: [1] }]);
  });

  it('reports a newcomer, the numbers not yet credited, and the commit authors with neither', () => {
    const known = [{ login: 'Known', name: 'K', pulls: [1], issues: [], text: { fr: '', en: '' } }];
    const t = tally(
      [item(1, 'Known', true), item(2, 'known', true), item(9, 'Known'), item(3, 'new', true), item(4, 'old', true)],
      EXCLUDED,
    );
    const r = compare(t, known, [9, 4], ['Known', 'new', 'quiet']);
    expect(r.newcomers).toEqual([{ login: 'new', pulls: [3], issues: [] }]);
    expect(r.missing).toEqual([{ login: 'Known', numbers: [2] }]);
    expect(r.committers).toEqual(['quiet']);
    expect(r.gone).toEqual([]);
  });

  it('says nothing of a list that credits everything', () => {
    const items = CONTRIBUTORS.flatMap((c) => [...c.pulls.map((n) => item(n, c.login, true)), ...c.issues.map((n) => item(n, c.login))]);
    const r = compare(tally([...items, ...SET_ASIDE.map((n) => item(n, 'OshOEz', true))], EXCLUDED), CONTRIBUTORS, SET_ASIDE, [
      'Metalzoid',
    ]);
    expect(r).toEqual({ newcomers: [], missing: [], committers: [], gone: [] });
  });

  it('writes the README’s section: a linked photo for each, then their name, profile, sentence and numbers', () => {
    const s = readmeSection(CONTRIBUTORS, 'fr', REPO_SLUG);
    for (const c of CONTRIBUTORS) {
      expect(s).toContain(
        `<a href="https://github.com/${c.login}" title="${c.name}"><img src="https://github.com/${c.login}.png?size=128" width="56" height="56" alt="`,
      );
      expect(s).toContain(c.text.fr);
      for (const n of c.pulls) expect(s).toContain(`[#${n}](https://github.com/${REPO_SLUG}/pull/${n})`);
      for (const n of c.issues) expect(s).toContain(`[#${n}](https://github.com/${REPO_SLUG}/issues/${n})`);
    }
    expect(readmeSection(CONTRIBUTORS, 'en', REPO_SLUG)).toContain(CONTRIBUTORS[0].text.en);
  });

  it('replaces only what is between the markers, and refuses a README without them', () => {
    expect(withSection(`a\n${START}\nold\n${END}\nb`, 'new')).toBe('a\nnew\nb');
    expect(() => withSection('no markers', 'new')).toThrow();
  });

  it('is what README.md holds', () => {
    const readme = readFileSync(new URL('../../README.md', import.meta.url), 'utf8');
    expect(readme).toContain(readmeSection(CONTRIBUTORS, 'fr', REPO_SLUG));
  });
});

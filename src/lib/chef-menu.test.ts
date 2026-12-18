import { beforeEach, describe, expect, it, vi } from 'vitest';
import { chefMenuItem } from './chef-menu';
import { setLang } from './i18n';

describe('chefMenuItem (ESC-882)', () => {
  beforeEach(() => setLang('fr'));

  it('offers « Nommer chef d’escouade » when the project has no squad lead', () => {
    const set = vi.fn();
    const item = chefMenuItem({ chef: null }, { id: 'a1', archived: false }, true, set)!;
    expect(item.label).toBe('Nommer chef d’escouade');
    expect(item.title).toBeUndefined();
    item.onClick!();
    expect(set).toHaveBeenCalledWith('a1');
  });

  it('offers « Nommer chef d’escouade » when another agent is the squad lead, to take its place', () => {
    const set = vi.fn();
    const item = chefMenuItem({ chef: 'a2' }, { id: 'a1', archived: false }, true, set)!;
    expect(item.label).toBe('Nommer chef d’escouade');
    item.onClick!();
    expect(set).toHaveBeenCalledWith('a1');
  });

  it('offers « Retirer le rôle de chef d’escouade » on the squad lead, which leaves the project without one', () => {
    const set = vi.fn();
    const item = chefMenuItem({ chef: 'a1' }, { id: 'a1', archived: false }, true, set)!;
    expect(item.label).toBe('Retirer le rôle de chef d’escouade');
    item.onClick!();
    expect(set).toHaveBeenCalledWith(null);
  });

  it('says, without forbidding it, that a squad lead answers no request until the agents answer through it alone', () => {
    const item = chefMenuItem({ chef: undefined }, { id: 'a1', archived: false }, false, () => {})!;
    expect(item.label).toBe('Nommer chef d’escouade');
    expect(item.disabled).toBeFalsy();
    expect(item.title).toContain('ne répond pas aux demandes des autres agents tant que');
  });

  it('has no entry for an archived agent', () => {
    expect(chefMenuItem({ chef: null }, { id: 'a1', archived: true }, true, () => {})).toBeNull();
  });

  it('is said in English too', () => {
    setLang('en');
    expect(chefMenuItem({ chef: null }, { id: 'a1', archived: false }, true, () => {})!.label).toBe('Make squad lead');
    expect(chefMenuItem({ chef: 'a1' }, { id: 'a1', archived: false }, true, () => {})!.label).toBe('Remove squad lead role');
  });
});

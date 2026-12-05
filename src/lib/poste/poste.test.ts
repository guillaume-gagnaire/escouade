// The façade `poste` (BC-2, ESC-711): chosen by the mark of the served page, the window's by Tauri, the browser's
// refusing and saying what it does not do yet (never a null that would look like a success), the tests' own.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../i18n';
import { browserPoste, openableLink, openLink, refuseDesk } from './browser';
import { poste, PosteRefusal, servedPage, setPoste } from './index';
import { testPoste } from './testing';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
const opener = vi.hoisted(() => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);
vi.mock('@tauri-apps/plugin-opener', () => opener);

function docWith(meta: string | null): Document {
  const doc = document.implementation.createHTMLDocument('x');
  if (meta !== null) {
    const m = doc.createElement('meta');
    m.name = 'escouade-served';
    m.content = meta;
    doc.head.append(m);
  }
  return doc;
}

describe('the façade poste', () => {
  afterEach(() => {
    dialog.open.mockReset();
    dialog.save.mockReset();
    opener.openUrl.mockReset();
  });

  it('knows the served page by the server’s mark alone, never by the absence of Tauri', () => {
    expect(servedPage(docWith('escouade-server'))).toBe(true);
    expect(servedPage(docWith(null))).toBe(false);
    expect(servedPage(docWith('another'))).toBe(false);
    // The tests' page (no mark, no Tauri): the window's.
    expect(poste().kind).toBe('window');
  });

  it('in the browser, refuses what it does not do and says it, never a null', async () => {
    setLang('fr');
    expect(browserPoste.hasWindow).toBe(false);
    const picked = browserPoste.pick({ directory: true });
    await expect(picked).rejects.toBeInstanceOf(PosteRefusal);
    await expect(browserPoste.pick({})).rejects.toMatchObject({ what: 'dialog', message: expect.stringContaining('navigateur') });
    // « Enregistrer sous » (ESC-35): a path of this machine, refused as `pick`.
    await expect(browserPoste.pickSave({})).rejects.toMatchObject({ what: 'dialog' });
    // A link opens in a tab since BC-3 (`browser-moves.test.ts`); an address of another kind is refused and said.
    await expect(browserPoste.openUrl('javascript:alert(1)')).rejects.toMatchObject({ what: 'opener' });
    await expect(browserPoste.openUrl('escouade://plugin/dev.exemple.slack')).rejects.toMatchObject({ what: 'opener' });
    await expect(browserPoste.listen('space-focus', () => {})).rejects.toMatchObject({ what: 'events' });
    expect(() => browserPoste.window()).toThrow(PosteRefusal);
    await expect(refuseDesk('servers_list')).rejects.toMatchObject({ what: 'desk', message: expect.stringContaining('servers_list') });
    expect(dialog.open).not.toHaveBeenCalled();
    expect(dialog.save).not.toHaveBeenCalled();
    expect(opener.openUrl).not.toHaveBeenCalled();
  });

  it('in the browser, opens an http(s) link in a new tab with noopener,noreferrer, and refuses any other scheme, said (BC-4)', async () => {
    setLang('fr');
    const open = vi.fn(() => null);
    await openLink('https://store.escouade.dev/plugins/dev.exemple.slack', open);
    expect(open).toHaveBeenCalledWith('https://store.escouade.dev/plugins/dev.exemple.slack', '_blank', 'noopener,noreferrer');
    await openLink(' http://example.com/a b ', open);
    expect(open).toHaveBeenLastCalledWith('http://example.com/a%20b', '_blank', 'noopener,noreferrer');
    for (const bad of [
      'javascript:alert(1)',
      'escouade://plugin/x',
      'file:///etc/passwd',
      'data:text/html,x',
      '/relative',
      'mailto:a@b.c',
      '',
    ])
      await expect(openLink(bad, open)).rejects.toMatchObject({ what: 'opener', message: expect.stringContaining('http et https') });
    expect(open).toHaveBeenCalledTimes(2);
    expect(openableLink('HTTPS://Example.com')).toBe('https://example.com/');
    // The poste's own goes by window.open, with the same features.
    const spy = vi.spyOn(window, 'open').mockReturnValue(null);
    try {
      await browserPoste.openUrl('https://escouade.dev');
      expect(spy).toHaveBeenCalledWith('https://escouade.dev/', '_blank', 'noopener,noreferrer');
    } finally {
      spy.mockRestore();
    }
  });

  it('in the window, does it by Tauri, a file picked as its path', async () => {
    dialog.open.mockResolvedValueOnce('/home/me/projet').mockResolvedValueOnce(null).mockResolvedValueOnce(['/a', '/b']);
    const { windowPoste } = await import('./window');
    expect(windowPoste.hasWindow).toBe(true);
    await expect(windowPoste.pick({ directory: true, title: 'Dossier' })).resolves.toBe('/home/me/projet');
    expect(dialog.open).toHaveBeenCalledWith({ directory: true, title: 'Dossier', multiple: false });
    await expect(windowPoste.pick({})).resolves.toBeNull();
    // Never more than one path taken for a success.
    await expect(windowPoste.pick({})).resolves.toBeNull();
    dialog.save.mockResolvedValueOnce('/home/me/s.escouade-backup').mockResolvedValueOnce(null);
    await expect(windowPoste.pickSave({ defaultPath: 's.escouade-backup' })).resolves.toBe('/home/me/s.escouade-backup');
    expect(dialog.save).toHaveBeenCalledWith({ defaultPath: 's.escouade-backup' });
    await expect(windowPoste.pickSave({})).resolves.toBeNull();
    await windowPoste.openUrl('https://escouade.dev');
    expect(opener.openUrl).toHaveBeenCalledWith('https://escouade.dev');
  });

  it('gives the tests a poste of their own, which notes what was asked', async () => {
    const mine = testPoste({ picks: ['/tmp/x'], saves: ['/tmp/s'] });
    const before = setPoste(mine);
    try {
      await expect(poste().pick({ directory: true })).resolves.toBe('/tmp/x');
      await expect(poste().pick({})).resolves.toBeNull();
      await expect(poste().pickSave({})).resolves.toBe('/tmp/s');
      await poste().openUrl('https://a.example');
      await poste().window().setTheme('dark');
      const got: unknown[] = [];
      const stop = await poste().listen<{ space: string }>('space-focus', (p) => got.push(p.space));
      mine.emit('space-focus', { space: 'here' });
      stop();
      mine.emit('space-focus', { space: 'gone' });
      expect(got).toEqual(['here']);
      expect(mine.asked.map((a) => a.what)).toEqual(['pick', 'pick', 'pickSave', 'openUrl', 'window.setTheme', 'listen']);
    } finally {
      setPoste(before);
    }
  });
});

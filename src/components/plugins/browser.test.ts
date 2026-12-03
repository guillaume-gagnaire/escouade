import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import type { Manifest, PluginPreview, PluginView } from '../../lib/plugins';
import { coreElsewhere, plugins } from '../../lib/plugins-view.svelte';
import { setPoste, type Poste } from '../../lib/poste';
import { browserPoste } from '../../lib/poste/browser';
import type { BrowseListing } from '../../lib/server-browse';
import { app } from '../../lib/state.svelte';
import type { CatalogPlugin, StoreView } from '../../lib/store';
import { fakeBackend, project, resetApp } from '../../test/ipc';
import ProjectRail from '../ProjectRail.svelte';
import InstallModal from './InstallModal.svelte';
import PluginsView from './PluginsView.host.test.svelte';

// The view Plugins in the browser (BC-4, ESC-715): on the rail, the plugins installed with their settings and pages; the
// store and a git repository by the commands served, as they are; « Depuis un dossier… » a folder of the server
// (`fs_browse`, then `plugin_inspect_folder` on its path), never a dialog of this machine; a folder in development
// refused and said; no `escouade://` link asked for; the links of a plugin's page and of the store opened by the rule of
// the links (`http(s)` alone, `noopener,noreferrer`).

const MANIFEST: Manifest = {
  id: 'dev.exemple.high-contrast',
  name: 'Contraste élevé',
  version: '1.0.0',
  escouade: { api: 1, min: '2.1.0' },
  activation: [],
  permissions: { events: [], network: [], secrets: [], commands: [], decide: false },
  contributes: { themes: [{ id: 'hc' }] },
};

const CATALOG: CatalogPlugin[] = [
  {
    id: MANIFEST.id,
    name: 'Contraste élevé',
    description: { fr: 'Un thème contrasté', en: 'A contrasted theme' },
    author: 'escouade-dev',
    repository: 'https://github.com/escouade-dev/high-contrast',
    license: 'MIT',
    categories: ['themes'],
    keywords: [],
    installs: 12,
    latest: '1.0.0',
    versions: [
      {
        version: '1.0.0',
        published_at: '2026-10-29T08:00:00.000Z',
        sha256: 'a'.repeat(64),
        archive: { sha256: 'b'.repeat(64), size: 10 },
        platforms: [],
        escouade: { api: '1', min: '2.1.0' },
        verified: true,
        yanked: false,
        permissions: {},
        run: false,
        contributes: [],
        files: { version_json: '', archive: '', binaries: {} },
      },
    ],
  },
];

const store = (): StoreView => ({
  url: 'https://store.escouade.dev',
  catalog: { format: 1, updated_at: '', installs_until: '', plugins: CATALOG },
  readAt: '2026-10-30T10:42:00Z',
  error: null,
  best: { [MANIFEST.id]: '1.0.0' },
  revocations: { serial: 18, readAt: '2026-10-30T10:42:00Z', from: 'store', error: null },
  platform: 'linux-x64',
});

const STORE_ORIGIN = {
  kind: 'store',
  version: '1.0.0',
  sha256: 'a'.repeat(64),
  verified: true,
  repository: 'https://github.com/escouade-dev/high-contrast',
  tag: 'v1.0.0',
  commit: 'c'.repeat(40),
} as const;

function preview(over: Partial<PluginPreview> = {}): PluginPreview {
  return {
    token: 'tok-1',
    icon: null,
    id: MANIFEST.id,
    name: 'Contraste élevé',
    version: '1.0.0',
    description: 'Un thème contrasté',
    origin: STORE_ORIGIN,
    fingerprint: `store:${'a'.repeat(64)}`,
    declarative: true,
    refusal: null,
    asks: [],
    previous: null,
    grown: [],
    manifest: MANIFEST,
    verified: true,
    unverified: null,
    ...over,
  };
}

function installed(over: Partial<PluginView> = {}): PluginView {
  return {
    id: MANIFEST.id,
    name: 'Contraste élevé',
    version: '1.0.0',
    description: 'Un thème contrasté',
    origin: STORE_ORIGIN,
    fingerprint: `store:${'a'.repeat(64)}`,
    folder: '/home/escouade/.escouade/plugins/dev.exemple.high-contrast',
    declarative: true,
    state: { kind: 'ready' },
    ignored: [],
    manifest: MANIFEST,
    installedAt: '2026-10-29T10:00:00Z',
    choices: { enabled: true, projects: {}, revoked: [], settings: {} },
    asks: [],
    secretKeys: [],
    update: null,
    commands: [],
    commandsApproved: true,
    verified: true,
    seal: null,
    withdrawn: null,
    inStore: null,
    ...over,
  };
}

const LISTING: BrowseListing = {
  path: '/home/escouade/plugins',
  parent: '/home/escouade',
  home: '/home/escouade',
  repo: false,
  entries: [
    { name: 'mon-theme', path: '/home/escouade/plugins/mon-theme', repo: true, branch: 'main' },
    { name: 'autre', path: '/home/escouade/plugins/autre', repo: false },
  ],
  more: 0,
};

let before: Poste;

beforeEach(() => {
  setLang('fr');
  resetApp({ projects: [project({ id: 'p1', name: 'demo-api' })] });
  plugins.list = [];
  plugins.install = null;
  plugins.error = null;
  plugins.page = { kind: 'installed' };
  plugins.icons = {};
  plugins.rows = {};
  plugins.ahead = [];
  // The page escouade-server serves.
  before = setPoste(browserPoste);
});

afterEach(() => {
  setPoste(before);
  vi.restoreAllMocks();
});

describe('the view Plugins in the browser (BC-4)', () => {
  it('is on the rail, and opens on the plugins installed', async () => {
    fakeBackend({ plugins_list: () => [installed()], store_view: () => store() });
    app.ui.view = 'project';
    render(ProjectRail);
    await userEvent.click(screen.getByRole('button', { name: 'Plugins' }));
    expect(app.ui.view).toBe('plugins');
    render(PluginsView);
    const table = await screen.findByRole('table', { name: 'Ajoutés' });
    expect(table.textContent).toContain('Contraste élevé');
    // Its page, its tabs (its settings among them), as on the desktop.
    plugins.page = { kind: 'plugin', id: MANIFEST.id, tab: 'overview' };
    expect(await screen.findByRole('tab', { name: /Réglages/ })).toBeTruthy();
  });

  it('installs from the store by the commands served, as on the desktop', async () => {
    const backend = fakeBackend({
      store_view: () => store(),
      plugins_list: () => [],
      plugin_inspect_store: () => preview(),
      plugin_install: () => installed(),
    });
    plugins.page = { kind: 'storePlugin', id: MANIFEST.id, tab: 'overview' };
    render(PluginsView);
    await userEvent.click(await screen.findByRole('button', { name: 'Installer la v1.0.0' }));
    expect(backend.called('plugin_inspect_store')[0].args).toEqual({ id: MANIFEST.id, version: null });
    expect(plugins.install?.kind).toBe('preview');
    const dialog = await screen.findByRole('dialog');
    expect(dialog.textContent).toContain('Vérifié par Escouade');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Installer' }));
    expect(backend.called('plugin_install')[0].args).toEqual({ token: 'tok-1' });
    expect(plugins.list.map((p) => p.id)).toEqual([MANIFEST.id]);
  });

  it('installs from a git repository by the commands served', async () => {
    const backend = fakeBackend({
      plugins_list: () => [],
      plugin_inspect_git: () => preview({ origin: { kind: 'git', url: 'https://github.com/x/y', tag: 'v1.0.0' }, verified: false }),
    });
    plugins.fromGit('https://github.com/x/y', 'v1.0.0');
    render(InstallModal, { step: plugins.install! });
    await userEvent.click(screen.getByRole('button', { name: 'Lire le plugin' }));
    expect(backend.called('plugin_inspect_git')[0].args).toEqual({ url: 'https://github.com/x/y', tag: 'v1.0.0' });
    expect(plugins.install?.kind).toBe('preview');
  });

  it('« Depuis un dossier… » is a folder of the server: fs_browse, then plugin_inspect_folder on its path, no dialog', async () => {
    const pick = vi.spyOn(browserPoste, 'pick');
    const backend = fakeBackend({
      plugins_list: () => [],
      fs_browse: () => LISTING,
      plugin_inspect_folder: (a: { path: string }) => preview({ origin: { kind: 'folder', path: a.path }, verified: false }),
    });
    render(PluginsView);
    await userEvent.click(await screen.findByRole('button', { name: 'Depuis un dossier…' }));
    expect(pick).not.toHaveBeenCalled();
    expect(plugins.install?.kind).toBe('folder');
    const dialog = await screen.findByRole('dialog', { name: 'Installer depuis un dossier du serveur' });
    const read = within(dialog).getByRole('button', { name: 'Lire le plugin' });
    expect(read).toBeDisabled();
    await userEvent.click(await within(dialog).findByRole('button', { name: /^mon-theme/ }));
    expect(within(dialog).getByRole('textbox', { name: 'Dossier du plugin' })).toHaveValue('/home/escouade/plugins/mon-theme');
    await userEvent.click(read);
    expect(backend.called('fs_browse')).toHaveLength(1);
    expect(backend.called('plugin_inspect_folder')[0].args).toEqual({ path: '/home/escouade/plugins/mon-theme' });
    expect(plugins.install?.kind).toBe('preview');
  });

  it('a path typed is read too, and a refusal of the core stays in the window', async () => {
    const backend = fakeBackend({
      fs_browse: () => LISTING,
      plugin_inspect_folder: () => {
        throw { message: 'Aucun escouade-plugin.json dans /srv/rien', problems: [] };
      },
    });
    await plugins.fromFolder();
    render(InstallModal, { step: plugins.install! });
    await userEvent.type(screen.getByRole('textbox', { name: 'Dossier du plugin' }), '  /srv/rien ');
    await userEvent.click(screen.getByRole('button', { name: 'Lire le plugin' }));
    expect(backend.called('plugin_inspect_folder')[0].args).toEqual({ path: '/srv/rien' });
    expect((await screen.findByRole('alert')).textContent).toContain('Aucun escouade-plugin.json');
    expect(plugins.install?.kind).toBe('folder');
  });

  it('refuses a folder in development, and says so: plugin_inspect_dev is never asked', async () => {
    const pick = vi.spyOn(browserPoste, 'pick');
    const backend = fakeBackend({ plugins_list: () => [] });
    plugins.page = { kind: 'dev' };
    render(PluginsView);
    await userEvent.click(await screen.findByRole('button', { name: 'Charger un dossier…' }));
    expect(pick).not.toHaveBeenCalled();
    expect(backend.called('plugin_inspect_dev')).toEqual([]);
    expect(plugins.install).toBeNull();
    expect(app.toasts.at(-1)).toMatchObject({ kind: 'error', text: expect.stringContaining('pas dans le navigateur') });
  });

  it('never asks for the links escouade://: none reaches a browser', async () => {
    const backend = fakeBackend({ deep_links_take: () => [{ kind: 'plugin', id: MANIFEST.id }] });
    app.ui.view = 'project';
    await app.takeLinks();
    expect(backend.called('deep_links_take')).toEqual([]);
    expect(app.ui.view).toBe('project');
  });

  it('opens the links of a plugin’s page and of the store in a new tab, noopener,noreferrer', async () => {
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    fakeBackend({ store_view: () => store(), plugins_list: () => [] });
    plugins.page = { kind: 'storePlugin', id: MANIFEST.id, tab: 'overview' };
    render(PluginsView);
    await userEvent.click(await screen.findByRole('button', { name: 'Signaler sur le store' }));
    expect(open).toHaveBeenCalledWith('https://store.escouade.dev/plugins/dev.exemple.high-contrast', '_blank', 'noopener,noreferrer');
  });
});

describe('where the core is', () => {
  it('is elsewhere in the browser and on a server, here in the window', () => {
    expect(coreElsewhere()).toBe(true);
    setPoste(before);
    expect(coreElsewhere()).toBe(false);
    connection.server = { name: 'vps', host: 'vps.exemple.fr' } as never;
    try {
      expect(coreElsewhere()).toBe(true);
    } finally {
      connection.server = null;
    }
  });
});

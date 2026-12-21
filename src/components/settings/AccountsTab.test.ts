import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

// The settings' other tabs have logs (xterm.js): none in jsdom.
vi.mock('../../lib/terminals', () => ({ launchLog: () => ({}), disposeLog() {} }));
// Links open in the user's browser: noted instead.
const opened = vi.hoisted(() => [] as string[]);
vi.mock('../../lib/opener', () => ({ openUrl: vi.fn(async (u: string) => void opened.push(u)), openPath: vi.fn() }));

import { offered } from '../../lib/engines';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import { settingsForm } from '../../lib/settings.svelte';
import type { Account, AccountStatus, ClosedProject } from '../../lib/types';
import {
  agent,
  AGY_ENGINE,
  BARE_ENGINE,
  CURSOR_ENGINE,
  CLAUDE_ENGINE,
  GEMINI_ENGINE,
  GROK_ENGINE,
  VIBE_ENGINE,
  fakeBackend,
  project,
  resetApp,
  SETTINGS,
  usageOf,
} from '../../test/ipc';
import SettingsModal from '../modals/SettingsModal.svelte';
import InstallModal from '../plugins/InstallModal.svelte';
import type { PluginPreview } from '../../lib/plugins';
import { plugins } from '../../lib/plugins-view.svelte';
import { FIRST_HAND, firstHandPlugins, installedPlugin } from '../../test/plugins';
import { afterGesture } from '../../test/settings';

const PRINCIPAL: Account = { id: 'principal', name: 'Principal', configDir: '', claudePath: '', active: true };
const PRO: Account = { id: 'pro', name: 'Pro', configDir: 'C:\\Users\\ada\\.escouade\\claude\\pro', claudePath: '', active: true };

const status = (over: Record<string, Partial<AccountStatus>> = {}) => {
  const all: Record<string, AccountStatus> = {
    principal: { connected: true, email: 'ada@atlas.dev', dir: 'C:\\Users\\ada\\.claude', stamp: 'principal-sign-in', ...over.principal },
    pro: { connected: false, email: null, dir: PRO.configDir, stamp: null, ...over.pro },
  };
  return (a: { id: string }) => all[a.id];
};

const backend = (over: Record<string, (a: any) => unknown> = {}) =>
  fakeBackend({ account_status: status(), save_settings: () => [], ...over });

/** The row of the account shown as `name`. */
const row = (name: string) => screen.getByRole('listitem', { name });
const names = () => screen.getAllByRole('listitem').map((li) => li.getAttribute('aria-label'));

describe('AccountsTab', () => {
  beforeEach(() => {
    resetApp();
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, PRO] };
    app.modal = { kind: 'settings', page: 'accounts' };
  });

  it('sets « Projection des quotas » at once, past 80 % by default, with the app’s other settings as they are, the draft left as it is', async () => {
    const b = backend();
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^(Avancé|Advanced)/ }));
    const projection = screen.getByRole('group', { name: 'Projection des quotas' });
    const choice = (name: string) => within(projection).getByRole('button', { name });
    expect(
      within(projection)
        .getAllByRole('button')
        .map((c) => c.textContent?.trim()),
    ).toEqual(['Au-delà de 80 %', 'Toujours', 'Jamais']);
    expect(choice('Au-delà de 80 %')).toHaveAttribute('aria-pressed', 'true');
    await userEvent.click(choice('Toujours'));
    expect(choice('Toujours')).toHaveAttribute('aria-pressed', 'true');
    expect(app.settings.quotaProjection).toBe('always');
    expect(b.called('save_settings')).toHaveLength(1);
    expect(b.called('save_settings')[0].args.settings).toMatchObject({ quotaProjection: 'always', accounts: [PRINCIPAL, PRO] });
    await userEvent.click(choice('Jamais'));
    expect(b.called('save_settings')[1].args.settings).toMatchObject({ quotaProjection: 'off' });
  });

  it('has « Économies du cache dans la barre d’état » off by default in Avancé, and saves it at once (ESC-421)', async () => {
    const b = backend();
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^(Avancé|Advanced)/ }));
    const on = screen.getByRole('switch', { name: 'Économies du cache dans la barre d’état' });
    expect(on).not.toBeChecked();
    expect(screen.getByText(/ce que le cache des agents a fait économiser depuis minuit/)).toBeInTheDocument();
    await userEvent.click(on);
    expect(on).toBeChecked();
    await waitFor(() => expect(b.called('save_settings').at(-1)?.args.settings).toMatchObject({ cacheSavingsInBar: true }));
  });

  it('reads « Projection des quotas » saved before 2.0.2 as a switch: off is « Jamais »', async () => {
    backend();
    (app.settings as { quotaProjection: unknown }).quotaProjection = false;
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^(Avancé|Advanced)/ }));
    const projection = screen.getByRole('group', { name: 'Projection des quotas' });
    expect(within(projection).getByRole('button', { name: 'Jamais' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('sets « Changer de compte à » at once, « À la limite » by default, and says what it changes', async () => {
    const b = backend();
    render(SettingsModal, { page: 'accounts' });
    const at = screen.getByRole('group', { name: 'Changer de compte à' });
    expect(
      within(at)
        .getAllByRole('button')
        .map((x) => x.textContent),
    ).toEqual(['80 %', '90 %', '95 %', 'À la limite']);
    // Settings saved before it had none: the limit, as before.
    expect(within(at).getByRole('button', { name: 'À la limite' })).toHaveAttribute('aria-pressed', 'true');
    expect(
      screen.getByText('Un agent passe sur un autre compte de son harness à la fin de son tour quand sa fenêtre de 5 h atteint ce seuil.'),
    ).toBeInTheDocument();
    await userEvent.click(within(at).getByRole('button', { name: '95 %' }));
    expect(within(at).getByRole('button', { name: '95 %' })).toHaveAttribute('aria-pressed', 'true');
    expect(app.settings.switchAt).toBe(95);
    expect(b.called('save_settings')).toHaveLength(1);
    expect(b.called('save_settings')[0].args.settings).toMatchObject({ switchAt: 95, accounts: [PRINCIPAL, PRO] });
    // Not part of the draft: nothing to save, nothing to cancel.
  });

  it('says « Changer de compte à » in English', () => {
    backend();
    setLang('en');
    app.settings = { ...app.settings, switchAt: 90 };
    render(SettingsModal, { page: 'accounts' });
    const at = screen.getByRole('group', { name: 'Switch accounts at' });
    expect(within(at).getByRole('button', { name: '90%' })).toHaveAttribute('aria-pressed', 'true');
    expect(within(at).getByRole('button', { name: 'At the limit' })).toBeInTheDocument();
    setLang('fr');
  });

  it('comes after « Claude Code » and shows each account, its folder and whether it is signed in', async () => {
    const b = backend();
    render(SettingsModal, { page: 'accounts' });
    expect(within(screen.getByRole('navigation')).getByRole('button', { name: 'Comptes et harness' })).toHaveAttribute(
      'aria-current',
      'page',
    );
    expect(names()).toEqual(['Principal', 'Pro']);
    expect(await within(row('Principal')).findByText('Connecté · ada@atlas.dev')).toBeInTheDocument();
    expect(within(row('Principal')).getByText('~/.claude')).toBeInTheDocument();
    expect(await within(row('Pro')).findByText('Pas connecté')).toBeInTheDocument();
    expect(within(row('Pro')).getByText('~/.escouade/claude/pro')).toBeInTheDocument();
    expect(b.called('account_status').map((c) => c.args.id)).toEqual(['principal', 'pro']);
    // Its own claude, else the settings' one.
    expect(within(row('Pro')).getByRole('textbox', { name: 'Exécutable' })).toHaveAttribute('placeholder', 'Celui des réglages');
    // Not signed in: « Se connecter… »; signed in, « Se reconnecter… ».
    expect(within(row('Pro')).getByRole('button', { name: 'Se connecter…' })).toBeInTheDocument();
    expect(within(row('Principal')).queryByRole('button', { name: 'Se connecter…' })).not.toBeInTheDocument();
    expect(within(row('Principal')).getByRole('button', { name: 'Se reconnecter…' })).toBeInTheDocument();
    expect(within(row('Pro')).queryByRole('button', { name: 'Se reconnecter…' })).not.toBeInTheDocument();
    // The machine's account is told, and goes like any other (ESC-128).
    expect(within(row('Principal')).getByText('Compte de la machine')).toBeInTheDocument();
    expect(within(row('Pro')).queryByText('Compte de la machine')).not.toBeInTheDocument();
    expect(within(row('Principal')).getByRole('button', { name: 'Supprimer' })).toBeInTheDocument();
    expect(within(row('Pro')).getByRole('button', { name: 'Supprimer' })).toBeInTheDocument();
    // Saved at once: nothing left for « Enregistrer ».
  });

  it('says what an account at rest, Principal on an API key or a sign-in out of date is', async () => {
    backend({ account_status: status({ principal: { connected: false, email: null }, pro: { connected: true, email: 'ada@pro.dev' } }) });
    app.settings.accounts = [PRINCIPAL, { ...PRO, active: false }];
    app.usage = {
      ...app.usage,
      accounts: [
        usageOf('principal', { connected: false, reason: 'Pas connecté', updatedAt: 0 }),
        usageOf('pro', { reason: 'Connexion expirée : relance Claude Code pour ce compte.', updatedAt: 0 }),
      ],
    };
    render(SettingsModal, { page: 'accounts' });
    expect(await within(row('Principal')).findByText('Pas connecté par un compte claude.ai (clé d’API ?)')).toBeInTheDocument();
    expect(within(row('Principal')).getByRole('button', { name: 'Se connecter…' })).toBeInTheDocument();
    expect(await within(row('Pro')).findByText('Inactif')).toBeInTheDocument();
    expect(within(row('Pro')).getByText('Connexion expirée : relance Claude Code pour ce compte.')).toBeInTheDocument();
    // Expired: a sign-in again gets it a new token.
    expect(within(row('Pro')).getByRole('button', { name: 'Se connecter…' })).toBeInTheDocument();
  });

  it('renames an account and gives it its own claude, as the backend saves them', async () => {
    const b = backend({
      account_update: (a: { account: Account }) => [PRINCIPAL, { ...a.account, name: a.account.name.trim() }],
    });
    render(SettingsModal, { page: 'accounts' });
    const name = within(row('Pro')).getByRole('textbox', { name: 'Nom' });
    await userEvent.clear(name);
    await userEvent.type(name, ' Boulot {Enter}');
    await waitFor(() => expect(b.called('account_update')).toHaveLength(1));
    expect(b.called('account_update')[0].args.account).toEqual({ ...PRO, name: ' Boulot ' });
    await waitFor(() => expect(names()).toEqual(['Principal', 'Boulot']));
    expect(app.settings.accounts[1].name).toBe('Boulot');
    const exe = within(row('Boulot')).getByRole('textbox', { name: 'Exécutable' });
    await userEvent.type(exe, 'C:\\outils\\claude.exe');
    await userEvent.tab();
    await waitFor(() => expect(b.called('account_update')).toHaveLength(2));
    expect(b.called('account_update')[1].args.account).toEqual({ ...PRO, name: 'Boulot', claudePath: 'C:\\outils\\claude.exe' });
    // Left as it was: nothing sent.
    await userEvent.click(within(row('Boulot')).getByRole('textbox', { name: 'Nom' }));
    await userEvent.tab();
    expect(b.called('account_update')).toHaveLength(2);
  });

  it('gives an account of a harness without a quota a budget of the day, saved as the backend has it (ESC-45)', async () => {
    const OC: Account = { id: 'oc', name: 'Local', engine: 'codex', configDir: 'C:\\oc', claudePath: '', active: true };
    app.engines = [CLAUDE_ENGINE, BARE_ENGINE];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, OC] };
    const b = backend({
      account_status: (a: { id: string }) => (a.id === 'oc' ? { connected: true, email: null, dir: 'C:\\oc', stamp: null } : status()(a)),
      account_update: (a: { account: Account }) => [PRINCIPAL, a.account],
    });
    render(SettingsModal, { page: 'accounts' });
    // Claude Code has its quota: no budget.
    expect(within(row('Principal')).queryByRole('textbox', { name: 'Budget par jour ($)' })).not.toBeInTheDocument();
    const field = within(row('Local')).getByRole('textbox', { name: 'Budget par jour ($)' });
    expect(field).toHaveAttribute('placeholder', 'Aucun');
    expect(field).toHaveAccessibleDescription(/pilote auto se met en pause jusqu’à minuit/);
    await userEvent.type(field, '2,5');
    await userEvent.tab();
    await waitFor(() => expect(b.called('account_update')).toHaveLength(1));
    expect(b.called('account_update')[0].args.account).toEqual({ ...OC, dailyBudget: 2.5 });
    await waitFor(() => expect(app.settings.accounts[1].dailyBudget).toBe(2.5));
    // Not an amount: refused, as it was.
    const now = within(row('Local')).getByRole('textbox', { name: 'Budget par jour ($)' });
    await userEvent.clear(now);
    await userEvent.type(now, '-3');
    await userEvent.tab();
    expect(await within(row('Local')).findByRole('alert')).toHaveTextContent('Le budget par jour est un montant en dollars, positif.');
    expect(now).toHaveValue('2.5');
    expect(b.called('account_update')).toHaveLength(1);
    // Emptied: no budget.
    await userEvent.clear(now);
    await userEvent.tab();
    await waitFor(() => expect(b.called('account_update')).toHaveLength(2));
    expect(b.called('account_update')[1].args.account.dailyBudget).toBeNull();
  });

  it('links a Cursor account to its dashboard, with neither cost nor budget, and gives its key again (ESC-43)', async () => {
    const CURSOR_MAIN: Account = {
      id: 'principal-cursor',
      name: 'Principal',
      engine: 'cursor',
      configDir: '',
      claudePath: '',
      active: true,
    };
    const TEAM: Account = { id: 'equipe', name: 'Équipe', engine: 'cursor', configDir: 'C:\equipe', claudePath: '', active: true };
    app.engines = [CLAUDE_ENGINE, CURSOR_ENGINE];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, CURSOR_MAIN, TEAM] };
    opened.length = 0;
    backend({
      account_status: (a: { id: string }) =>
        a.id === 'equipe'
          ? { connected: true, email: 'clé …abcd', dir: 'C:\equipe', stamp: null }
          : a.id === 'principal-cursor'
            ? { connected: true, email: null, dir: 'C:\Users\ada\.cursor', stamp: null }
            : status()(a),
    });
    render(SettingsModal, { page: 'accounts' });
    const team = screen.getAllByRole('listitem', { name: 'Équipe' })[0];
    expect(await within(team).findByText('Connecté · clé …abcd')).toBeInTheDocument();
    // Neither its cost of the day nor a budget: Cursor tells none.
    expect(within(team).queryByText(/Aujourd’hui/)).not.toBeInTheDocument();
    expect(within(team).queryByRole('textbox', { name: 'Budget par jour ($)' })).not.toBeInTheDocument();
    await userEvent.click(within(team).getByRole('button', { name: 'Usage sur grok.com' }));
    expect(opened).toEqual(['https://grok.com/dashboard/usage']);
    // Its key, given again; the machine's signs in by agent login.
    await userEvent.click(within(team).getByRole('button', { name: 'Changer la clé…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'equipe' });
  });

  describe('Cursor CLI became Grok Build (GB-6)', () => {
    const CURSOR_MAIN: Account = {
      id: 'principal-cursor',
      name: 'Principal',
      engine: 'cursor',
      configDir: '',
      claudePath: '',
      active: true,
    };
    const TEAM: Account = {
      id: 'equipe',
      name: 'Équipe',
      engine: 'cursor',
      configDir: 'C:\\equipe',
      claudePath: '',
      active: true,
      apiKey: true,
    };
    const GROK_PREVIEW = (): PluginPreview => {
      const view = installedPlugin(FIRST_HAND.grok);
      return {
        token: 'tok-grok',
        icon: null,
        id: view.id,
        name: view.name,
        version: view.version,
        description: '',
        origin: { kind: 'store', version: view.version } as PluginPreview['origin'],
        fingerprint: `store:${'b'.repeat(64)}`,
        declarative: false,
        refusal: null,
        asks: [],
        previous: null,
        grown: [],
        manifest: view.manifest!,
        verified: true,
        unverified: null,
      };
    };
    const cursorStatus = (a: { id: string }) =>
      a.id === 'equipe'
        ? { connected: true, email: 'clé …abcd', dir: 'C:\\equipe', stamp: null }
        : a.id === 'principal-cursor'
          ? { connected: true, email: null, dir: 'C:\\Users\\ada\\.cursor', stamp: null }
          : status()(a);

    beforeEach(() => {
      app.engines = [CLAUDE_ENGINE, CURSOR_ENGINE, GROK_ENGINE];
      app.settings = { ...SETTINGS, accounts: [PRINCIPAL, CURSOR_MAIN, TEAM] };
      plugins.install = null;
    });

    it('says it in Cursor’s card, and « Passer à Grok Build » installs its plugin by the window of consent, nothing before « Installer »', async () => {
      const b = backend({
        account_status: cursorStatus,
        plugins_list: () => firstHandPlugins('grok'),
        plugin_inspect_store: () => GROK_PREVIEW(),
        plugin_install: () => installedPlugin(FIRST_HAND.grok),
      });
      await plugins.load();
      render(SettingsModal, { page: 'accounts' });
      const card = screen.getByRole('region', { name: 'Cursor CLI (ancien)' });
      const band = within(card).getByTestId('cursor-to-grok');
      expect(band).toHaveTextContent('Cursor CLI est devenu Grok Build. Tes agents restent sur Cursor : tu passes chacun quand tu veux.');
      // Only in Cursor's card.
      expect(screen.getAllByTestId('cursor-to-grok')).toHaveLength(1);
      // Grok not installed: no account is offered to connect there yet.
      expect(screen.queryByRole('button', { name: /dans Grok Build$/ })).not.toBeInTheDocument();
      await fireEvent.click(within(band).getByRole('button', { name: 'Passer à Grok Build' }));
      // The settings closed, the view Plugins, the plugin read from the store and shown before anything is installed.
      await waitFor(() => expect(plugins.install?.kind).toBe('preview'));
      expect(b.called('plugin_inspect_store')[0].args).toEqual({ id: 'dev.escouade.grok', version: null });
      expect(app.modal).toBeNull();
      expect(app.ui.view).toBe('plugins');
      expect(b.called('plugin_install')).toHaveLength(0);
      render(InstallModal, { step: plugins.install! });
      const dialog = await screen.findByRole('dialog', { name: 'Installer Grok Build ?' });
      expect(dialog.textContent).toContain('Grok Build');
      await userEvent.click(within(dialog).getByRole('button', { name: 'Installer' }));
      expect(b.called('plugin_install')[0].args).toEqual({ token: 'tok-grok' });
      expect(plugins.list.some((p) => p.id === 'dev.escouade.grok')).toBe(true);
      // Nothing of Cursor's touched.
      for (const cmd of ['account_update', 'account_remove', 'account_key', 'save_settings']) expect(b.called(cmd)).toHaveLength(0);
      expect(app.settings.accounts).toEqual([PRINCIPAL, CURSOR_MAIN, TEAM]);
    });

    it('once Grok Build is installed, offers each Cursor account « Connecter dans Grok Build », a new Grok account of its name', async () => {
      const b = backend({ account_status: cursorStatus });
      await plugins.load();
      render(SettingsModal, { page: 'accounts' });
      const card = screen.getByRole('region', { name: 'Cursor CLI (ancien)' });
      expect(within(card).getByTestId('cursor-to-grok')).toHaveTextContent(
        'Grok Build est installé. Connecte chaque compte ci-dessous, puis passe tes agents un à un par « Continuer sur Grok Build », dans le menu de l’agent.',
      );
      expect(within(card).queryByRole('button', { name: 'Passer à Grok Build' })).not.toBeInTheDocument();
      const team = within(card).getByRole('listitem', { name: 'Équipe' });
      const main = within(card).getByRole('listitem', { name: 'Principal' });
      expect(within(main).getByRole('button', { name: 'Connecter Principal dans Grok Build' })).toHaveTextContent(
        'Connecter dans Grok Build',
      );
      // Only Cursor's accounts: none in Claude Code's card nor in Grok Build's.
      expect(screen.getAllByRole('button', { name: /^Connecter .* dans Grok Build$/ })).toHaveLength(2);
      await fireEvent.click(within(team).getByRole('button', { name: 'Connecter Équipe dans Grok Build' }));
      expect(app.modal).toEqual({ kind: 'account', engine: 'grok', fromCursor: 'equipe', back: 'accounts' });
      for (const cmd of ['account_create', 'account_update', 'account_remove', 'account_key', 'save_settings'])
        expect(b.called(cmd)).toHaveLength(0);
      expect(app.settings.accounts).toEqual([PRINCIPAL, CURSOR_MAIN, TEAM]);
    });
  });

  it('shows what a Vibe account spent today with its budget, links Mistral’s console and gives its key again (ESC-267)', async () => {
    const TEAM: Account = { id: 'vibe-equipe', name: 'Équipe', engine: 'vibe', configDir: 'C:\\equipe', claudePath: '', active: true };
    app.engines = [CLAUDE_ENGINE, VIBE_ENGINE];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, TEAM] };
    app.usage = { ...app.usage, accounts: [{ ...usageOf('vibe-equipe', {}), todayCost: 0.37 }] };
    opened.length = 0;
    backend({
      account_status: (a: { id: string }) =>
        a.id === 'vibe-equipe' ? { connected: true, email: 'clé …wxyz', dir: 'C:\\equipe', stamp: null } : status()(a),
    });
    render(SettingsModal, { page: 'accounts' });
    const team = screen.getAllByRole('listitem', { name: 'Équipe' })[0];
    expect(await within(team).findByText('Connecté · clé …wxyz')).toBeInTheDocument();
    // Its cost told, no quota: the day's cost and a budget stand in, and its usage is on Mistral's console.
    expect(within(team).getByText('0,37 $')).toBeInTheDocument();
    expect(within(team).getByRole('textbox', { name: 'Budget par jour ($)' })).toBeInTheDocument();
    await userEvent.click(within(team).getByRole('button', { name: 'Usage sur admin.mistral.ai' }));
    expect(opened).toEqual(['https://admin.mistral.ai/organization/usage']);
    await userEvent.click(within(team).getByRole('button', { name: 'Changer la clé…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'vibe-equipe' });
  });

  it('links an Antigravity account to its plans, says its quota is in its /usage, and gives its key again (ESC-271)', async () => {
    const AGY_MAIN: Account = { id: 'principal-agy', name: 'Principal', engine: 'agy', configDir: '', claudePath: '', active: true };
    const TEAM: Account = { id: 'agy-equipe', name: 'Équipe', engine: 'agy', configDir: 'C:\\equipe', claudePath: '', active: true };
    app.engines = [CLAUDE_ENGINE, AGY_ENGINE];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, AGY_MAIN, TEAM] };
    opened.length = 0;
    backend({
      account_status: (a: { id: string }) =>
        a.id === 'agy-equipe'
          ? { connected: true, email: 'clé …wxyz', dir: 'C:\\equipe', stamp: null }
          : a.id === 'principal-agy'
            ? { connected: false, email: null, dir: 'C:\\Users\\ada\\.gemini', stamp: null }
            : status()(a),
    });
    render(SettingsModal, { page: 'accounts' });
    const team = screen.getAllByRole('listitem', { name: 'Équipe' })[0];
    expect(await within(team).findByText('Connecté · clé …wxyz')).toBeInTheDocument();
    // Neither cost nor budget: Antigravity tells tokens alone.
    expect(within(team).queryByRole('textbox', { name: 'Budget par jour ($)' })).not.toBeInTheDocument();
    const usage = within(team).getByRole('button', { name: 'Usage sur antigravity.google' });
    await userEvent.hover(usage);
    expect(await screen.findByRole('tooltip')).toHaveTextContent(
      /son quota \(par groupe de modèles, hebdomadaire\) se lit par \/usage dans son interface/,
    );
    await userEvent.unhover(usage);
    await userEvent.click(usage);
    expect(opened).toEqual(['https://antigravity.google/docs/plans']);
    await userEvent.click(within(team).getByRole('button', { name: 'Changer la clé…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'agy-equipe' });
    // The machine's, not signed in: by agy in a terminal.
    const main = screen.getAllByRole('listitem', { name: 'Principal' }).find((l) => within(l).queryByText('Usage sur antigravity.google'))!;
    await userEvent.click(within(main).getByRole('button', { name: 'Se connecter…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'principal-agy' });
  });

  it('links a Gemini account to its usage, signs one in by Google and gives another its key again (ESC-275)', async () => {
    const MAIN: Account = { id: 'principal-gemini', name: 'Principal', engine: 'gemini', configDir: '', claudePath: '', active: true };
    const PERSO: Account = { id: 'gemini-perso', name: 'Perso', engine: 'gemini', configDir: 'C:\\perso', claudePath: '', active: true };
    const CLE: Account = { ...PERSO, id: 'gemini-cle', name: 'Clé', configDir: 'C:\\cle', apiKey: true };
    app.engines = [CLAUDE_ENGINE, GEMINI_ENGINE];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, MAIN, PERSO, CLE] };
    opened.length = 0;
    backend({
      account_status: (a: { id: string }) =>
        a.id === 'gemini-cle'
          ? { connected: true, email: 'clé …wxyz', dir: 'C:\\cle', stamp: null }
          : a.id === 'gemini-perso'
            ? { connected: true, email: 'moi@exemple.fr', dir: 'C:\\perso', stamp: 't' }
            : a.id === 'principal-gemini'
              ? { connected: true, email: null, dir: 'C:\\Users\\ada\\.gemini', stamp: null }
              : status()(a),
    });
    render(SettingsModal, { page: 'accounts' });
    const cle = screen.getAllByRole('listitem', { name: 'Clé' })[0];
    expect(await within(cle).findByText('Connecté · clé …wxyz')).toBeInTheDocument();
    expect(within(cle).queryByRole('textbox', { name: 'Budget par jour ($)' })).not.toBeInTheDocument();
    const usage = within(cle).getByRole('button', { name: 'Usage sur aistudio.google.com' });
    await userEvent.hover(usage);
    expect(await screen.findByRole('tooltip')).toHaveTextContent(/son usage se lit par \/stats dans son interface/);
    await userEvent.unhover(usage);
    await userEvent.click(usage);
    expect(opened).toEqual(['https://aistudio.google.com/usage']);
    await userEvent.click(within(cle).getByRole('button', { name: 'Changer la clé…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'gemini-cle' });
    // Signed in to Google by gemini in its folder: signed in again there.
    const perso = screen.getAllByRole('listitem', { name: 'Perso' })[0];
    expect(await within(perso).findByText('Connecté · moi@exemple.fr')).toBeInTheDocument();
    await userEvent.click(within(perso).getByRole('button', { name: 'Se reconnecter…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'gemini-perso' });
    // The machine's: a key of the app's, nothing to sign in here (~/.gemini is never touched).
    const main = screen
      .getAllByRole('listitem', { name: 'Principal' })
      .find((l) => within(l).queryByText('Usage sur aistudio.google.com'))!;
    expect(within(main).queryByRole('button', { name: /Se connecter|Se reconnecter|Changer la clé/ })).not.toBeInTheDocument();
  });

  it('gauges a Grok Build account by its plan’s usage limit, signs one in again in its folder and gives another its key (GB-4, GB-9)', async () => {
    const MAIN: Account = { id: 'principal-grok', name: 'Principal', engine: 'grok', configDir: '', claudePath: '', active: true };
    const PERSO: Account = {
      id: 'grok-perso',
      name: 'Perso',
      engine: 'grok',
      configDir: '/home/ada/grok/perso',
      claudePath: '',
      active: true,
    };
    const CLE: Account = { ...PERSO, id: 'grok-cle', name: 'Clé', configDir: '/home/ada/grok/cle', apiKey: true };
    const NEUF: Account = { ...PERSO, id: 'grok-neuf', name: 'Neuf', configDir: '/home/ada/grok/neuf' };
    app.engines = [CLAUDE_ENGINE, GROK_ENGINE];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, MAIN, PERSO, CLE, NEUF] };
    // What `grok usage --json` told of its folder's account (GB-9): half its plan's limit used, reset in four days.
    app.usage = {
      ...app.usage,
      accounts: [
        usageOf('principal'),
        usageOf('grok-perso', { engine: 'grok', meters: [{ minutes: null, pct: 51, resetsAt: app.now + 4 * 86_400_000 }] }),
      ],
    };
    opened.length = 0;
    backend({
      account_status: (a: { id: string }) =>
        a.id === 'grok-cle'
          ? { connected: true, email: 'clé …wxyz', dir: CLE.configDir, stamp: null }
          : a.id === 'grok-perso'
            ? { connected: true, email: null, dir: PERSO.configDir, stamp: 't' }
            : a.id === 'grok-neuf'
              ? { connected: false, email: null, dir: NEUF.configDir, stamp: null }
              : a.id === 'principal-grok'
                ? { connected: true, email: null, dir: '/home/ada/.grok', stamp: 't' }
                : status()(a),
    });
    render(SettingsModal, { page: 'accounts' });
    // Every account's status read first.
    const neuf = screen.getAllByRole('listitem', { name: 'Neuf' })[0];
    const signIn = await within(neuf).findByRole('button', { name: 'Se connecter…' });
    // Its key: its end shown, no budget, its gauge not read yet; no link to grok.com any more.
    const cle = screen.getAllByRole('listitem', { name: 'Clé' })[0];
    expect(await within(cle).findByText('Connecté · clé …wxyz')).toBeInTheDocument();
    expect(within(cle).queryByRole('textbox', { name: 'Budget par jour ($)' })).not.toBeInTheDocument();
    expect(within(cle).getByRole('meter', { name: 'Crédits du mois' })).toHaveAttribute('aria-valuenow', '0');
    expect(screen.queryByRole('button', { name: 'Usage sur grok.com' })).not.toBeInTheDocument();
    await userEvent.click(within(cle).getByRole('button', { name: 'Changer la clé…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'grok-cle' });
    // Signed in by grok login in its folder (its GROK_HOME): signed in again there.
    const perso = screen.getAllByRole('listitem', { name: 'Perso' })[0];
    expect(await within(perso).findByText('Connecté')).toBeInTheDocument();
    expect(within(perso).queryByRole('button', { name: 'Changer la clé…' })).not.toBeInTheDocument();
    // Its gauge: the share of its plan's limit used, and its reset.
    const gauge = within(perso).getByRole('meter', { name: 'Crédits du mois' });
    expect(gauge).toHaveAttribute('aria-valuenow', '51');
    expect(gauge.getAttribute('aria-valuetext')).toMatch(/^51 % · remise à zéro/);
    await userEvent.click(within(perso).getByRole('button', { name: 'Se reconnecter…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'grok-perso' });
    // One not signed in yet: « Se connecter… ».
    await userEvent.click(signIn);
    expect(app.modal).toEqual({ kind: 'account', accountId: 'grok-neuf' });
    // The machine's (~/.grok), a gauge too.
    const main = screen
      .getAllByRole('listitem', { name: 'Principal' })
      .find((l) => within(l).queryByRole('meter', { name: 'Crédits du mois' }));
    expect(main).toBeDefined();
  });

  it('shows what an account of a harness without a quota spent today, in the place of the gauges', async () => {
    const OC: Account = { id: 'oc', name: 'Local', engine: 'codex', configDir: 'C:\\oc', claudePath: '', active: true };
    app.engines = [CLAUDE_ENGINE, BARE_ENGINE];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, OC] };
    app.usage = { ...app.usage, accounts: [usageOf('principal'), usageOf('oc', { engine: 'codex', meters: [], todayCost: 0.42 })] };
    backend();
    render(SettingsModal, { page: 'accounts' });
    expect(within(row('Local')).getByText('0,42 $')).toBeInTheDocument();
    expect(within(row('Local')).getByText('0,42 $').parentElement).toHaveTextContent('Aujourd’hui 0,42 $');
    expect(within(row('Principal')).queryByText(/Aujourd’hui/)).not.toBeInTheDocument();
  });

  it('puts the name back when the backend refuses it', async () => {
    backend({ account_update: () => Promise.reject('Un compte s’appelle déjà « Principal ».') });
    render(SettingsModal, { page: 'accounts' });
    const name = within(row('Pro')).getByRole('textbox', { name: 'Nom' });
    await userEvent.clear(name);
    await userEvent.type(name, 'Principal{Enter}');
    await waitFor(() => expect(app.toasts.map((t) => t.text)).toEqual(['Un compte s’appelle déjà « Principal ».']));
    expect(name).toHaveValue('Pro');
  });

  it('puts the accounts in another order', async () => {
    const b = backend({ account_reorder: (a: { ids: string[] }) => a.ids.map((id) => (id === 'pro' ? PRO : PRINCIPAL)) });
    render(SettingsModal, { page: 'accounts' });
    expect(within(row('Principal')).getByRole('button', { name: 'Monter Principal' })).toBeDisabled();
    expect(within(row('Pro')).getByRole('button', { name: 'Descendre Pro' })).toBeDisabled();
    await userEvent.click(within(row('Principal')).getByRole('button', { name: 'Descendre Principal' }));
    expect(b.called('account_reorder')[0].args.ids).toEqual(['pro', 'principal']);
    await waitFor(() => expect(names()).toEqual(['Pro', 'Principal']));
    await userEvent.click(within(row('Principal')).getByRole('button', { name: 'Monter Principal' }));
    expect(b.called('account_reorder')[1].args.ids).toEqual(['principal', 'pro']);
  });

  it('puts an account at rest, never the last one active', async () => {
    const b = backend({ account_update: (a: { account: Account }) => [PRINCIPAL, a.account] });
    render(SettingsModal, { page: 'accounts' });
    const principal = within(row('Principal')).getByRole('switch', { name: 'Actif' });
    expect(principal).toBeEnabled();
    await userEvent.click(within(row('Pro')).getByRole('switch', { name: 'Actif' }));
    expect(b.called('account_update')[0].args.account).toEqual({ ...PRO, active: false });
    await waitFor(() => expect(within(row('Pro')).getByRole('switch', { name: 'Actif' })).toHaveAttribute('aria-checked', 'false'));
    // Principal is then the only one active.
    expect(principal).toBeDisabled();
    expect(principal).toHaveAccessibleDescription('Il faut au moins un compte actif par harness.');
  });

  it('keeps Principal to projects too, and says which projects no active account serves then', async () => {
    app.projects = [project({ id: 'p1', name: 'demo' }), project({ id: 'p2', name: 'infra' }), project({ id: 'p3', name: 'web' })];
    const pro = { ...PRO, active: false };
    app.settings.accounts = [PRINCIPAL, pro];
    const b = backend({ account_update: (a: { account: Account }) => [a.account, pro] });
    render(SettingsModal, { page: 'accounts' });
    expect(screen.getByRole('status').textContent).toBe('');
    // Its only active account kept to « demo »: asked first (ESC-556), the box back as it was when cancelled.
    const demo = within(row('Principal')).getByRole('checkbox', { name: 'demo' });
    await userEvent.click(demo);
    const ask = screen.getByRole('dialog', { name: 'Réserver « Principal » à « demo » ?' });
    expect(within(ask).getByTestId('reserve-confirm')).toHaveTextContent(
      'C’est ton seul compte Claude Code : tes 2 autres projets (« infra » et « web ») n’en auront plus, leurs agents et leurs tickets ne démarreront plus.',
    );
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    expect(demo).not.toBeChecked();
    expect(b.called('account_update')).toHaveLength(0);
    await userEvent.click(demo);
    await userEvent.click(screen.getByRole('button', { name: 'Réserver quand même' }));
    expect(b.called('account_update')[0].args.account).toEqual({ ...PRINCIPAL, projects: ['p1'] });
    // Pro switched off: no account serves the others any more, and the tab says so.
    const status = screen.getByRole('status');
    await waitFor(() =>
      expect(status).toHaveTextContent(
        'Aucun compte actif de leur harness par défaut ne sert « infra » et « web » : leurs agents et leurs tickets ne démarrent pas.',
      ),
    );
    await userEvent.click(within(row('Principal')).getByRole('checkbox', { name: 'web' }));
    await waitFor(() =>
      expect(status).toHaveTextContent(
        'Aucun compte actif de son harness par défaut ne sert « infra » : ses agents et ses tickets ne démarrent pas.',
      ),
    );
    // The account that holds it named, with « Partager à nouveau » (ESC-556): it serves every project again.
    const away = screen.getByTestId('reserved-away');
    expect(away).toHaveTextContent('« Principal » est réservé à « demo » et « web » : « infra » n’a plus de compte Claude Code actif.');
    await userEvent.click(within(away).getByRole('button', { name: 'Partager à nouveau' }));
    expect(b.called('account_update').at(-1)!.args.account).toEqual({ ...PRINCIPAL, projects: [] });
  });

  it('does not remove an account agents still run on', async () => {
    const b = backend();
    resetApp({
      agents: [
        agent({ id: 'a1', account: 'pro' }),
        agent({ id: 'a2', account: 'pro' }),
        agent({ id: 'a3', account: 'pro', archived: true }),
      ],
    });
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, PRO] };
    app.modal = { kind: 'settings', page: 'accounts' };
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(row('Pro')).getByRole('button', { name: 'Supprimer' }));
    expect(within(row('Pro')).getByRole('alert')).toHaveTextContent('Le compte sert encore à 2 agents.');
    expect(app.modal?.kind).toBe('settings');
    delete app.agents.a2;
    await userEvent.click(within(row('Pro')).getByRole('button', { name: 'Supprimer' }));
    expect(within(row('Pro')).getByRole('alert')).toHaveTextContent('Le compte sert encore à 1 agent.');
    expect(b.called('account_remove')).toHaveLength(0);
  });

  it('removes an account once confirmed, its folder and sign-in with it when the box stays ticked, then comes back to the tab', async () => {
    const b = backend({ account_remove: () => ({ accounts: [PRINCIPAL], problems: [] }) });
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(row('Pro')).getByRole('button', { name: 'Supprimer' }));
    const modal = app.modal;
    if (modal?.kind !== 'confirm') throw new Error(`${modal?.kind}`);
    expect(modal.title).toBe('Supprimer le compte « Pro » ?');
    expect(modal.body).toBe(
      'Les nouveaux agents ne partiront plus dessus. Case décochée, son dossier reste sur le disque, avec sa connexion et ses conversations.',
    );
    expect(modal.option).toEqual({
      label: 'Supprimer aussi son dossier (~/.escouade/claude/pro) et sa connexion Claude Code',
      value: true,
    });
    expect(modal.danger).toBe(true);
    await modal.onConfirm(true);
    expect(b.called('account_remove')[0].args).toEqual({ id: 'pro', purge: true });
    expect(app.settings.accounts).toEqual([PRINCIPAL]);
    expect(app.toasts).toEqual([]);
    expect(app.modal).toEqual({ kind: 'settings', page: 'accounts', resume: true });
    // Cancelled: back to the tab, nothing removed.
    modal.onCancel?.();
    expect(app.modal).toEqual({ kind: 'settings', page: 'accounts', resume: true });
  });

  it('removes only the account when its box is unticked', async () => {
    const b = backend({ account_remove: () => ({ accounts: [PRINCIPAL], problems: [] }) });
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(row('Pro')).getByRole('button', { name: 'Supprimer' }));
    const modal = app.modal;
    if (modal?.kind !== 'confirm') throw new Error(`${modal?.kind}`);
    await modal.onConfirm(false);
    expect(b.called('account_remove')[0].args).toEqual({ id: 'pro', purge: false });
    expect(app.settings.accounts).toEqual([PRINCIPAL]);
  });

  it('names the served machine in the box in the page a server serves, its folder and sign-in being the server’s (ESC-79)', async () => {
    const { setInBrowserPage, connection } = await import('../../lib/connection.svelte');
    const before = setInBrowserPage(true);
    connection.machine = { host: 'vps', user: 'escouade' } as typeof connection.machine;
    try {
      const b = backend({ account_remove: () => ({ accounts: [PRINCIPAL], problems: ['Le dossier n’a pas pu aller à la Corbeille'] }) });
      render(SettingsModal, { page: 'accounts' });
      await userEvent.click(within(row('Pro')).getByRole('button', { name: 'Supprimer' }));
      const modal = app.modal;
      if (modal?.kind !== 'confirm') throw new Error(`${modal?.kind}`);
      expect(modal.option?.label).toBe('Supprimer aussi, sur vps, son dossier (~/.escouade/claude/pro) et sa connexion Claude Code');
      await modal.onConfirm(true);
      expect(b.called('account_remove')[0].args).toEqual({ id: 'pro', purge: true });
      // A server without a desktop: what failed comes back in `problems`, told, the account removed all the same.
      expect(app.settings.accounts).toEqual([PRINCIPAL]);
      expect(app.toasts.map((t) => t.kind)).toEqual(['error']);
    } finally {
      setInBrowserPage(before);
      connection.machine = null;
    }
  });

  it('says what of its folder or its sign-in could not be deleted, the account removed all the same', async () => {
    backend({
      account_remove: () => ({ accounts: [PRINCIPAL], problems: ['Le dossier n’a pas pu aller à la Corbeille'] }),
    });
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(row('Pro')).getByRole('button', { name: 'Supprimer' }));
    const modal = app.modal;
    if (modal?.kind !== 'confirm') throw new Error(`${modal?.kind}`);
    await modal.onConfirm(true);
    expect(app.settings.accounts).toEqual([PRINCIPAL]);
    expect(app.toasts.map((t) => [t.text, t.kind])).toEqual([['Le dossier n’a pas pu aller à la Corbeille', 'error']]);
  });

  it('removes the machine’s account once confirmed, saying the machine stays signed in (ESC-128)', async () => {
    const b = backend({ account_remove: () => ({ accounts: [PRO], problems: [] }) });
    render(SettingsModal, { page: 'accounts' });
    await within(row('Principal')).findByText('Connecté · ada@atlas.dev');
    await userEvent.click(within(row('Principal')).getByRole('button', { name: 'Supprimer' }));
    const modal = app.modal;
    if (modal?.kind !== 'confirm') throw new Error(`${modal?.kind}`);
    expect(modal.title).toBe('Retirer le compte de la machine « Principal » ?');
    expect(modal.body).toBe(
      'Les nouveaux agents ne partiront plus dessus. Claude Code reste connecté sur cette machine : le retirer ne déconnecte rien (~/.claude).',
    );
    expect(modal.confirm).toBe('Retirer');
    // ~/.claude is the machine's: no box to delete it.
    expect(modal.option).toBeUndefined();
    await modal.onConfirm(false);
    expect(b.called('account_remove')[0].args).toEqual({ id: 'principal', purge: false });
    expect(app.settings.accounts).toEqual([PRO]);
  });

  it('opens the window that adds an account, or signs one in', async () => {
    backend();
    render(SettingsModal, { page: 'accounts' });
    // Each harness's group has its own (2.0 design): the window opens on that harness.
    await userEvent.click(screen.getByRole('button', { name: 'Ajouter un compte Claude Code…' }));
    expect(app.modal).toEqual({ kind: 'account', engine: 'claude' });
    // (Rendered here by itself, the tab is still there.)
    await userEvent.click(await within(row('Pro')).findByRole('button', { name: 'Se connecter…' }));
    expect(app.modal).toEqual({ kind: 'account', accountId: 'pro' });
  });

  describe('and the projects closed with their history kept', () => {
    /** A closed project, as `closed_projects` lists it (or an entry it cannot read, with `unreadable`). */
    const closed = (id: string, name: string, over: Partial<ClosedProject> = {}): ClosedProject => ({
      id,
      name,
      color: 'oklch(0.72 0.12 300)',
      path: `C:\\code\\${name}`,
      worktreePerAgent: false,
      agents: 1,
      tickets: 1,
      lastActivity: 1,
      closedAt: 1,
      size: 1024,
      unreadable: false,
      ...over,
    });
    const checkboxes = (name: string) => within(row(name)).queryAllByRole('checkbox');

    beforeEach(() => {
      app.projects = [project({ id: 'p1', name: 'demo' })];
    });

    it('keeps one an account is reserved to in its list, ticked and marked closed, and unticks it like any other', async () => {
      app.settings.accounts = [PRINCIPAL, { ...PRO, projects: ['p1', 'c1'] }];
      const b = backend({
        closed_projects: () => [closed('c1', 'ancien'), closed('c2', 'vieux')],
        account_update: (a: { account: Account }) => [PRINCIPAL, a.account],
      });
      render(SettingsModal, { page: 'accounts' });
      const old = await within(row('Pro')).findByRole('checkbox', { name: 'ancien (fermé)' });
      expect(old).toBeChecked();
      expect(within(row('Pro')).getByRole('checkbox', { name: 'demo' })).toBeChecked();
      // Only the closed projects an account is reserved to: not every closed project, and not on the other accounts.
      expect(within(row('Pro')).queryByRole('checkbox', { name: 'vieux (fermé)' })).not.toBeInTheDocument();
      expect(within(row('Principal')).queryByRole('checkbox', { name: 'ancien (fermé)' })).not.toBeInTheDocument();
      expect(b.called('closed_projects')).toHaveLength(1);
      // The same save as for a project that is open, the closed one gone from the list.
      await userEvent.click(old);
      expect(b.called('account_update')[0].args.account).toEqual({ ...PRO, projects: ['p1'] });
      await waitFor(() => expect(within(row('Pro')).queryByRole('checkbox', { name: 'ancien (fermé)' })).not.toBeInTheDocument());
    });

    it('lights the square of a chip as its box is ticked, open or closed project, and puts it out when unticked', async () => {
      app.settings.accounts = [PRINCIPAL, { ...PRO, projects: ['p1', 'c1'] }];
      backend({
        closed_projects: () => [closed('c1', 'ancien')],
        account_update: (a: { account: Account }) => [PRINCIPAL, a.account],
      });
      render(SettingsModal, { page: 'accounts' });
      const dot = (box: HTMLElement) => box.closest('label')!.querySelector('i')!;
      const old = await within(row('Pro')).findByRole('checkbox', { name: 'ancien (fermé)' });
      const open = within(row('Pro')).getByRole('checkbox', { name: 'demo' });
      expect(dot(open)).toHaveClass('lit');
      expect(dot(old)).toHaveClass('lit');
      expect(dot(open)).toHaveAttribute('aria-hidden', 'true');
      expect(dot(old)).toHaveAttribute('aria-hidden', 'true');
      await userEvent.click(open);
      await waitFor(() => expect(dot(open)).not.toHaveClass('lit'));
      expect(dot(old)).toHaveClass('lit');
      await userEvent.click(open);
      await waitFor(() => expect(dot(open)).toHaveClass('lit'));
      await userEvent.click(old);
      await waitFor(() => expect(within(row('Pro')).queryByRole('checkbox', { name: 'ancien (fermé)' })).not.toBeInTheDocument());
    });

    it('lights every square while nothing is reserved (all the projects), then only those of the projects reserved', async () => {
      app.projects = [project({ id: 'p1', name: 'demo' }), project({ id: 'p2', name: 'autre' })];
      app.settings.accounts = [PRINCIPAL, PRO];
      backend({ account_update: (a: { account: Account }) => [PRINCIPAL, a.account] });
      render(SettingsModal, { page: 'accounts' });
      const dot = (name: string) => within(row('Pro')).getByRole('checkbox', { name }).closest('label')!.querySelector('i')!;
      expect(dot('demo')).toHaveClass('lit');
      expect(dot('autre')).toHaveClass('lit');
      await userEvent.click(within(row('Pro')).getByRole('checkbox', { name: 'demo' }));
      await waitFor(() => expect(dot('autre')).not.toHaveClass('lit'));
      expect(dot('demo')).toHaveClass('lit');
    });

    it('shows the list of an account reserved to a closed project alone, though no project is open', async () => {
      app.projects = [];
      app.settings.accounts = [PRINCIPAL, { ...PRO, projects: ['c1'] }];
      backend({ closed_projects: () => [closed('c1', 'ancien')] });
      render(SettingsModal, { page: 'accounts' });
      expect(await within(row('Pro')).findByRole('checkbox', { name: 'ancien (fermé)' })).toBeChecked();
      expect(within(row('Pro')).getByRole('group', { name: 'Réservé aux projets' })).toBeInTheDocument();
      expect(within(row('Pro')).queryByText(/Tous les projets/)).not.toBeInTheDocument();
      // Principal has nothing to be reserved to: no list, as before.
      expect(within(row('Principal')).queryByRole('group', { name: 'Réservé aux projets' })).not.toBeInTheDocument();
    });

    it('says « Tous les projets » only when nothing at all is reserved, a closed project included', async () => {
      app.settings.accounts = [PRINCIPAL, { ...PRO, projects: ['c1'] }];
      backend({ closed_projects: () => [closed('c1', 'ancien')] });
      render(SettingsModal, { page: 'accounts' });
      await within(row('Pro')).findByRole('checkbox', { name: 'ancien (fermé)' });
      expect(within(row('Pro')).queryByText(/Tous les projets/)).not.toBeInTheDocument();
      expect(within(row('Principal')).getByText('Tous les projets')).toBeInTheDocument();
      // Unticked, the last one: the account is open to every project again.
      app.settings.accounts = [PRINCIPAL, PRO];
      await waitFor(() => expect(within(row('Pro')).getByText('Tous les projets')).toBeInTheDocument());
    });

    it('shows nothing of a project it has no name for: gone from both lists, or a file the app cannot read', async () => {
      app.settings.accounts = [PRINCIPAL, { ...PRO, projects: ['p1', 'gone', 'bad'] }];
      const b = backend({ closed_projects: () => [closed('bad', '', { unreadable: true, path: '', color: '' })] });
      render(SettingsModal, { page: 'accounts' });
      await waitFor(() => expect(b.called('closed_projects')).toHaveLength(1));
      await new Promise((r) => setTimeout(r));
      expect(
        within(row('Pro'))
          .getAllByRole('checkbox')
          .map((c) => c.closest('label')?.textContent?.trim()),
      ).toEqual(['demo']);
      expect(checkboxes('Pro')).toHaveLength(1);
    });

    it('is the same list as before when the closed projects cannot be read', async () => {
      app.settings.accounts = [PRINCIPAL, { ...PRO, projects: ['p1', 'c1'] }];
      backend({
        closed_projects: () => {
          throw new Error('disque illisible');
        },
      });
      render(SettingsModal, { page: 'accounts' });
      expect(await within(row('Pro')).findByRole('checkbox', { name: 'demo' })).toBeChecked();
      await new Promise((r) => setTimeout(r));
      expect(checkboxes('Pro')).toHaveLength(1);
      expect(app.toasts).toEqual([]);
    });

    it('is written in English', async () => {
      setLang('en');
      app.settings.accounts = [PRINCIPAL, { ...PRO, projects: ['c1'] }];
      backend({ closed_projects: () => [closed('c1', 'ancien')] });
      render(SettingsModal, { page: 'accounts' });
      expect(await within(row('Pro')).findByRole('checkbox', { name: 'ancien (closed)' })).toBeChecked();
    });
  });

  it('reads in English, Principal by its English name until it is renamed', async () => {
    setLang('en');
    backend();
    render(SettingsModal, { page: 'accounts' });
    expect(within(screen.getByRole('navigation')).getByRole('button', { name: 'Accounts and harnesses' })).toBeInTheDocument();
    expect(names()).toEqual(['Main', 'Pro']);
    expect(await within(row('Main')).findByText('Signed in · ada@atlas.dev')).toBeInTheDocument();
    expect(await within(row('Pro')).findByText('Not signed in')).toBeInTheDocument();
    expect(within(row('Pro')).getByRole('textbox', { name: 'Executable' })).toHaveAttribute('placeholder', 'The one in the settings');
    expect(screen.getByRole('button', { name: 'Add a Claude Code account…' })).toBeInTheDocument();
    expect(within(row('Main')).getByText('This machine’s account')).toBeInTheDocument();
    // What its new agents go with: the choices are read at each render, in the language of the interface.
    const defaults = within(within(row('Pro')).getByRole('group', { name: 'New agents' }));
    const options = (name: string) =>
      within(defaults.getByRole('combobox', { name }))
        .getAllByRole('option')
        .map((o) => o.textContent);
    expect(options('Effort')).toEqual(['The harness’s', 'Low', 'Medium', 'High', 'Very high', 'Max']);
    // « Bypass » waits for « Autoriser le mode Bypass » (SEC-09).
    expect(options('Mode')).toEqual(['The harness’s', 'Auto', 'Ask', 'Plan', 'Accept edits']);
    expect(options('Model')[0]).toBe('The harness’s (Sonnet)');
    app.settings.accounts = [{ ...PRINCIPAL, name: 'Perso' }, PRO];
    await waitFor(() => expect(names()).toEqual(['Perso', 'Pro']));
  });
});

describe('AccountsTab, « Quand un quota est épuisé » (R4)', () => {
  beforeEach(() => {
    resetApp();
    app.engines = [CLAUDE_ENGINE, BARE_ENGINE];
    app.enginesFound = ['claude', 'codex'];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, PRO] };
    app.modal = { kind: 'settings', page: 'accounts' };
  });

  it('gathers the five settings, the two thresholds side by side, and saves each with its key as it was', async () => {
    const b = backend();
    render(SettingsModal, { page: 'accounts' });
    const limit = screen.getByRole('heading', { name: 'Quand un quota est épuisé' }).closest('section')!;
    expect(
      within(limit)
        .getAllByRole('group')
        .map((g) => g.getAttribute('aria-label')),
    ).toEqual(['Changer de compte à', 'Pause du pilote auto au-delà du quota']);
    expect(
      within(limit)
        .getAllByRole('switch')
        .map((g) => g.getAttribute('aria-label')),
    ).toEqual([
      'Reprendre sur un autre compte un agent de ticket arrêté par la limite',
      'Reprise automatique après la limite d’usage',
      'Continuer sur le harness suivant quand tous les comptes d’un harness sont épuisés',
    ]);
    expect(within(limit).getByText('pour tous les projets')).toBeInTheDocument();
    const pause = within(limit).getByRole('group', { name: 'Pause du pilote auto au-delà du quota' });
    expect(
      within(pause)
        .getAllByRole('button')
        .map((x) => x.textContent),
    ).toEqual(['80 %', '90 %', '95 %', '100 %']);
    await userEvent.click(within(pause).getByRole('button', { name: '95 %' }));
    await userEvent.click(within(limit).getByRole('switch', { name: 'Reprise automatique après la limite d’usage' }));
    await afterGesture();
    expect(b.called('save_settings').at(-1)!.args.settings).toMatchObject({ quotaPause: 95, autoResume: false });
    // Nothing of them in a project's Kanban any more.
    await userEvent.click(within(screen.getByRole('navigation')).getByRole('button', { name: 'Tous les projets' }));
    expect(screen.queryByRole('group', { name: /au-delà du quota/ })).toBeNull();
  });

  it('folds the rare ones into « Avancé », which names them', async () => {
    backend();
    render(SettingsModal, { page: 'accounts' });
    const fold = within(document.getElementById('settings-panel')!).getByRole('button', { name: /^Avancé/ });
    expect(fold).toHaveAttribute('aria-expanded', 'false');
    expect(fold).toHaveTextContent(
      "Ordre des harness · Modèle de passation · Chemin de l'exécutable · Mettre à jour Claude Code automatiquement · Projection des quotas",
    );
    expect(screen.queryByRole('group', { name: 'Projection des quotas' })).toBeNull();
    await userEvent.click(fold);
    expect(screen.getByRole('list', { name: 'Ordre des harness' })).toBeInTheDocument();
    expect(screen.getByRole('textbox', { name: "Chemin de l'exécutable" })).toBeInTheDocument();
    expect(screen.getByRole('switch', { name: 'Mettre à jour Claude Code automatiquement' })).toBeInTheDocument();
    expect(screen.getByRole('group', { name: 'Projection des quotas' })).toBeInTheDocument();
  });
});

describe('AccountsTab with two harnesses (ESC-30)', () => {
  const CODEX_MAIN: Account = { id: 'principal-codex', name: 'Principal', engine: 'codex', configDir: '', claudePath: '', active: true };
  const WORK: Account = { id: 'work', name: 'Travail', engine: 'codex', configDir: 'C:\codex\work', claudePath: '', active: true };
  const statuses = () => ({ connected: true, email: null, dir: '', stamp: null });

  beforeEach(() => {
    resetApp();
    app.engines = [CLAUDE_ENGINE, BARE_ENGINE];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, PRO, CODEX_MAIN, WORK], engineOrder: ['claude', 'codex'] };
    app.modal = { kind: 'settings', page: 'accounts' };
  });

  const list = (name: string) => screen.getByRole('list', { name });
  const items = (name: string) =>
    within(list(name))
      .getAllByRole('listitem')
      .map((li) => li.getAttribute('aria-label') ?? li.textContent?.trim());

  it('groups the accounts by harness, each kept to its own harness', async () => {
    const b = fakeBackend({
      account_status: statuses,
      save_settings: () => [],
      account_reorder: (a: { ids: string[] }) => a.ids.map((id) => app.settings.accounts.find((x) => x.id === id)),
    });
    render(SettingsModal, { page: 'accounts' });
    expect(items('Comptes Claude Code')).toEqual(['Principal', 'Pro']);
    expect(items('Comptes Harness nu')).toEqual(['Principal', 'Travail']);
    // The machine's account of each harness goes like the others (ESC-128).
    const codex = list('Comptes Harness nu');
    expect(
      within(within(codex).getByRole('listitem', { name: 'Principal' })).getByRole('button', { name: 'Supprimer' }),
    ).toBeInTheDocument();
    expect(within(within(codex).getByRole('listitem', { name: 'Travail' })).getByRole('button', { name: 'Supprimer' })).toBeInTheDocument();
    // An account goes up among its harness's: never past another harness's.
    expect(within(codex).getByRole('button', { name: 'Monter Principal' })).toBeDisabled();
    await userEvent.click(within(codex).getByRole('button', { name: 'Monter Travail' }));
    await waitFor(() => expect(b.called('account_reorder')).toHaveLength(1));
    expect(b.called('account_reorder')[0].args.ids).toEqual(['principal', 'pro', 'work', 'principal-codex']);
  });

  it('shows each harness installed, one without an account with « Aucun compte » and an add button on it (ESC-128)', async () => {
    app.enginesFound = ['claude', 'codex'];
    app.settings.accounts = [PRO];
    fakeBackend({ account_status: statuses, save_settings: () => [] });
    render(SettingsModal, { page: 'accounts' });
    expect(items('Comptes Claude Code')).toEqual(['Pro']);
    const empty = screen.getByRole('region', { name: 'Harness nu' });
    expect(within(empty).getByText('Aucun compte')).toHaveAttribute('data-engine-state', 'noAccount');
    expect(within(empty).getByText('Aucun agent ni ticket ne démarre sur Harness nu avant qu’un compte soit ajouté.')).toBeInTheDocument();
    expect(within(empty).queryByRole('list')).toBeNull();
    await userEvent.click(within(empty).getByRole('button', { name: 'Ajouter un compte Harness nu…' }));
    expect(app.modal).toEqual({ kind: 'account', engine: 'codex' });
  });

  it('still shows a harness found that no menu « Harness » offers, without an account or with its plugin off (ESC-391)', () => {
    app.enginesFound = ['claude', 'codex'];
    app.enginesOff = ['codex'];
    app.settings.accounts = [PRO];
    fakeBackend({ account_status: statuses, save_settings: () => [] });
    render(SettingsModal, { page: 'accounts' });
    expect(offered().map((e) => e.id)).toEqual(['claude']);
    const empty = screen.getByRole('region', { name: 'Harness nu' });
    expect(within(empty).getByText('Aucun compte')).toBeInTheDocument();
    expect(within(empty).getByRole('button', { name: 'Ajouter un compte Harness nu…' })).toBeInTheDocument();
  });

  it('shows « Aucun compte » for every harness found on a first installation, and no account to add to one not found', () => {
    app.enginesFound = ['claude'];
    app.settings.accounts = [];
    app.settings.engineOrder = [];
    fakeBackend({ account_status: statuses, save_settings: () => [] });
    render(SettingsModal, { page: 'accounts' });
    expect(within(screen.getByRole('region', { name: 'Claude Code' })).getByText('Aucun compte')).toBeInTheDocument();
    expect(screen.queryByRole('list', { name: 'Comptes Claude Code' })).not.toBeInTheDocument();
    // Declared, not found on this machine: its group, nothing to add to it.
    const bare = screen.getByRole('region', { name: 'Harness nu' });
    expect(within(bare).queryByText('Aucun compte')).toBeNull();
    expect(within(bare).queryByRole('button', { name: /Ajouter un compte/ })).toBeNull();
  });

  it('says the command that installs a harness of anyone’s plugin is that plugin’s, not Escouade’s (SEC-30)', async () => {
    app.engines = [CLAUDE_ENGINE, { ...BARE_ENGINE, installFrom: 'dev.exemple.outil' }];
    app.enginesFound = ['claude'];
    const info = (e: typeof BARE_ENGINE, state: string) => ({ ...e, located: { path: null }, version: null, state, note: null });
    fakeBackend({
      account_status: statuses,
      save_settings: () => [],
      engines: () => [info(CLAUDE_ENGINE, 'ready'), info({ ...BARE_ENGINE, installFrom: 'dev.exemple.outil' }, 'absent')],
    });
    render(SettingsModal, { page: 'accounts' });
    const bare = screen.getByRole('region', { name: 'Harness nu' });
    const from = await within(bare).findByText(/Commande donnée par le plugin dev.exemple.outil, pas par Escouade/);
    expect(from).toHaveAttribute('data-command-from', 'dev.exemple.outil');
    expect(within(bare).getByLabelText('Installation')).toHaveTextContent('npm install -g @openai/codex');
    expect(within(screen.getByRole('region', { name: 'Claude Code' })).queryByText(/pas par Escouade/)).toBeNull();
  });

  // ESC-407: the page lists only the harnesses an installed plugin brings; one is installed in Réglages › Plugins or on the
  // home screen, never here.
  it('offers no harness the seed holds that is not installed, and keeps the accounts of one whose plugin is gone', async () => {
    app.engines = [CLAUDE_ENGINE];
    const b = fakeBackend({
      account_status: statuses,
      save_settings: () => [],
      plugin_seed_offers: () => [
        { id: 'dev.escouade.codex', name: 'Codex', version: '2.2.0', removed: '2.2.0', refused: null },
        { id: 'dev.escouade.cursor-cli', name: 'Cursor CLI', version: '2.2.0', removed: null, refused: 'Signature invalide.' },
      ],
    });
    const { unmount } = render(SettingsModal, { page: 'accounts' });
    await screen.findByRole('region', { name: 'Claude Code' });
    // Codex's plugin uninstalled: neither its group nor its accounts, no « Non installé », no button that installs it.
    expect(screen.queryByRole('region', { name: 'Harness nu' })).toBeNull();
    expect(screen.queryByRole('region', { name: 'Codex' })).toBeNull();
    expect(screen.queryByRole('region', { name: 'Cursor CLI' })).toBeNull();
    expect(screen.queryByText('Non installé')).toBeNull();
    expect(screen.queryByRole('button', { name: /^Installer/ })).toBeNull();
    expect(screen.queryByText('Signature invalide.')).toBeNull();
    expect(screen.queryByRole('list', { name: 'Comptes Harness nu' })).toBeNull();
    // A single harness: no « Ordre des harness », nor going on on another one.
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^Avancé/ }));
    expect(screen.queryByRole('list', { name: 'Ordre des harness' })).toBeNull();
    expect(screen.queryByRole('switch', { name: /Continuer sur le harness suivant/ })).toBeNull();
    // Its accounts are kept: nothing removed, nothing saved without them.
    expect(app.settings.accounts.map((x) => x.id)).toEqual(['principal', 'pro', 'principal-codex', 'work']);
    expect(b.called('account_remove')).toEqual([]);
    expect(b.called('plugin_need_engine')).toEqual([]);
    unmount();
    // Its plugin installed again (in Réglages › Plugins): its group and its accounts are back.
    app.engines = [CLAUDE_ENGINE, BARE_ENGINE];
    render(SettingsModal, { page: 'accounts' });
    expect(items('Comptes Harness nu')).toEqual(['Principal', 'Travail']);
  });

  it('says in a line, with the way to Réglages › Plugins, that no harness is installed', async () => {
    app.engines = [];
    fakeBackend({ account_status: statuses, save_settings: () => [] });
    render(SettingsModal, { page: 'accounts' });
    const line = (await screen.findByText('Aucun harness installé : un harness s’installe avec son plugin.')).closest('p')!;
    expect(within(line).queryByRole('button', { name: /^Installer/ })).toBeNull();
    await userEvent.click(within(line).getByRole('button', { name: 'Ouvrir Réglages › Plugins' }));
    expect(settingsForm.page).toBe('plugins');
  });

  it('keeps the place of a harness whose plugin is gone when the order changes', async () => {
    app.settings.engineOrder = ['gemini', 'claude', 'codex'];
    const b = fakeBackend({ account_status: statuses, save_settings: () => [], engine_order_set: (a: { order: string[] }) => a.order });
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^Avancé/ }));
    const order = list('Ordre des harness');
    expect(within(order).getAllByRole('listitem')).toHaveLength(2);
    await userEvent.click(within(order).getByRole('button', { name: 'Monter Harness nu' }));
    await waitFor(() => expect(b.called('engine_order_set')).toHaveLength(1));
    expect(b.called('engine_order_set')[0].args.order).toEqual(['codex', 'claude', 'gemini']);
  });

  it('sets what the new agents of an account go with, among what its own harness has (ESC-128)', async () => {
    const b = fakeBackend({
      account_status: statuses,
      save_settings: () => [],
      account_update: (a: { account: Account }) => app.settings.accounts.map((x) => (x.id === a.account.id ? a.account : x)),
    });
    render(SettingsModal, { page: 'accounts' });
    const work = within(list('Comptes Harness nu')).getByRole('listitem', { name: 'Travail' });
    const defaults = within(within(work).getByRole('group', { name: 'Nouveaux agents' }));
    // The models of its harness, nothing of Claude Code's; its modes; no effort, which it takes none of.
    const model = defaults.getByRole('combobox', { name: 'Modèle' });
    expect(
      within(model)
        .getAllByRole('option')
        .map((o) => o.textContent),
    ).toEqual([
      // No model of its own by default: the one its harness runs, the first it declares here.
      'Celui du harness (GPT-5.5)',
      'GPT-5.5',
      'GPT-5.5 mini',
    ]);
    expect(defaults.queryByRole('combobox', { name: 'Effort' })).not.toBeInTheDocument();
    const mode = defaults.getByRole('combobox', { name: 'Mode' });
    expect(
      within(mode)
        .getAllByRole('option')
        .map((o) => (o as HTMLOptionElement).value),
    ).toEqual(['', 'default', 'plan']);
    await userEvent.selectOptions(model, 'gpt-5.5-mini');
    await waitFor(() => expect(b.called('account_update')).toHaveLength(1));
    expect(b.called('account_update')[0].args.account).toMatchObject({ id: 'work', defaultModel: 'gpt-5.5-mini' });
    await userEvent.selectOptions(mode, 'plan');
    await waitFor(() => expect(b.called('account_update')).toHaveLength(2));
    expect(b.called('account_update')[1].args.account).toMatchObject({ id: 'work', defaultModel: 'gpt-5.5-mini', defaultMode: 'plan' });
    // Claude Code's account: Claude Code's models, efforts and modes.
    const pro = within(list('Comptes Claude Code')).getByRole('listitem', { name: 'Pro' });
    const claude = within(within(pro).getByRole('group', { name: 'Nouveaux agents' }));
    expect(within(claude.getByRole('combobox', { name: 'Modèle' })).getByRole('option', { name: 'Sonnet' })).toBeInTheDocument();
    expect(claude.getByRole('combobox', { name: 'Effort' })).toBeInTheDocument();
    expect(within(claude.getByRole('combobox', { name: 'Mode' })).getByRole('option', { name: 'Auto' })).toBeInTheDocument();
  });

  it('keeps a choice made while the save of the one before is still on its way (a slow disk)', async () => {
    // The save answers late, as on a disk slow to force its writes (ESC-469): the second choice is made before it does.
    const b = fakeBackend({
      account_status: statuses,
      save_settings: () => [],
      account_update: (a: { account: Account }) =>
        new Promise<Account[]>((done) =>
          setTimeout(() => done(app.settings.accounts.map((x) => (x.id === a.account.id ? a.account : x))), 40),
        ),
    });
    render(SettingsModal, { page: 'accounts' });
    const work = within(list('Comptes Harness nu')).getByRole('listitem', { name: 'Travail' });
    const defaults = within(within(work).getByRole('group', { name: 'Nouveaux agents' }));
    await fireEvent.change(defaults.getByRole('combobox', { name: 'Modèle' }), { target: { value: 'gpt-5.5-mini' } });
    await fireEvent.change(defaults.getByRole('combobox', { name: 'Mode' }), { target: { value: 'plan' } });
    await waitFor(() => expect(b.called('account_update')).toHaveLength(2));
    expect(b.called('account_update')[1].args.account).toMatchObject({ id: 'work', defaultModel: 'gpt-5.5-mini', defaultMode: 'plan' });
    await waitFor(() =>
      expect(app.settings.accounts.find((a) => a.id === 'work')).toMatchObject({ defaultModel: 'gpt-5.5-mini', defaultMode: 'plan' }),
    );
  });

  it('keeps one account of each harness active, whatever the other harness has', () => {
    app.settings.accounts = [PRINCIPAL, PRO, CODEX_MAIN, { ...WORK, active: false }];
    fakeBackend({ account_status: statuses, save_settings: () => [] });
    render(SettingsModal, { page: 'accounts' });
    const codex = list('Comptes Harness nu');
    expect(within(within(codex).getByRole('listitem', { name: 'Principal' })).getByRole('switch', { name: 'Actif' })).toBeDisabled();
    const claude = list('Comptes Claude Code');
    expect(within(within(claude).getByRole('listitem', { name: 'Pro' })).getByRole('switch', { name: 'Actif' })).toBeEnabled();
  });

  it('sets the order of the harnesses, which gives a project its fallback harnesses', async () => {
    const b = fakeBackend({ account_status: statuses, save_settings: () => [], engine_order_set: (a: { order: string[] }) => a.order });
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^(Avancé|Advanced)/ }));
    expect(screen.getByText(/Après son harness par défaut, un projet passe aux suivants dans cet ordre/)).toBeInTheDocument();
    const order = list('Ordre des harness');
    expect(
      within(order)
        .getAllByRole('listitem')
        .map((li) => li.textContent?.replace(/[↑↓\s]+/g, ' ').trim()),
    ).toEqual(['1 Claude Code', '2 Harness nu']);
    expect(within(order).getByRole('button', { name: 'Monter Claude Code' })).toBeDisabled();
    await userEvent.click(within(order).getByRole('button', { name: 'Monter Harness nu' }));
    await waitFor(() => expect(b.called('engine_order_set')).toHaveLength(1));
    expect(b.called('engine_order_set')[0].args.order).toEqual(['codex', 'claude']);
    expect(app.settings.engineOrder).toEqual(['codex', 'claude']);
    // The groups follow it.
    await waitFor(() =>
      expect(
        screen
          .getAllByRole('list')
          .map((l) => l.getAttribute('aria-label'))
          .slice(0, 2),
      ).toEqual(['Comptes Harness nu', 'Comptes Claude Code']),
    );
  });

  it('shows no order with a single harness', () => {
    app.engines = [CLAUDE_ENGINE];
    app.settings.accounts = [PRINCIPAL, PRO];
    fakeBackend({ account_status: statuses, save_settings: () => [] });
    render(SettingsModal, { page: 'accounts' });
    expect(screen.queryByRole('list', { name: 'Ordre des harness' })).not.toBeInTheDocument();
    expect(screen.getByRole('list', { name: 'Comptes Claude Code' })).toBeInTheDocument();
  });

  it('is written in English', async () => {
    setLang('en');
    fakeBackend({ account_status: statuses, save_settings: () => [] });
    render(SettingsModal, { page: 'accounts' });
    expect(screen.getByRole('list', { name: 'Claude Code accounts' })).toBeInTheDocument();
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^(Avancé|Advanced)/ }));
    expect(screen.getByRole('list', { name: 'Harness order' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Move Harness nu up' })).toBeInTheDocument();
  });
});

describe('AccountsTab: an account a private project shares (ESC-141)', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp({ projects: [project({ id: 'p1', name: 'client', private: true }), project({ id: 'p2', name: 'site' })] });
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, PRO] };
    app.modal = { kind: 'settings', page: 'accounts' };
  });

  it('says a private project still goes to it, and reserves it to that project alone', async () => {
    const b = backend({ account_update: ({ account }) => [PRINCIPAL, account] });
    render(SettingsModal, { page: 'accounts' });
    const said =
      'Le projet privé « client » part aussi sur ce compte : ses sessions restent à lui, la connexion et les réglages du compte sont communs.';
    expect(within(row('Principal')).getByText(said)).toBeVisible();
    expect(within(row('Pro')).getByText(said)).toBeVisible();
    await userEvent.click(within(row('Pro')).getByRole('button', { name: 'Réserver à « client »' }));
    expect(b.called('account_update')[0].args.account).toEqual({ ...PRO, projects: ['p1'] });
    // Its own now: neither account says it any more (it goes to Pro alone).
    await waitFor(() => expect(screen.queryByText(said)).not.toBeInTheDocument());
  });

  it('asks before « Réserver à « client » » takes the only account of the other projects', async () => {
    app.settings.accounts = [PRINCIPAL];
    const b = backend({ account_update: ({ account }) => [account] });
    render(SettingsModal, { page: 'accounts' });
    await userEvent.click(within(row('Principal')).getByRole('button', { name: 'Réserver à « client » '.trim() }));
    expect(screen.getByTestId('reserve-confirm')).toHaveTextContent(
      'C’est ton seul compte Claude Code : ton projet « site » n’en aura plus',
    );
    await userEvent.click(screen.getByRole('button', { name: 'Réserver quand même' }));
    expect(b.called('account_update')[0].args.account).toEqual({ ...PRINCIPAL, projects: ['p1'] });
  });

  it('says nothing of an account reserved to the private project alone, nor of a project that is not private', () => {
    backend();
    app.settings.accounts = [PRINCIPAL, { ...PRO, projects: ['p1'] }];
    app.projects[0].sharedOnLimit = false;
    render(SettingsModal, { page: 'accounts' });
    expect(screen.queryByText(/part aussi sur ce compte/)).not.toBeInTheDocument();
  });
});

describe('« Garder le cache chaud » in the card of Claude Code (ESC-981)', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    // Its plugin declares it (`caps.warm`).
    app.engines = [{ ...CLAUDE_ENGINE, warms: true }];
    app.settings = { ...SETTINGS, accounts: [PRINCIPAL, PRO] };
    app.modal = { kind: 'settings', page: 'accounts' };
  });

  it('shows its three settings while the plugin is installed: off, 4 h and 80 % by default, each set as chosen', async () => {
    const claude = installedPlugin(FIRST_HAND.claude);
    const b = backend({ plugins_list: () => [claude], plugin_set_setting: () => claude, plugin_secrets: () => [] });
    await plugins.load();
    render(SettingsModal, { page: 'accounts' });
    const card = screen.getByRole('region', { name: 'Claude Code' });
    const group = within(card).getByRole('region', { name: 'Garder le cache chaud' });
    expect(group).toHaveTextContent('Escouade relit son contexte un peu avant que son cache n’expire');
    const on = within(group).getByRole('switch', { name: 'Garder le cache chaud' });
    expect(on).toHaveAttribute('aria-checked', 'false');
    const hours = within(group).getByLabelText('Pendant au plus') as HTMLSelectElement;
    expect(hours.value).toBe('4');
    expect([...hours.options].map((o) => o.value)).toEqual(['1', '2', '3', '4', '5', '6', '7', '8', '9', '10', '11', '12']);
    expect((within(group).getByLabelText('Jusqu’à ce que le quota atteigne') as HTMLSelectElement).value).toBe('80');
    // Each project's own switch is on its page Plugins, not here.
    expect(within(group).queryByText('Comme pour tous les projets')).toBeNull();
    await userEvent.click(on);
    expect(b.called('plugin_set_setting').at(-1)!.args).toMatchObject({
      id: 'dev.escouade.claude-code',
      key: 'autowarm.on',
      value: true,
    });
    await userEvent.selectOptions(hours, '6');
    expect(b.called('plugin_set_setting').at(-1)!.args).toMatchObject({ key: 'autowarm.hours', value: '6' });
    // Only in Claude Code's card.
    expect(screen.getAllByTestId('autowarm')).toHaveLength(1);
  });

  it('is not there without the plugin, and says it in English too', async () => {
    backend({ plugins_list: () => firstHandPlugins('claude') });
    await plugins.load();
    const { unmount } = render(SettingsModal, { page: 'accounts' });
    expect(screen.queryByTestId('autowarm')).toBeNull();
    unmount();
    // Installed, but not declaring it (a plugin older than 2.3.0): not there either.
    app.engines = [CLAUDE_ENGINE];
    backend({ plugins_list: () => [installedPlugin(FIRST_HAND.claude)], plugin_secrets: () => [] });
    await plugins.load();
    const older = render(SettingsModal, { page: 'accounts' });
    expect(screen.queryByTestId('autowarm')).toBeNull();
    older.unmount();
    app.engines = [{ ...CLAUDE_ENGINE, warms: true }];
    setLang('en');
    const claude = installedPlugin(FIRST_HAND.claude);
    backend({ plugins_list: () => [claude], plugin_secrets: () => [] });
    await plugins.load();
    render(SettingsModal, { page: 'accounts' });
    const group = within(screen.getByTestId('autowarm')).getByRole('region', { name: 'Keep the cache warm' });
    expect(within(group).getByLabelText('For at most')).toBeInTheDocument();
    expect(within(group).getByLabelText('Until the quota reaches')).toBeInTheDocument();
    setLang('fr');
  });

  it('is in the card of any harness whose plugin declares it, with that plugin’s own settings (ESC-982)', async () => {
    // A plugin of Codex that would declare it, its group `autowarm` as the plugin Claude Code's.
    const own = FIRST_HAND.claude.contributes as Record<string, unknown[]>;
    const group = (own.groups as { id: string }[]).find((g) => g.id === 'autowarm')!;
    const keys = new Set(['autowarm.on', 'autowarm.hours', 'autowarm.quota']);
    const settings = (own.settings as { key: string }[]).filter((s) => keys.has(s.key));
    const codex = installedPlugin({
      ...FIRST_HAND.codex,
      contributes: { ...FIRST_HAND.codex.contributes, groups: [group], settings },
    } as typeof FIRST_HAND.codex);
    app.engines = [CLAUDE_ENGINE, { ...BARE_ENGINE, warms: true }];
    const b = backend({
      plugins_list: () => [installedPlugin(FIRST_HAND.claude), codex],
      plugin_set_setting: () => codex,
      plugin_secrets: () => [],
    });
    await plugins.load();
    render(SettingsModal, { page: 'accounts' });
    // In its card alone: Claude Code's plugin does not declare it here.
    expect(screen.getAllByTestId('autowarm')).toHaveLength(1);
    const card = screen.getByRole('region', { name: BARE_ENGINE.name });
    const warm = within(card).getByRole('region', { name: 'Garder le cache chaud' });
    await userEvent.click(within(warm).getByRole('switch', { name: 'Garder le cache chaud' }));
    expect(b.called('plugin_set_setting').at(-1)!.args).toMatchObject({ id: 'dev.escouade.codex', key: 'autowarm.on', value: true });
  });
});

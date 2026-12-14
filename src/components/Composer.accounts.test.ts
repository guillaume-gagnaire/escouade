import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../lib/i18n';
import { app } from '../lib/state.svelte';
import type { Account } from '../lib/types';
import { agent, fakeBackend, project, resetApp } from '../test/ipc';
import Composer from './Composer.svelte';

const PRINCIPAL: Account = { id: 'principal', name: 'Principal', configDir: '', claudePath: '', active: true };
const PRO: Account = { id: 'pro', name: 'Pro', configDir: 'C:\\claude\\pro', claudePath: '', active: true };
const TEAM: Account = { id: 'team', name: 'Équipe', configDir: 'C:\\claude\\team', claudePath: '', active: false };

/**
 * An agent that has not started, in a window with these accounts (`current`: the one new agents go to now, the first
 * unless said).
 */
function setup(over: Parameters<typeof agent>[0] = {}, accounts: Account[] = [PRINCIPAL, PRO], current = accounts[0].id) {
  const a = agent({ id: `c${Math.random()}`, status: 'idle', ...over });
  resetApp({ agents: [a] });
  app.settings.accounts = accounts;
  app.usage.current = { claude: current };
  const backend = fakeBackend({ get_conversation: () => [], set_agent_account: () => null });
  render(Composer, { agent: app.agents[a.id] });
  return { a, backend };
}

const chip = (name: string | RegExp) => screen.getByRole('button', { name });

describe('the account chip of the Composer', () => {
  beforeEach(() => resetApp());

  it('is there only with several accounts', () => {
    setup({}, [PRINCIPAL]);
    expect(screen.queryByRole('button', { name: /^Compte/ })).not.toBeInTheDocument();
  });

  it('shows the account of the agent beside the model', () => {
    setup({ account: 'pro' });
    const chips = [...chip('Modèle : Opus').closest('.bar')!.querySelectorAll('button[aria-haspopup]')];
    expect(chips.map((b) => b.getAttribute('aria-label')).slice(0, 2)).toEqual(['Modèle : Opus', 'Compte : Pro']);
  });

  it('offers « Auto » and each active account, the agent’s checked', async () => {
    setup({ account: 'principal' }, [PRINCIPAL, PRO, TEAM]);
    await userEvent.click(chip('Compte : Principal'));
    const items = screen.getAllByRole('menuitemradio');
    // The one switched off is not offered.
    expect(items).toHaveLength(3);
    expect(items[0]).toHaveAccessibleName(/^Auto \(Principal\)/);
    expect(items[1]).toHaveAccessibleName('Principal');
    expect(items[2]).toHaveAccessibleName('Pro');
    expect(items.map((i) => i.getAttribute('aria-checked'))).toEqual(['false', 'true', 'false']);
  });

  it('puts an agent on the account picked', async () => {
    const { a, backend } = setup({ account: 'principal' });
    await userEvent.click(chip('Compte : Principal'));
    await userEvent.click(screen.getByRole('menuitemradio', { name: 'Pro' }));
    expect(backend.called('set_agent_account').at(-1)?.args).toEqual({ id: a.id, account: 'pro' });
    expect(chip('Compte : Pro')).toBeInTheDocument();
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });

  it('gives the agent its account back, and says why, when the backend refuses the change', async () => {
    const { a } = setup({ account: 'principal' });
    const backend = fakeBackend({
      get_conversation: () => [],
      set_agent_account: () => Promise.reject('Le compte « Pro » est désactivé.'),
    });
    await userEvent.click(chip('Compte : Principal'));
    await userEvent.click(screen.getByRole('menuitemradio', { name: 'Pro' }));
    expect(backend.called('set_agent_account')).toHaveLength(1);
    await waitFor(() => expect(app.toasts.at(-1)).toMatchObject({ kind: 'error', text: 'Le compte « Pro » est désactivé.' }));
    expect(app.agents[a.id].account).toBe('principal');
    expect(chip('Compte : Principal')).toBeInTheDocument();
  });

  it('leaves « Auto » to the backend, which says which account that is', async () => {
    const { a, backend } = setup({ account: 'pro' });
    await userEvent.click(chip('Compte : Pro'));
    await userEvent.click(screen.getByRole('menuitemradio', { name: /^Auto/ }));
    expect(backend.called('set_agent_account').at(-1)?.args).toEqual({ id: a.id, account: '' });
    // Until it answers, the agent stays as it is.
    expect(chip('Compte : Pro')).toBeInTheDocument();
  });

  it('names under « Auto » the account new agents go to now', async () => {
    setup({ account: 'principal' }, [PRINCIPAL, PRO], 'pro');
    await userEvent.click(chip('Compte : Principal'));
    expect(screen.getByRole('menuitemradio', { name: /^Auto \(Pro\)/ })).toBeInTheDocument();
  });

  it('names under « Auto » the account the project prefers, when it has one', async () => {
    const a = agent({ id: 'c-pref', account: 'pro', status: 'idle' });
    resetApp({ agents: [a], projects: [project({ account: 'principal' })] });
    app.settings.accounts = [PRINCIPAL, PRO];
    app.usage.current = { claude: 'pro' };
    fakeBackend({ get_conversation: () => [] });
    render(Composer, { agent: app.agents[a.id] });
    await userEvent.click(chip('Compte : Pro'));
    expect(screen.getByRole('menuitemradio', { name: /^Auto \(Principal\)/ })).toBeInTheDocument();
  });

  it('says « Auto » goes to no account when none serves the project', async () => {
    const a = agent({ id: 'c-none', account: 'principal', status: 'idle' });
    resetApp({ agents: [a], projects: [project()] });
    // Principal and Pro both kept to another project.
    app.settings.accounts = [
      { ...PRINCIPAL, projects: ['ailleurs'] },
      { ...PRO, projects: ['ailleurs'] },
    ];
    fakeBackend({ get_conversation: () => [] });
    render(Composer, { agent: app.agents[a.id] });
    await userEvent.click(chip('Compte : Principal'));
    expect(screen.getByRole('menuitemradio', { name: /^Auto \(aucun compte\)/ })).toBeInTheDocument();
    // Nor is Pro offered: it is not this project's.
    expect(screen.queryByRole('menuitemradio', { name: /^Pro/ })).not.toBeInTheDocument();
  });

  it('keeps an agent’s own account in the menu even when it was switched off since', async () => {
    setup({ account: 'team' }, [PRINCIPAL, PRO, TEAM]);
    await userEvent.click(chip('Compte : Équipe (inactif)'));
    expect(screen.getAllByRole('menuitemradio')).toHaveLength(4);
    expect(screen.getByRole('menuitemradio', { checked: true })).toHaveAccessibleName('Équipe (inactif)');
  });

  it.each([
    ['a session', { sessionId: 's1' }],
    ['a first message', { prompts: 1 }],
    ['an original', { forkOf: 's0' }],
    ['a turn under way', { status: 'running' as const, sessionId: 's1' }],
  ])('can still be changed once the agent has %s, the backend moving its session', async (_, started) => {
    const { a, backend } = setup({ account: 'principal', ...started });
    const c = chip('Compte : Principal');
    expect(c).not.toHaveAttribute('aria-disabled');
    await userEvent.click(c);
    // « Auto » stays offered.
    expect(screen.getByRole('menuitemradio', { name: /^Auto \(Principal\)/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('menuitemradio', { name: 'Pro' }));
    expect(backend.called('set_agent_account').at(-1)?.args).toEqual({ id: a.id, account: 'pro' });
    // Not moved in the window before the backend says so: its session goes first.
    expect(app.agents[a.id].account).toBe('principal');
  });

  it('says the account it goes to at the end of its turn', () => {
    setup({ account: 'principal', sessionId: 's1', status: 'running', pendingAccount: 'pro' });
    const c = chip('Compte : Principal → Pro');
    expect(c).toHaveAttribute('data-tip', 'Passe sur Pro à la fin du tour');
  });

  it('says « Auto » when that is what it goes to', () => {
    setup({ account: 'principal', sessionId: 's1', status: 'running', pendingAccount: '' });
    expect(chip('Compte : Principal → Auto')).toBeInTheDocument();
  });

  it('shows each account’s use of its 5-hour window, coloured as the quota bars', async () => {
    setup({ account: 'principal' }, [PRINCIPAL, PRO, { ...TEAM, active: true }]);
    const read = (id: string, pct: number) => ({
      id,
      engine: 'claude' as const,
      meters: [
        { minutes: 300, pct, resetsAt: Date.now() + 3_600_000 },
        { minutes: 10080, pct: 3, resetsAt: Date.now() + 86_400_000 },
      ],
      connected: true,
      reason: null,
      todayCost: 0,
      updatedAt: Date.now(),
    });
    app.usage.accounts = [read('pro', 42), read('team', 91), read('principal', 100)];
    await userEvent.click(chip('Compte : Principal'));
    const meter = (name: string) => screen.getByRole('menuitemradio', { name: new RegExp(`^${name}`) }).querySelector('.meter');
    expect(meter('Pro')).toHaveTextContent('42 %');
    expect(meter('Pro')).not.toHaveClass('hot');
    expect(meter('Équipe')).toHaveTextContent('91 %');
    expect(meter('Équipe')).toHaveClass('hot');
    expect(meter('Principal')).toHaveClass('over');
  });

  it('shows no use for an account not read yet', async () => {
    setup({ account: 'principal' });
    app.usage.accounts = [];
    await userEvent.click(chip('Compte : Principal'));
    expect(screen.getByRole('menuitemradio', { name: 'Pro' }).querySelector('.meter')).toBeNull();
  });

  it('can be changed while the agent has not started', () => {
    setup({ account: 'pro', prompts: 0, sessionId: null });
    expect(chip('Compte : Pro')).not.toHaveAttribute('aria-disabled');
  });

  it('speaks English', async () => {
    setLang('en');
    setup({ account: 'principal' });
    await userEvent.click(chip('Account: Main'));
    expect(screen.getByRole('menuitemradio', { name: /^Auto \(Main\)/ })).toBeInTheDocument();
  });

  it('says in English where it goes at the end of its turn', () => {
    setLang('en');
    setup({ account: 'principal', sessionId: 's1', status: 'running', pendingAccount: 'pro' });
    expect(chip('Account: Main → Pro')).toHaveAttribute('data-tip', 'Goes on Pro at the end of the turn');
  });
});

describe('the account chip of a started agent whose sessions stay on their account', () => {
  beforeEach(() => resetApp());

  it('says in English that the account no longer changes', () => {
    setLang('en');
    setup({ account: 'pro', sessionId: 's1', engine: 'codex' }, [
      { ...PRINCIPAL, engine: 'codex' },
      { ...PRO, engine: 'codex' },
    ]);
    expect(chip('Account: Pro')).toHaveAttribute(
      'data-tip',
      'An agent’s account can’t change after its first message (its conversation is filed in that account).',
    );
  });
});

describe('the account chip of an agent of another harness (ESC-30)', () => {
  const WORK: Account = { id: 'work', name: 'Travail', engine: 'codex', configDir: 'C:\codex\work', claudePath: '', active: true };
  const HOME: Account = { id: 'home', name: 'Maison', engine: 'codex', configDir: 'C:\codex\home', claudePath: '', active: true };

  beforeEach(() => resetApp());

  it('offers the accounts of the agent’s harness alone', async () => {
    setup({ account: 'work', engine: 'codex' }, [PRINCIPAL, PRO, WORK, HOME]);
    app.usage.current = { claude: 'principal', codex: 'home' };
    await userEvent.click(chip('Compte : Travail'));
    const items = screen.getAllByRole('menuitemradio');
    expect(items).toHaveLength(3);
    expect(items[0]).toHaveAccessibleName(/^Auto \(Maison\)/);
    expect(items[1]).toHaveAccessibleName('Travail');
    expect(items[2]).toHaveAccessibleName('Maison');
  });

  it('is not there when the agent’s harness has a single account, whatever the other harness has', () => {
    setup({ account: 'work', engine: 'codex' }, [PRINCIPAL, PRO, WORK]);
    expect(screen.queryByRole('button', { name: /^Compte/ })).not.toBeInTheDocument();
  });
});

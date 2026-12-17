// « Installer un serveur » (EX-4, ESC-878, docs/TEAM-MULTI.md § 13): the form and what it asks of the core, the steps
// followed, what each failure says and the gesture after, the token kept then forgotten, the case without Coolify (the
// two lines, the log's code, never SSH), and no secret on the screen. In French and in English.

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { adding, creating, installing, type InstallProblem, type InstallState } from '../../lib/servers.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import InstallServer from './InstallServer.svelte';

// Fictitious, of the tests.
const TOKEN = '1|fictitioustokenofthetest';
const OWNER = 'escouade-owner:ed25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA';
const CLAIM_KEY = '0f'.repeat(32);

type Install = NonNullable<InstallState['install']>;
const STEPS = ['created', 'pulled', 'started', 'reachable', 'taken'] as const;

/** The steps with the first `n` done, the next one `then`. */
const steps = (n: number, then: 'current' | 'failed' = 'current'): Install['steps'] =>
  STEPS.map((step, i) => ({ step, state: i < n ? 'done' : i === n ? then : 'waiting' }));

const install = (over: Partial<Install>): Install => ({
  kind: 'team',
  domain: '',
  port: null,
  steps: steps(0),
  running: true,
  ...over,
});

let state: InstallState;
let backend: ReturnType<typeof fakeBackend>;

const failed = (problem: InstallProblem, over: Partial<Install> = {}): InstallState => ({
  ...state,
  install: install({ running: false, steps: steps(0, 'failed'), problem, ...over }),
});

describe('« Installer un serveur »', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    installing.open = true;
    state = { coolify: '', project: 'Escouade', tokenKept: false };
    backend = fakeBackend({
      servers_install_state: () => state,
      servers_install: () => (state = { ...state, coolify: 'https://coolify.acme.fr', tokenKept: true, install: install({}) }),
      servers_install_close: () => (state = { ...state, install: undefined }),
      servers_coolify_forget: () => (state = { ...state, tokenKept: false }),
      servers_claim_lines: () => ({ owner: OWNER, claimKey: CLAIM_KEY }),
      servers_view: () => ({ servers: [], active: null, tokensInFile: false, thisDevice: 'DESKTOP-7QK2 · Windows' }),
      server_open: () => ({ outcome: 'problem', problem: { kind: 'refused', code: 'x', message: 'stop here' } }),
    });
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  const shown = () => document.body.textContent ?? '';
  const stepStates = () => [...screen.getByTestId('install-steps').querySelectorAll('li')].map((l) => l.dataset.state);

  it('asks the kind, Coolify, its token, the project and the domain, then follows the steps until the server is taken', async () => {
    render(InstallServer);
    await waitFor(() => expect(screen.getByLabelText('Projet Coolify')).toHaveValue('Escouade'));
    await userEvent.click(screen.getByRole('button', { name: 'Serveur d’exécution' }));
    await userEvent.type(screen.getByLabelText('Adresse de Coolify'), 'https://coolify.acme.fr');
    const token = screen.getByLabelText('Jeton de l’API');
    expect(token).toHaveAttribute('type', 'password');
    await userEvent.type(token, TOKEN);
    await userEvent.type(screen.getByLabelText('Domaine du serveur'), 'escouade.acme.fr');
    // A domain: Coolify's proxy, no port to publish.
    expect(screen.queryByTestId('install-port')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Installer' }));
    expect(backend.called('servers_install')[0].args).toEqual({
      ask: {
        kind: 'run',
        coolify: 'https://coolify.acme.fr',
        token: TOKEN,
        project: 'Escouade',
        domain: 'escouade.acme.fr',
        port: undefined,
        machine: undefined,
        forgetToken: true,
      },
    });
    expect(await screen.findByTestId('install-running')).toBeInTheDocument();
    expect(stepStates()).toEqual(['current', 'waiting', 'waiting', 'waiting', 'waiting']);
    // The next looks at the core.
    state = { ...state, install: install({ kind: 'run', steps: steps(3), address: 'https://escouade.acme.fr' }) };
    await waitFor(() => expect(stepStates()).toEqual(['done', 'done', 'done', 'current', 'waiting']), { timeout: 4000 });
    expect(screen.getByTestId('install-running')).toHaveTextContent('escouade.acme.fr');
    state = {
      ...state,
      install: install({ kind: 'run', steps: steps(5), running: false, address: 'https://escouade.acme.fr', server: 'srv-1' }),
    };
    const done = await screen.findByTestId('install-done', undefined, { timeout: 4000 });
    expect(done).toHaveTextContent('Le serveur est à toi');
    await userEvent.click(within(done).getByRole('button', { name: 'Ouvrir l’espace' }));
    expect(backend.called('server_open')[0].args).toEqual({ id: 'srv-1' });
    expect(shown()).not.toContain(TOKEN);
  });

  it('a team server taken leads to its first team; the list comes back', async () => {
    state.install = install({ steps: steps(5), running: false, address: 'https://team.acme.fr', server: 'team.acme.fr' });
    render(InstallServer);
    await userEvent.click(await screen.findByTestId('install-team-create'));
    expect(creating).toMatchObject({ open: true, server: 'team.acme.fr', step: 'name' });
    expect(installing.open).toBe(false);
    await userEvent.click(screen.getByTestId('install-list'));
    await waitFor(() => expect(installing.open).toBe(false));
    expect(backend.called('servers_install_close')).toHaveLength(1);
  });

  it('a token kept is used without being typed, for its address alone, and forgotten at will', async () => {
    state = { coolify: 'https://coolify.acme.fr', project: 'Outils', tokenKept: true };
    render(InstallServer);
    const token = await screen.findByPlaceholderText(/gardé au trousseau/);
    expect(token).toHaveValue('');
    const address = screen.getByLabelText('Adresse de Coolify');
    await userEvent.type(address, '.autre');
    expect(token).toHaveAttribute('placeholder', 'Colle le jeton');
    await userEvent.clear(address);
    await userEvent.type(address, 'https://coolify.acme.fr/');
    expect(token).toHaveAttribute('placeholder', expect.stringContaining('gardé au trousseau'));
    await userEvent.click(screen.getByRole('button', { name: 'Oublier le jeton' }));
    expect(backend.called('servers_coolify_forget')).toHaveLength(1);
    await waitFor(() => expect(token).toHaveAttribute('placeholder', 'Colle le jeton'));
    expect(screen.queryByTestId('install-forget-token')).toBeNull();
  });

  it('several machines: one is chosen, then the installation tried again', async () => {
    state = failed({
      kind: 'machines',
      machines: [
        { uuid: 'a', name: 'Paris', host: '203.0.113.7' },
        { uuid: 'b', name: 'localhost', host: 'coolify.acme.fr' },
      ],
    });
    render(InstallServer);
    await userEvent.selectOptions(await screen.findByLabelText('Machine'), 'Paris · 203.0.113.7');
    await userEvent.type(screen.getByTestId('install-port'), '9443');
    await userEvent.click(screen.getByRole('button', { name: 'Réessayer' }));
    expect(backend.called('servers_install')[0].args.ask).toMatchObject({ machine: 'a', port: 9443, token: undefined });
  });

  it('a failed deployment shows the steps passed and the end of the log', async () => {
    state = failed(
      { kind: 'failed', status: 'restarting:unhealthy', log: 'ligne 1\nle dossier est en lecture seule', logRefused: false },
      { steps: steps(2, 'failed'), address: 'https://203.0.113.7:8443' },
    );
    render(InstallServer);
    expect(await screen.findByTestId('install-problem')).toHaveTextContent('Le serveur n’a pas démarré.');
    expect(screen.getByTestId('install-log')).toHaveTextContent('le dossier est en lecture seule');
    expect(stepStates()).toEqual(['done', 'done', 'failed', 'waiting', 'waiting']);
  });

  const PROBLEMS: [InstallProblem, string, string][] = [
    [{ kind: 'address', http: false }, 'Donne l’adresse de ton Coolify.', 'Give your Coolify’s address.'],
    [{ kind: 'address', http: true }, 'le jeton y passerait en clair', 'the token would travel in the clear'],
    [{ kind: 'noToken' }, 'Il manque le jeton', 'token is missing'],
    [{ kind: 'token' }, 'Coolify refuse ce jeton.', 'Coolify refuses this token.'],
    [
      { kind: 'permission', message: 'Missing required permissions: write' },
      'read, write et deploy',
      'Missing required permissions: write',
    ],
    [{ kind: 'badDomain' }, 'Ce domaine n’est pas lisible.', 'This domain cannot be read.'],
    [{ kind: 'domain', domain: 'a.fr', resource: 'Site' }, 'La ressource « Site » l’utilise', 'The resource “Site” uses it'],
    [{ kind: 'domain', domain: 'a.fr' }, 'a.fr est déjà pris', 'a.fr is already taken'],
    [{ kind: 'unreachable', host: 'c.fr', detail: 'refused' }, 'c.fr ne répond pas.', 'c.fr does not answer.'],
    [{ kind: 'notCoolify', host: 'c.fr' }, 'ne répond pas à c.fr', 'does not answer at c.fr'],
    [{ kind: 'noMachine' }, 'aucune machine où déployer', 'no machine to deploy on'],
    [{ kind: 'policy', message: 'Refusé par Acme' }, 'Refusé par Acme', 'policy refuses this server'],
    [{ kind: 'coolify', status: 503, message: 'Server error.' }, '503 · Server error.', 'Coolify refused the request.'],
    [{ kind: 'failed', status: 'exited', logRefused: true }, 'read:sensitive', 'may not read its log'],
    [{ kind: 'failed', status: 'exited', logRefused: false }, 'Il n’a rien écrit', 'It wrote nothing'],
    [{ kind: 'unreached', address: 'https://1.2.3.4:8443', detail: 'timeout' }, '1.2.3.4:8443 ne répond pas à ce poste', 'firewall'],
    [{ kind: 'elsewhere', address: 'https://a.fr', changed: false }, 'Un autre serveur répond à a.fr', 'Another server answers at a.fr'],
    [
      { kind: 'elsewhere', address: 'https://a.fr', changed: true },
      'n’est pas celui que ce poste connaît',
      'not the one this computer knows',
    ],
    [
      { kind: 'claim', problem: { kind: 'refused', code: 'claim-mac', message: 'Rien n’a été signé.' } },
      'la prise n’a pas abouti',
      'the claim did not pass',
    ],
    [{ kind: 'keychain', message: 'locked' }, 'Le trousseau de ce poste refuse.', 'keychain refuses'],
  ];

  it.each(PROBLEMS)('says %o, in French and in English', async (problem, fr, en) => {
    state = failed(problem);
    render(InstallServer);
    const box = await screen.findByTestId('install-problem');
    expect(box).toHaveTextContent(fr);
    setLang('en');
    await waitFor(() => expect(box).toHaveTextContent(en));
    // No key of the dictionary left as it is.
    expect(box.textContent).not.toContain('servers.install');
  });

  it('without Coolify: the two lines, the key masked, or the code of the log; never SSH', async () => {
    const copied = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: copied } });
    render(InstallServer);
    await userEvent.click(await screen.findByText('Pas de Coolify ?'));
    const manual = screen.getByTestId('install-manual');
    expect(await within(manual).findByTestId('claim-owner-line')).toHaveTextContent(`ESCOUADE_OWNER=${OWNER}`);
    expect(within(manual).getByTestId('claim-key-line')).toHaveTextContent('ESCOUADE_CLAIM_KEY=••••');
    expect(manual).toHaveTextContent('code de prise dans son journal');
    expect(shown()).not.toContain(CLAIM_KEY);
    expect(shown()).not.toMatch(/ssh/i);
    await userEvent.click(within(manual).getAllByRole('button', { name: 'Copier' })[1]);
    expect(copied).toHaveBeenCalledWith(`ESCOUADE_CLAIM_KEY=${CLAIM_KEY}`);
    await userEvent.click(within(manual).getByTestId('install-manual-add'));
    expect(adding.open).toBe(true);
    expect(installing.open).toBe(false);
  });

  it('left while it goes: the core is told, the form comes back', async () => {
    state.install = install({ steps: steps(1) });
    render(InstallServer);
    await userEvent.click(await screen.findByTestId('install-leave'));
    expect(await screen.findByTestId('install-go')).toBeInTheDocument();
    expect(backend.called('servers_install_close')).toHaveLength(1);
  });
});

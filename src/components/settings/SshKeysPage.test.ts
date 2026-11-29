// Réglages de l'espace › Clés SSH (ESC-4): the keys by their public half (never a private one), « Générer une clé », the
// public key to copy with where to paste it, « Importer une clé » (the pasted key dropped from the page), « Supprimer »
// confirmed; a host's fingerprint shown before it is accepted, compared with GitHub's; the config by host by a form,
// the gate's line offered for a host of the private network; « Tester » said simply; the agents' limit said.

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import type { HostEntry, SshKey, SshState } from '../../lib/ssh-keys';
import { fakeBackend, resetApp } from '../../test/ipc';
import SshKeysPage from './SshKeysPage.svelte';

const NOW = Date.now();
const deploy: SshKey = {
  name: 'deploy',
  kind: 'ed25519',
  fingerprint: 'SHA256:abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG',
  comment: 'escouade@serveur',
  public: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample escouade@serveur',
  private: true,
  createdAt: NOW,
  usedBy: [],
};

let state: SshState;
let backend: ReturnType<typeof fakeBackend>;

function serve() {
  backend = fakeBackend({
    ssh_state: () => state,
    ssh_key_generate: (a) => {
      const k = { ...deploy, name: a.name, comment: a.comment };
      state = { ...state, keys: [...state.keys, k] };
      return k;
    },
    ssh_key_import: (a) => {
      if (a.key.includes('ENCRYPTED')) throw new Error('Cette clé est protégée par une phrase de passe');
      const k = { ...deploy, name: a.name };
      state = { ...state, keys: [...state.keys, k] };
      return k;
    },
    ssh_key_delete: (a) => {
      state = { ...state, keys: state.keys.filter((k) => k.name !== a.name) };
      return null;
    },
    ssh_host_scan: (a) => ({
      id: 'scan1',
      host: a.host,
      port: a.port,
      keys: [{ kind: 'ed25519', fingerprint: 'SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU', published: true, state: 'new' }],
      publishedBy: 'GitHub',
      publishedPage: 'https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints',
      privateNetwork: false,
    }),
    ssh_host_accept: () => {
      state = {
        ...state,
        known: [
          {
            line: 0,
            hosts: 'github.com',
            hashed: false,
            kind: 'ed25519',
            fingerprint: 'SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU',
          },
        ],
      };
      return state.known;
    },
    ssh_host_remove: () => {
      state = { ...state, known: [] };
      return [];
    },
    ssh_config_save: (a) => {
      state = { ...state, hosts: [...state.hosts.filter((h) => h.alias !== a.previous), a.entry as HostEntry] };
      return state.hosts;
    },
    ssh_config_remove: (a) => {
      state = { ...state, hosts: state.hosts.filter((h) => h.alias !== a.alias) };
      return state.hosts;
    },
    ssh_test: (a) =>
      a.target === 'acme'
        ? { target: a.target, outcome: { kind: 'keyRefused' }, detail: 'git@gitlab: Permission denied (publickey).' }
        : { target: a.target, outcome: { kind: 'connected', account: 'octo' }, detail: '' },
  });
}

beforeEach(() => {
  setLang('fr');
  resetApp({ projects: [], agents: [] });
  connection.server = { id: 's1', name: 'Travail', ssh: 'travail', host: 'vps', remotePort: 1, device: 'Poste', active: true };
  state = { dir: '~/.ssh', keys: [], known: [], hosts: [], gate: false, privateHosts: [] };
  serve();
});

afterEach(() => {
  cleanup();
  connection.server = null;
});

describe('Réglages de l’espace › Clés SSH', () => {
  it('says whose keys they are and the agents’ limit', async () => {
    render(SshKeysPage);
    expect(await screen.findByText(/Les clés SSH de Travail, dans ~\/\.ssh/)).toBeInTheDocument();
    expect(screen.getByTestId('ssh-limit')).toHaveTextContent('ils peuvent lire ces clés');
    expect(screen.getByText('Aucune clé.')).toBeInTheDocument();
  });

  it('generates a key, then shows its public key to copy and where to paste it', async () => {
    const user = userEvent.setup();
    // After userEvent's own clipboard.
    const write = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: write }, configurable: true });
    render(SshKeysPage);
    await user.click(await screen.findByRole('button', { name: 'Générer une clé' }));
    const form = screen.getByTestId('ssh-key-form');
    const name = within(form).getByLabelText('Nom');
    await user.clear(name);
    await user.type(name, 'github');
    await user.type(within(form).getByLabelText('Commentaire'), 'escouade@serveur');
    await user.click(within(form).getByRole('button', { name: 'Générer' }));
    expect(backend.called('ssh_key_generate')[0].args).toEqual({ name: 'github', comment: 'escouade@serveur' });
    const row = await screen.findByTestId('ssh-key');
    expect(within(row).getByTestId('ssh-key-fingerprint')).toHaveTextContent(deploy.fingerprint);
    const pub = within(row).getByTestId('ssh-key-public');
    expect(pub).toHaveTextContent(deploy.public);
    expect(pub).toHaveTextContent('Deploy keys');
    expect(pub).toHaveTextContent('Allow write access');
    expect(row.textContent).not.toContain('PRIVATE');
    await user.click(within(row).getByRole('button', { name: 'Copier la clé publique' }));
    expect(write).toHaveBeenCalledWith(deploy.public);
  });

  it('imports a key and drops the pasted text, whatever came of it', async () => {
    const user = userEvent.setup();
    render(SshKeysPage);
    await user.click(await screen.findByRole('button', { name: 'Importer une clé' }));
    let form = screen.getByTestId('ssh-key-form');
    await user.type(within(form).getByLabelText('Nom'), 'locked');
    const area = within(form).getByLabelText('Clé privée') as HTMLTextAreaElement;
    await user.click(area);
    await user.paste('-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\n-----END RSA PRIVATE KEY-----');
    await user.click(within(form).getByRole('button', { name: 'Importer' }));
    await waitFor(() => expect(area.value).toBe(''));
    expect(state.keys).toEqual([]);
    form = screen.getByTestId('ssh-key-form');
    await user.click(within(form).getByLabelText('Clé privée'));
    await user.paste('-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----');
    await user.click(within(form).getByRole('button', { name: 'Importer' }));
    expect(await screen.findByTestId('ssh-key')).toHaveTextContent('locked');
    expect(screen.queryByTestId('ssh-key-form')).toBeNull();
  });

  it('deletes a key after a confirmation', async () => {
    state = { ...state, keys: [deploy] };
    const user = userEvent.setup();
    render(SshKeysPage);
    await user.click(within(await screen.findByTestId('ssh-key')).getByRole('button', { name: 'Supprimer' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Supprimer la clé « deploy » ?' });
    expect(backend.called('ssh_key_delete')).toHaveLength(0);
    await user.click(within(dialog).getByRole('button', { name: 'Supprimer' }));
    await waitFor(() => expect(backend.called('ssh_key_delete')[0].args).toEqual({ name: 'deploy' }));
    expect(await screen.findByText('Aucune clé.')).toBeInTheDocument();
  });

  it('shows a host’s fingerprint, compared with GitHub’s, before accepting it, then removes it', async () => {
    const user = userEvent.setup();
    render(SshKeysPage);
    await user.type(await screen.findByLabelText('Hôte'), 'github.com');
    await user.click(screen.getByRole('button', { name: 'Lire sa clé' }));
    const scan = await screen.findByTestId('ssh-scan');
    expect(scan).toHaveTextContent('SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU');
    expect(scan).toHaveTextContent('Publiée par GitHub');
    expect(within(scan).getByRole('link')).toHaveAttribute('href', expect.stringContaining('docs.github.com'));
    expect(backend.called('ssh_host_accept')).toHaveLength(0);
    await user.click(within(scan).getByRole('button', { name: 'Accepter' }));
    expect(backend.called('ssh_host_accept')[0].args).toEqual({ id: 'scan1' });
    const known = await screen.findByTestId('ssh-known');
    expect(known).toHaveTextContent('github.com');
    await user.click(within(known).getByRole('button', { name: 'Retirer' }));
    expect(backend.called('ssh_host_remove')[0].args).toEqual({
      line: 0,
      fingerprint: 'SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU',
    });
  });

  it('writes a host of the config by a form and tests it', async () => {
    state = { ...state, keys: [deploy] };
    const user = userEvent.setup();
    render(SshKeysPage);
    await user.click(await screen.findByRole('button', { name: 'Ajouter' }));
    const form = screen.getByTestId('ssh-host-form');
    await user.type(within(form).getByLabelText('Alias'), 'gh-deploy');
    await user.type(within(form).getByLabelText('Nom d’hôte'), 'github.com');
    await user.selectOptions(within(form).getByLabelText('Clé'), 'deploy');
    await user.type(within(form).getByLabelText('Bastion (ProxyJump)'), 'bastion');
    await user.click(within(form).getByRole('button', { name: 'Enregistrer' }));
    expect(backend.called('ssh_config_save')[0].args).toEqual({
      entry: { alias: 'gh-deploy', hostName: 'github.com', user: 'git', key: 'deploy', proxyJump: 'bastion', privateNetwork: false },
      previous: null,
    });
    const row = await screen.findByTestId('ssh-host');
    expect(row).toHaveTextContent('git@gh-deploy:org/depot.git');
    await user.click(within(row).getByRole('button', { name: 'Tester' }));
    expect(await within(row).findByTestId('ssh-test-result')).toHaveTextContent('Connecté en tant que octo.');
  });

  it('offers the private network’s line for a host of a project’s list', async () => {
    state = {
      ...state,
      gate: true,
      proxyCommand: '/usr/local/bin/escouade-server via %h %p',
      privateHosts: [{ host: 'gitlab.acme.internal', port: 22, projectId: 'p1', projectName: 'Démo' }],
    };
    const user = userEvent.setup();
    render(SshKeysPage);
    await user.click(await screen.findByRole('button', { name: 'Ajouter' }));
    const form = screen.getByTestId('ssh-host-form');
    await user.type(within(form).getByLabelText('Alias'), 'acme');
    expect(within(form).queryByTestId('ssh-private')).toBeNull();
    await user.type(within(form).getByLabelText('Nom d’hôte'), 'gitlab.acme.internal');
    const priv = within(form).getByTestId('ssh-private');
    expect(priv).toHaveTextContent('dans la liste du projet Démo');
    expect(priv).toHaveTextContent('ProxyCommand /usr/local/bin/escouade-server via %h %p');
    await user.click(within(priv).getByRole('checkbox'));
    expect(within(form).getByLabelText('Bastion (ProxyJump)')).toBeDisabled();
    await user.click(within(form).getByRole('button', { name: 'Enregistrer' }));
    expect(backend.called('ssh_config_save')[0].args.entry.privateNetwork).toBe(true);
    const row = await screen.findByTestId('ssh-host');
    await user.click(within(row).getByRole('button', { name: 'Tester' }));
    expect(await within(row).findByTestId('ssh-test-result')).toHaveTextContent('Clé refusée : ajoute la clé publique');
  });

  it('says the gate is not running for a host of the list', async () => {
    state = { ...state, privateHosts: [{ host: 'gitlab.acme.internal', port: 22, projectId: 'p1', projectName: 'Démo' }] };
    const user = userEvent.setup();
    render(SshKeysPage);
    await user.click(await screen.findByRole('button', { name: 'Ajouter' }));
    const form = screen.getByTestId('ssh-host-form');
    await user.type(within(form).getByLabelText('Nom d’hôte'), 'gitlab.acme.internal');
    const priv = within(form).getByTestId('ssh-private');
    expect(priv).toHaveTextContent('La porte du réseau privé ne tourne pas ici.');
    expect(within(priv).getByRole('checkbox')).toBeDisabled();
  });

  it('tests a free target and reads in English', async () => {
    setLang('en');
    const user = userEvent.setup();
    render(SshKeysPage);
    await user.type(await screen.findByLabelText('Test a connection'), 'git@github.com');
    await user.click(screen.getByRole('button', { name: 'Test' }));
    expect(await screen.findByTestId('ssh-test-result')).toHaveTextContent('Connected as octo.');
    expect(backend.called('ssh_test')[0].args).toEqual({ target: 'git@github.com' });
  });
});

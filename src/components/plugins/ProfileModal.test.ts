import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { kindsOf, type ProfileSecrets } from '../../lib/plugin-profiles';
import type { PluginView, SecretState, SecretsFile } from '../../lib/plugins';
import { installedPlugin } from '../../test/plugins';
import { fakeBackend, resetApp } from '../../test/ipc';
import ProfileModal from './ProfileModal.svelte';

// A profile's secrets where the system has no keychain (issue #37, ESC-879): as a plugin's secret does (ESC-499), the refusal
// says why beside its field and offers the file readable by the user alone, never taken by itself; the window stays open
// until each is settled; kept in the file, a secret is said so, is forgotten, and moves to a keychain that comes.

vi.mock('../../lib/terminals', () => ({ launchLog: () => ({}), disposeLog() {} }));

const ID = 'dev.exemple.tunnel';
const NEW = 'aaaaaaaaaaaaaaaa';
const PATH = '/home/ada/.escouade/plugin-secrets.json';
const REFUSED = { message: 'Pas de trousseau système sur ce poste : le secret n’a pas été gardé.', keychainRefused: true };
const CONFIG = 'client\nremote vpn.exemple.test 1194\n';

function tunnel(): PluginView {
  const p = installedPlugin({
    id: ID,
    name: 'Tunnel',
    version: '1.4.0',
    escouade: { api: '1', min: '2.2.0' },
    permissions: { secrets: ['profile:vpn'] },
    contributes: {
      profiles: [
        {
          id: 'vpn',
          title: { fr: 'Profils VPN', en: 'VPN profiles' },
          nameField: 'name',
          fields: [
            { key: 'name', type: 'string', title: { fr: 'Nom du profil', en: 'Profile name' } },
            { key: 'password', secret: true, title: { fr: 'Mot de passe', en: 'Password' } },
            { key: 'ovpn', secret: true, multiline: true, title: 'Configuration' },
          ],
        },
      ],
    },
  });
  return { ...p, name: 'Tunnel' };
}

/** A machine without a keychain (`keychain`: one there now): each secret kept where the commands put it. */
function backend(keychain = false, start: Record<string, Partial<SecretState>> = {}) {
  const states: Record<string, SecretState> = {
    password: { key: 'password', kept: false, inFile: false, ...start.password },
    ovpn: { key: 'ovpn', kept: false, inFile: false, ...start.ovpn },
  };
  const file = (): SecretsFile => ({
    chosen: Object.values(states).some((s) => s.inFile),
    path: PATH,
    keychain,
    secrets: Object.values(states)
      .filter((s) => s.inFile)
      .map((s) => ({ plugin: ID, pluginName: 'Tunnel', key: s.key, profile: 'Interne' })),
  });
  const secrets = (): ProfileSecrets[] => [{ kind: 'vpn', profile: NEW, secrets: Object.values(states) }];
  return fakeBackend({
    secrets_file: file,
    plugin_profile_secrets: secrets,
    plugin_profile_save: () => [tunnel(), NEW],
    plugin_profile_secret: (a: { key: string; value: string; inFile: boolean }) => {
      const s = states[a.key];
      if (!a.value) states[a.key] = { ...s, kept: false, inFile: false };
      else if (a.inFile) states[a.key] = { ...s, kept: true, inFile: true };
      else if (!keychain) throw REFUSED;
      else states[a.key] = { ...s, kept: true, inFile: false };
      return null;
    },
    plugin_profile_secret_move: (a: { key: string }) => {
      states[a.key] = { ...states[a.key], inFile: false };
      return null;
    },
    plugin_profile_delete: () => [tunnel(), { projects: [] }],
  });
}

function open(profile: { id: string; values: Record<string, unknown> } | null, secrets: SecretState[] = []) {
  const onclose = vi.fn();
  const plugin = tunnel();
  render(ProfileModal, { plugin, kind: kindsOf(plugin.manifest)[0], profile, secrets, onclose });
  return onclose;
}

describe('the secrets of a profile without a system keychain', () => {
  beforeEach(() => {
    resetApp();
    setLang('fr');
  });

  it('offers the file for each secret refused, writes nothing there before the choice, and stays open until settled', async () => {
    const ipc = backend();
    const onclose = open(null);
    const dialog = await screen.findByRole('dialog');
    await userEvent.type(within(dialog).getByLabelText('Nom du profil'), 'Interne');
    await userEvent.type(within(dialog).getByPlaceholderText('Colle la valeur'), 'not-a-real-password');
    const config = within(dialog).getByRole('textbox', { name: 'Configuration' });
    await userEvent.click(config);
    await userEvent.paste(CONFIG);
    await userEvent.click(within(dialog).getByRole('button', { name: 'Enregistrer' }));

    // Both refused, said why, the file offered at each; nothing kept in the file by itself, the window open.
    expect(ipc.called('plugin_profile_secret').map((c) => c.args)).toEqual([
      { id: ID, kind: 'vpn', profile: NEW, key: 'password', value: 'not-a-real-password', inFile: false },
      { id: ID, kind: 'vpn', profile: NEW, key: 'ovpn', value: CONFIG, inFile: false },
    ]);
    expect(onclose).not.toHaveBeenCalled();
    const pw = within(dialog).getByRole('group', { name: 'Mot de passe' });
    expect(within(pw).getByRole('alert')).toHaveTextContent(REFUSED.message);
    expect(pw).toHaveTextContent(`Le secret sera écrit en clair sur le disque, dans ${PATH}`);
    const ovpn = within(dialog).getByRole('group', { name: 'Configuration' });
    expect(within(ovpn).getByRole('button', { name: 'Garder dans un fichier lisible de toi seul' })).toBeInTheDocument();

    // The choice, secret by secret.
    await userEvent.click(within(pw).getByRole('button', { name: 'Garder dans un fichier lisible de toi seul' }));
    expect(ipc.called('plugin_profile_secret').at(-1)!.args).toEqual({
      id: ID,
      kind: 'vpn',
      profile: NEW,
      key: 'password',
      value: 'not-a-real-password',
      inFile: true,
    });
    expect(pw).toHaveTextContent('Gardé dans un fichier lisible de toi seul');
    expect(within(pw).queryByRole('alert')).toBeNull();
    await userEvent.click(within(ovpn).getByRole('button', { name: 'Garder dans un fichier lisible de toi seul' }));
    expect(ipc.called('plugin_profile_secret').at(-1)!.args).toMatchObject({ key: 'ovpn', value: CONFIG, inFile: true });
    expect(within(ovpn).queryByRole('alert')).toBeNull();

    // Then « Enregistrer » ends: nothing typed is left, nothing more is kept.
    const before = ipc.called('plugin_profile_secret').length;
    await userEvent.click(within(dialog).getByRole('button', { name: 'Enregistrer' }));
    expect(ipc.called('plugin_profile_secret')).toHaveLength(before);
    expect(onclose).toHaveBeenCalled();
  });

  it('offers no file when the keychain was not the cause', async () => {
    resetApp();
    const ipc = fakeBackend({
      secrets_file: () => null,
      plugin_profile_save: () => [tunnel(), NEW],
      plugin_profile_secret: () => {
        throw { message: 'Ce secret dépasse 64 Kio : il n’a pas été gardé.', keychainRefused: false };
      },
    });
    open(null);
    const dialog = await screen.findByRole('dialog');
    await userEvent.type(within(dialog).getByLabelText('Nom du profil'), 'Interne');
    await userEvent.type(within(dialog).getByPlaceholderText('Colle la valeur'), 'not-a-real-password');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Enregistrer' }));
    expect(ipc.called('plugin_profile_secret')).toHaveLength(1);
    expect(within(dialog).getByRole('alert')).toHaveTextContent('Ce secret dépasse 64 Kio');
    expect(within(dialog).queryByRole('button', { name: 'Garder dans un fichier lisible de toi seul' })).toBeNull();
  });

  it('says a secret is in the file, forgets it, and moves it to a keychain that came', async () => {
    const ipc = backend(true, { password: { kept: true, inFile: true }, ovpn: { kept: true, inFile: true } });
    open({ id: NEW, values: { name: 'Interne' } }, [
      { key: 'password', kept: true, inFile: true },
      { key: 'ovpn', kept: true, inFile: true, size: { lines: 2, bytes: CONFIG.length } },
    ]);
    const dialog = await screen.findByRole('dialog', { name: 'Profil « Interne »' });
    const pw = within(dialog).getByRole('group', { name: 'Mot de passe' });
    expect(pw).toHaveTextContent('Gardé dans un fichier lisible de toi seul');
    const ovpn = within(dialog).getByRole('group', { name: 'Configuration' });
    expect(ovpn).toHaveTextContent('2 lignes');
    expect(within(ovpn).queryByRole('textbox')).toBeNull();

    // « Déplacer vers le trousseau », only once the file is known and a keychain is there.
    await userEvent.click(await within(ovpn).findByRole('button', { name: 'Déplacer vers le trousseau' }));
    expect(ipc.called('plugin_profile_secret_move')[0].args).toEqual({ id: ID, kind: 'vpn', profile: NEW, key: 'ovpn' });
    expect(within(ovpn).queryByRole('button', { name: 'Déplacer vers le trousseau' })).toBeNull();

    // « Oublier »: out of the file.
    await userEvent.click(within(pw).getByRole('button', { name: 'Oublier' }));
    expect(ipc.called('plugin_profile_secret').at(-1)!.args).toMatchObject({ key: 'password', value: '' });
    expect(pw).toHaveTextContent('Aucun');
  });

  it('deletes the profile with its secrets in the file', async () => {
    const ipc = backend(false, { password: { kept: true, inFile: true } });
    const onclose = open({ id: NEW, values: { name: 'Interne' } }, [{ key: 'password', kept: true, inFile: true }]);
    const dialog = await screen.findByRole('dialog', { name: 'Profil « Interne »' });
    expect(within(dialog).queryByRole('button', { name: 'Déplacer vers le trousseau' })).toBeNull();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Supprimer le profil' }));
    await userEvent.click(within(dialog).getByRole('button', { name: 'Supprimer' }));
    expect(ipc.called('plugin_profile_delete')[0].args).toEqual({ id: ID, kind: 'vpn', profile: NEW });
    expect(onclose).toHaveBeenCalled();
  });
});

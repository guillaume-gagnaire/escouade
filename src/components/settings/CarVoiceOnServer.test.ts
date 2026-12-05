// « La voix en voiture, sur Travail » (CAR-3, ESC-725): on a server space, the voice of the calls from the car is the
// server's. Whisper and Piper there, or a service on line whose key is kept in the server's file of secrets: the key is
// sent once, never shown again (the view says which services have one); `voice.onlineAllowed` off leaves Whisper and
// Piper alone. On this computer, nothing shows.

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { connection, setInBrowserPage, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import type { CarVoiceView } from '../../lib/ipc';
import { fakeBackend, resetApp } from '../../test/ipc';
import CarVoiceOnServer from './CarVoiceOnServer.svelte';

const TRAVAIL: ServerInfo = {
  id: 's1',
  name: 'Travail',
  ssh: 'acme-escouade',
  host: 'escouade.acme.internal',
  remotePort: 46480,
  device: 'DESKTOP · Windows',
  active: true,
};

const SERVICES = [
  { id: 'elevenlabs', label: 'ElevenLabs' },
  { id: 'deepgram', label: 'Deepgram' },
];

function view(patch: Partial<CarVoiceView> = {}): CarVoiceView {
  return {
    transcription: 'local',
    service: 'elevenlabs',
    speech: 'local',
    speechService: 'elevenlabs',
    services: SERVICES,
    keys: [],
    onlineAllowed: true,
    ...patch,
  };
}

beforeEach(() => {
  setLang('fr');
  resetApp();
  connection.server = TRAVAIL;
  connection.secretsInFile = true;
});
afterEach(() => {
  cleanup();
  connection.server = null;
  connection.secretsInFile = false;
});

describe('La voix en voiture, sur un serveur', () => {
  it('shows nothing on this computer, and asks the core nothing', async () => {
    connection.server = null;
    const backend = fakeBackend({ car_voice_get: () => view() });
    render(CarVoiceOnServer);
    await Promise.resolve();
    expect(screen.queryByTestId('car-voice')).toBeNull();
    // Nothing asked of the core: the voice of this computer is the window's.
    expect(backend.calls.some((c) => c.cmd === 'car_voice_get')).toBe(false);
  });

  it('chooses a service on line to hear, keeps its key on the server and never shows it again', async () => {
    let current = view();
    const backend = fakeBackend({
      car_voice_get: () => current,
      car_voice_set: (a) => (current = { ...current, ...(a.choice as Partial<CarVoiceView>) }),
      car_voice_key_set: (a) => (current = { ...current, keys: [a.service as string] }),
      car_voice_key_delete: () => (current = { ...current, keys: [] }),
    });
    render(CarVoiceOnServer);
    expect(await screen.findByText('La voix en voiture, sur Travail')).toBeTruthy();
    const hear = screen.getByRole('group', { name: 'Entendre' });
    expect(hear.querySelector('[aria-pressed="true"]')?.textContent).toBe('Whisper, sur Travail');
    // No key asked while Whisper and Piper serve.
    expect(screen.queryByLabelText('Clé ElevenLabs')).toBeNull();

    await userEvent.click(within(hear).getByRole('button', { name: 'Un service en ligne' }));
    await waitFor(() => expect(backend.calls.find((c) => c.cmd === 'car_voice_set')).toBeTruthy());
    expect(backend.calls.find((c) => c.cmd === 'car_voice_set')!.args).toEqual({
      choice: { transcription: 'online', service: 'elevenlabs', speech: 'local', speechService: 'elevenlabs' },
    });
    const input = await screen.findByLabelText('Clé ElevenLabs');
    expect(screen.getByText('Pas de clé sur Travail : sans elle, ce service ne marche pas en voiture.')).toBeTruthy();
    await userEvent.type(input, 'sk-secret-42{Enter}');
    await waitFor(() => expect(screen.getByText('Clé gardée sur Travail')).toBeTruthy());
    expect(backend.calls.find((c) => c.cmd === 'car_voice_key_set')!.args).toEqual({
      service: 'elevenlabs',
      key: 'sk-secret-42',
    });
    // The key is gone from the page: no field holds it, the text never shows it.
    expect(screen.queryByLabelText('Clé ElevenLabs')).toBeNull();
    expect(document.body.textContent).not.toContain('sk-secret');
    // Kept in a file on Travail, as the other secrets of a server.
    expect(document.body.textContent).toContain('Gardée dans un fichier sur Travail');

    await userEvent.click(screen.getByRole('button', { name: 'Oublier' }));
    expect(await screen.findByLabelText('Clé ElevenLabs')).toBeTruthy();
    expect(backend.calls.some((c) => c.cmd === 'car_voice_key_delete' && c.args?.service === 'elevenlabs')).toBe(true);
  });

  it('says the policy that leaves Whisper and Piper alone, and offers no service', async () => {
    fakeBackend({ car_voice_get: () => view({ onlineAllowed: false }) });
    render(CarVoiceOnServer);
    expect(await screen.findByText(/Imposé sur Travail : Whisper et Piper seulement \(voice\.onlineAllowed\)\./)).toBeTruthy();
    expect(screen.queryByRole('group', { name: 'Entendre' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Un service en ligne' })).toBeNull();
  });

  it('shows in the page the server serves, named by its machine', async () => {
    connection.server = null;
    connection.machine = { host: 'vps-travail', user: 'escouade', os: 'linux' };
    const before = setInBrowserPage(true);
    try {
      fakeBackend({ car_voice_get: () => view() });
      render(CarVoiceOnServer);
      expect(await screen.findByText('La voix en voiture, sur vps-travail')).toBeTruthy();
    } finally {
      setInBrowserPage(before);
      connection.machine = null;
    }
  });
});

// The setup key (ESC-977, docs/TEAM-MULTI.md § 5.2) from « Ajouter un serveur »: a new server of either kind that says
// `setup` waits for the UUID v4 posed in its configuration; the field « Clé d'installation » comes first, its form
// checked before anything leaves, masked, cleared once taken; the claim code of the log stays below. A server that
// does not say `setup` keeps today's screen. « Inscrire ce poste » offers a setup key drawn here, masked, copied
// whole. The keys of these tests are drawn: none is written here.

import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { adding, drawSetupKey, readSetupKey, type Recognition, type Recognized } from '../../lib/servers.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import AddServer from './AddServer.svelte';

const OWNER = 'escouade-owner:ed25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA';
const UUID_V4 = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
let answer: Recognition;
let backend: ReturnType<typeof fakeBackend>;

const found = (over: Partial<Recognized>): Recognition => ({
  outcome: 'recognized',
  kind: 'run',
  url: 'https://escouade.acme.fr',
  host: 'escouade.acme.fr',
  by: 'wellKnown',
  protocol: 2,
  minProtocol: 1,
  certificate: 'own',
  tried: [],
  ...over,
});

async function typeAndGo(text: string) {
  render(AddServer);
  await userEvent.type(screen.getByRole('textbox', { name: 'Adresse du serveur' }), text);
  await userEvent.keyboard('{Enter}');
}

describe('the setup key, read and drawn', () => {
  it('a UUID v4 alone, its line too, any case', () => {
    const key = drawSetupKey();
    expect(key).toMatch(UUID_V4);
    expect(readSetupKey(key)).toBe(key);
    expect(readSetupKey(` ESCOUADE_SETUP_KEY="${key.toUpperCase()}" `)).toBe(key.toUpperCase());
    const v1 = `${key.slice(0, 14)}1${key.slice(15)}`;
    const variant = `${key.slice(0, 19)}c${key.slice(20)}`;
    for (const bad of [v1, variant, key.replaceAll('-', ''), `${key}0`, 'mot de passe', '']) expect(readSetupKey(bad), bad).toBeNull();
    expect(new Set(Array.from({ length: 32 }, drawSetupKey)).size).toBe(32);
  });
});

describe('« Ajouter un serveur » of a server that waits for its setup', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    adding.open = true;
    backend = fakeBackend({
      servers_recognize: () => answer,
      servers_claim_lines: () => ({ owner: OWNER, claimKey: '0f'.repeat(32) }),
      servers_claim: () => ({ outcome: 'ok', value: 'srv-1' }),
      servers_claim_team: () => ({ outcome: 'ok', value: { server: 'team.acme.fr', fingerprint: 'AB3D EF5G HJ6K MN7P' } }),
      servers_view: () => ({ servers: [], active: null, tokensInFile: false, thisDevice: 'DESKTOP-7QK2 · Windows' }),
    });
  });
  afterEach(cleanup);

  it('an execution server: the setup key first, its form checked, masked, then cleared; the claim code below', async () => {
    answer = found({ claimable: true, setup: true });
    await typeAndGo('escouade.acme.fr');
    expect(await screen.findByTestId('add-server-kind')).toHaveTextContent('en attente d’installation');
    const setup = await screen.findByTestId('claim-setup');
    expect(setup).toHaveTextContent('Ce serveur est en attente d’installation');
    expect(setup).toHaveTextContent('ESCOUADE_SETUP_KEY');
    // The claim code of the log, as a fallback, below.
    const code = screen.getByTestId('claim-code');
    expect(code).toHaveTextContent('Pas la clé sous la main ? Le code de prise');
    expect(setup.compareDocumentPosition(code) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.queryByTestId('claim-inscribe')).toBeNull();

    const field = screen.getByTestId('claim-setup-key');
    expect(field).toHaveAttribute('type', 'password');
    const go = screen.getByTestId('claim-setup-go');
    expect(go).toBeDisabled();
    // Another form: said, and nothing leaves.
    await userEvent.type(field, 'pas-une-cle');
    expect(screen.getByTestId('claim-setup-form')).toHaveTextContent('UUID v4');
    expect(go).toBeDisabled();
    expect(backend.called('servers_claim')).toHaveLength(0);
    // The key posed: taken by it, no code, no paste.
    const key = drawSetupKey();
    await userEvent.clear(field);
    await userEvent.type(field, key);
    expect(screen.queryByTestId('claim-setup-form')).toBeNull();
    await userEvent.click(go);
    const ask = backend.called('servers_claim')[0].args.ask;
    expect(ask).toMatchObject({ url: 'https://escouade.acme.fr', setup: key, name: 'escouade.acme.fr' });
    expect(ask.code).toBeUndefined();
    expect(ask.pasted).toBeUndefined();
    expect(await screen.findByTestId('claim-done')).toHaveTextContent('Le serveur est à toi');
    expect(document.body.innerHTML).not.toContain(key);
  });

  it('a team server: the same field, taken by `servers_claim_team`', async () => {
    answer = found({ kind: 'team', url: 'https://team.acme.fr', host: 'team.acme.fr', claimable: true, setup: true });
    await typeAndGo('team.acme.fr');
    const setup = await screen.findByTestId('claim-setup');
    expect(setup).toHaveTextContent('tu en seras le propriétaire');
    const key = drawSetupKey();
    await userEvent.type(screen.getByTestId('claim-setup-key'), `ESCOUADE_SETUP_KEY=${key}`);
    await userEvent.click(screen.getByTestId('claim-setup-go'));
    expect(backend.called('servers_claim_team')[0].args.ask).toMatchObject({ url: 'https://team.acme.fr', setup: key });
    const done = await screen.findByTestId('claim-done');
    expect(done).toHaveAttribute('data-kind', 'team');
  });

  it('a wrong key: the core’s words, nothing taken', async () => {
    answer = found({ claimable: true, setup: true });
    backend = fakeBackend({
      servers_recognize: () => answer,
      servers_claim_lines: () => ({ owner: OWNER, claimKey: '0f'.repeat(32) }),
      servers_claim: () => ({
        outcome: 'problem',
        problem: { kind: 'refused', code: 'claim-setup', message: 'Ce n’est pas la clé d’installation de ce serveur.' },
      }),
      servers_view: () => ({ servers: [], active: null, tokensInFile: false, thisDevice: 'DESKTOP-7QK2 · Windows' }),
    });
    await typeAndGo('escouade.acme.fr');
    await userEvent.type(await screen.findByTestId('claim-setup-key'), drawSetupKey());
    await userEvent.click(screen.getByTestId('claim-setup-go'));
    expect(await screen.findByTestId('claim-problem')).toHaveTextContent('Ce n’est pas la clé d’installation de ce serveur.');
    expect(screen.queryByTestId('claim-done')).toBeNull();
    expect(screen.getByTestId('claim-setup')).toBeInTheDocument();
  });

  it('a server that does not say `setup` keeps today’s screen, and offers a setup key drawn here, masked', async () => {
    const write = vi.fn(async (_: string) => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: write }, configurable: true });
    answer = found({ claimable: true });
    await typeAndGo('escouade.acme.fr');
    expect(await screen.findByTestId('claim-code')).toHaveTextContent('Le code de prise');
    expect(screen.queryByTestId('claim-setup')).toBeNull();
    const offer = await screen.findByTestId('setup-key-offer');
    expect(offer).toHaveTextContent('Ou une clé d’installation');
    expect(screen.getByTestId('setup-key-line')).toHaveTextContent('ESCOUADE_SETUP_KEY=••••');
    await userEvent.click(screen.getByTestId('setup-key-copy'));
    const copied = write.mock.calls[0][0];
    expect(copied).toMatch(/^ESCOUADE_SETUP_KEY=/);
    const key = copied.slice('ESCOUADE_SETUP_KEY='.length);
    expect(key).toMatch(UUID_V4);
    // Shown nowhere, sent nowhere.
    expect(document.body.innerHTML).not.toContain(key);
    for (const c of backend.calls) expect(JSON.stringify(c)).not.toContain(key);
  });

  it('in English', async () => {
    setLang('en');
    answer = found({ claimable: true, setup: true });
    render(AddServer);
    await userEvent.type(screen.getByRole('textbox', { name: 'Server address' }), 'escouade.acme.fr');
    await userEvent.keyboard('{Enter}');
    const setup = await screen.findByTestId('claim-setup');
    expect(setup).toHaveTextContent('This server is waiting for its setup');
    expect(setup).toHaveTextContent('Setup key');
    expect(screen.getByTestId('claim-code')).toHaveTextContent('No key at hand? The claim code');
  });
});

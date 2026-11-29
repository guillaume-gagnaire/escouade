// The screens of the browser's page (BC-2, ESC-711): its pairing (the code and the name, the refusals said, the trace
// of a revocation, the server forgotten, another version once reloaded), and « Oublier ce serveur » in its settings.

import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { browserClient } from '../../lib/browser-client.svelte';
import * as client from '../../lib/browser-client.svelte';
import { setLang } from '../../lib/i18n';
import BrowserForget from './BrowserForget.svelte';
import BrowserPairing from './BrowserPairing.svelte';

describe('the browser’s pairing screen', () => {
  beforeEach(() => {
    setLang('fr');
    Object.assign(browserClient, { screen: 'pairing', revoked: null, notice: '', error: '', busy: false, versions: null });
  });
  afterEach(cleanup);

  it('asks the code and a name, and pairs with them', async () => {
    const pair = vi.spyOn(client, 'pairBrowser').mockResolvedValue(true);
    render(BrowserPairing);
    expect(screen.getByRole('heading', { name: 'Appairer ce navigateur' })).toBeTruthy();
    expect(screen.getByText(/aucun jeton n’est enregistré/)).toBeTruthy();
    expect(screen.getByTestId('browser-port-note').textContent).toContain('Garde cette adresse à Escouade seul');
    const submit = screen.getByRole('button', { name: 'Appairer' }) as HTMLButtonElement;
    expect(submit.disabled).toBe(true);
    await userEvent.type(screen.getByTestId('browser-pair-code'), 'abcd-efgh');
    const name = screen.getByTestId('browser-pair-name') as HTMLInputElement;
    await userEvent.clear(name);
    await userEvent.type(name, 'Tablette');
    expect(submit.disabled).toBe(false);
    await userEvent.click(submit);
    expect(pair).toHaveBeenCalledWith('abcd-efgh', 'Tablette');
  });

  it('says why a pairing failed, a revocation and a server forgotten', async () => {
    browserClient.error = 'Ce code a expiré : demande-en un nouveau (escouade-server pair).';
    browserClient.revoked = { device: 'Tablette', at: Date.UTC(2026, 10, 28, 9), by: 'Portable' };
    render(BrowserPairing);
    expect(screen.getByTestId('browser-pair-error').textContent).toContain('expiré');
    expect(screen.getByTestId('browser-revoked').textContent).toMatch(/« Tablette » a été révoqué le .*« Portable »/);
    cleanup();
    browserClient.revoked = null;
    browserClient.notice = 'Ce serveur est oublié : la clé de ce navigateur est effacée.';
    render(BrowserPairing);
    expect(screen.getByRole('status').textContent).toContain('oublié');
  });

  it('says another version of the server once the page was reloaded for it', () => {
    browserClient.screen = 'version';
    browserClient.versions = { server: '2.3.1', client: '2.3.0' };
    render(BrowserPairing);
    expect(screen.getByRole('alert').textContent).toContain('2.3.1');
    expect(screen.queryByTestId('browser-pair-code')).toBeNull();
  });
});

describe('« Oublier ce serveur »', () => {
  beforeEach(() => setLang('fr'));
  afterEach(cleanup);

  it('asks first, then forgets the server', async () => {
    const forget = vi.spyOn(client, 'forgetServer').mockResolvedValue(true);
    render(BrowserForget);
    await userEvent.click(screen.getByTestId('browser-forget-button'));
    expect(screen.getByRole('alert').textContent).toContain('révoqué sur le serveur');
    expect(forget).not.toHaveBeenCalled();
    await userEvent.click(screen.getByTestId('browser-forget-confirm'));
    expect(forget).toHaveBeenCalledTimes(1);
  });
});

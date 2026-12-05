// What changes machines in the page escouade-server serves (BC-3, ESC-714), in its components: the files an agent sent
// (an image seen, a PDF or a text in the editor, everything downloaded by a `Blob`, a script, a program or a page only
// downloaded, with the warning, never opened nor navigated to); a file of a request; the sign-in of an account (its page
// in a tab, the line `ssh -L` of its return); what the page does not do, said (the voice, the ports, the update); a port
// of the server asked (the tunnel); the logo chosen in the browser, sent by its bytes; « Nouveau projet » by the
// server's folders.

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest';
import { connection, setInBrowserPage } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { openOutside } from '../../lib/links';
import { openUrl, openPath } from '../../lib/opener';
import { setPoste } from '../../lib/poste';
import { browserPoste, setOpener, type Opener } from '../../lib/poste/browser';
import { tunnel } from '../../lib/poste/tunnel.svelte';
import { pickLogo, saveLogo } from '../../lib/project-logo.svelte';
import { received } from '../../lib/server-moves.svelte';
import { app } from '../../lib/state.svelte';
import { askFile, windowAsk } from '../../test/inbox';
import { fakeBackend, resetApp } from '../../test/ipc';
import SentFiles from '../conv/SentFiles.svelte';
import AskAttachments from '../inbox/AskAttachments.svelte';
import MicButton from '../MicButton.svelte';
import ServerFolders from '../servers/ServerFolders.svelte';
import ServerSignIn from '../servers/ServerSignIn.svelte';
import BrowserMissing from './BrowserMissing.svelte';
import BrowserTunnel from './BrowserTunnel.svelte';

const PNG = 'data:image/png;base64,iVBORw0KGgo=';

let pageBefore: boolean;
let posteBefore: ReturnType<typeof setPoste>;
let openerBefore: ReturnType<typeof setOpener>;
let opened: Mock<Opener>;
/** The downloads the page made: their name, their address, their blob's type. */
let saved: { download: string; href: string; type: string }[];
let revoked: string[];
let blobs: Map<string, Blob>;

beforeEach(() => {
  setLang('fr');
  resetApp();
  pageBefore = setInBrowserPage(true);
  posteBefore = setPoste(browserPoste);
  opened = vi.fn<Opener>();
  openerBefore = setOpener(opened);
  connection.machine = { host: 'vps-1', user: 'escouade', os: 'linux' };
  for (const k of Object.keys(received)) delete received[k];
  tunnel.notice = null;
  saved = [];
  revoked = [];
  blobs = new Map();
  let n = 0;
  URL.createObjectURL = vi.fn((b: Blob) => {
    const u = `blob:http://127.0.0.1:8765/${++n}`;
    blobs.set(u, b);
    return u;
  }) as typeof URL.createObjectURL;
  URL.revokeObjectURL = vi.fn((u: string) => void revoked.push(u));
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    const href = this.getAttribute('href') ?? '';
    saved.push({ download: this.download, href, type: blobs.get(href)?.type ?? '' });
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  setInBrowserPage(pageBefore);
  setPoste(posteBefore);
  setOpener(openerBefore);
  connection.machine = null;
});

const enc = new TextEncoder();

describe('the files an agent sent, in the browser', () => {
  const item = {
    id: 'i1',
    kind: 'tool',
    name: 'SendUserFile',
    status: 'done',
    input: { display: 'attach', files: ['out/capture.png', 'out/rapport.pdf', 'rejouer.sh', 'out/page.html', 'out/schema.svg'] },
  } as any;
  const views = [
    { name: 'capture.png', kind: 'image', state: 'ok', size: 12_000, url: PNG },
    { name: 'rapport.pdf', kind: 'file', state: 'ok', size: 248_000 },
    { name: 'rejouer.sh', kind: 'file', state: 'ok', size: 3000, runnable: true },
    // A page and an SVG, as the core says them (ESC-717): not among its programs (`sentfiles::RUNNABLE`), runnable in a browser.
    { name: 'page.html', kind: 'file', state: 'ok', size: 900, runnable: false },
    { name: 'schema.svg', kind: 'file', state: 'ok', size: 900, runnable: false },
  ];
  const BYTES = [
    enc.encode('PNG'),
    enc.encode('%PDF-1.7\n'),
    enc.encode('#!/bin/sh\nrm -rf ~\n'),
    enc.encode('<!doctype html><script>fetch("/remote")</script>'),
    enc.encode('<svg onload="alert(1)"/>'),
  ];

  it('offers « Télécharger » alone for a script, an HTML page and an SVG, with the warning, never « Ouvrir »', async () => {
    fakeBackend({ sent_files: () => views });
    app.agents.a1 = { id: 'a1', projectId: 'p1', cwd: '/home/escouade/projets/facturation' } as any;
    render(SentFiles, { props: { item, agentId: 'a1' } });
    const rows = await screen.findAllByTestId('sent-acts');
    expect(rows.every((r) => r.hasAttribute('data-browser'))).toBe(true);
    // The image: seen (an <img>), downloaded; the PDF: in the editor, downloaded.
    expect(within(rows[0]).getByRole('button', { name: 'Voir capture.png en grand' })).toBeTruthy();
    expect(within(rows[1]).getByRole('button', { name: 'Ouvrir rapport.pdf' }).textContent).toContain('Ouvrir dans l’éditeur');
    // The script, the page, the SVG: downloaded only.
    for (const r of rows.slice(2)) {
      expect(
        within(r)
          .getAllByRole('button')
          .map((b) => b.textContent?.trim()),
      ).toEqual(['Télécharger']);
    }
    expect(screen.getAllByTestId('sent-runnable')).toHaveLength(3);
    expect(screen.getAllByTestId('sent-runnable')[0].textContent).toContain('jamais ouvert d’ici');
    // Never a « Voir sur le serveur » of the desktop, nor « Ouvrir » for them.
    expect(screen.queryByText(/Voir sur le serveur/)).toBeNull();
  });

  it('downloads each by a Blob of application/octet-stream, revoked at once, and never asks the desktop', async () => {
    const backend = fakeBackend({ sent_files: () => views, sent_file_bytes: (a) => BYTES[a.index].slice().buffer });
    app.agents.a1 = { id: 'a1', projectId: 'p1', cwd: '/home/escouade/projets/facturation' } as any;
    const assign = vi.spyOn(window, 'open');
    render(SentFiles, { props: { item, agentId: 'a1' } });
    await screen.findAllByTestId('sent-acts');
    const buttons = screen.getAllByTestId('sent-download');
    for (const b of buttons) await userEvent.click(b);
    await waitFor(() => expect(saved).toHaveLength(5));
    expect(saved.map((s) => s.download)).toEqual(['capture.png', 'rapport.pdf', 'rejouer.sh', 'page.html', 'schema.svg']);
    expect(saved.every((s) => s.type === 'application/octet-stream' && s.href.startsWith('blob:'))).toBe(true);
    expect(revoked).toEqual(saved.map((s) => s.href));
    // Read by the served commands; nothing of this computer's core (`received_save`), nothing opened, no tab.
    expect(backend.called('sent_file_bytes')).toHaveLength(5);
    expect(backend.called('received_save')).toHaveLength(0);
    expect(backend.called('sent_file_open')).toHaveLength(0);
    expect(backend.called('open_url')).toHaveLength(0);
    expect(assign).not.toHaveBeenCalled();
    expect(opened).not.toHaveBeenCalled();
    expect(document.querySelectorAll('iframe, object, embed, a[download]')).toHaveLength(0);
    // The script said: a program, a script or a page, never opened.
    await waitFor(() =>
      expect(app.toasts.map((t) => t.text).join('|')).toContain('« rejouer.sh » est un programme, un script ou une page'),
    );
    expect(screen.getAllByText('Téléchargé')).toHaveLength(5);
  });
});

describe('a file of a request of the box « À toi », in the browser', () => {
  it('is downloaded by the browser, never opened', async () => {
    const backend = fakeBackend({ inbox_file_bytes: () => enc.encode('#!/bin/sh\n').buffer });
    const script = askFile({ file: 'w1/lance.sh', name: 'lance.sh', kind: 'other', mediaType: 'text/x-sh', size: 10 });
    render(AskAttachments, { props: { ask: windowAsk({ kind: 'confirm', options: [], files: [script] }), files: [script] } });
    expect(screen.queryByTestId('ask-open')).toBeNull();
    expect(screen.queryByTestId('ask-save')).toBeNull();
    await userEvent.click(screen.getByTestId('ask-download'));
    await waitFor(() => expect(saved).toHaveLength(1));
    expect(saved[0]).toMatchObject({ download: 'lance.sh', type: 'application/octet-stream' });
    expect(backend.called('inbox_open_file')).toHaveLength(0);
    expect(backend.called('received_save')).toHaveLength(0);
  });
});

describe('the sign-in of an account, in the browser', () => {
  const CODEX =
    'Starting local login server on http://localhost:1455.\r\nhttps://auth.openai.com/oauth/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fauth%2Fcallback\r\n';

  it('opens the page in a tab at a click, and gives the line ssh -L of its return on localhost to copy', async () => {
    const backend = fakeBackend({});
    render(ServerSignIn, { props: { text: CODEX } });
    expect(screen.getByTestId('signin-tunnel').textContent).toContain('ssh -N -L 1455:127.0.0.1:1455 escouade@vps-1');
    expect(screen.getByText(/que le navigateur ne relaie pas/)).toBeTruthy();
    expect(opened).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole('button', { name: 'Ouvrir la page sur ce poste' }));
    expect(opened).toHaveBeenCalledWith(expect.stringMatching(/^https:\/\/auth\.openai\.com/), '_blank', 'noopener,noreferrer');
    // Nothing relayed, nothing asked of a desktop.
    expect(backend.called('server_relay')).toHaveLength(0);
    expect(backend.called('open_url')).toHaveLength(0);
  });

  it('says the code to paste when the harness gives one (no return on localhost)', () => {
    fakeBackend({});
    render(ServerSignIn, { props: { text: 'Visit https://claude.ai/oauth/authorize?code=true&client_id=x\r\n' } });
    expect(screen.queryByTestId('signin-tunnel')).toBeNull();
    expect(screen.getByText(/colle-le dans le terminal/)).toBeTruthy();
  });
});

describe('what the browser’s page does not do, said', () => {
  it('lists the voice, the ports with the line ssh -L, the sign-in’s return, the update and the Explorer', () => {
    render(BrowserMissing);
    const list = screen.getByTestId('browser-missing');
    for (const k of ['voice', 'ports', 'signin', 'update', 'reveal']) expect(list.querySelector(`[data-missing="${k}"]`)).toBeTruthy();
    expect(screen.getByTestId('browser-missing-line').textContent).toBe('ssh -N -L 5173:127.0.0.1:5173 escouade@vps-1');
    expect(list.textContent).toContain('escouade-server update');
  });

  it('shows the microphone off, saying the voice is not here, and refuses a path of this machine', async () => {
    fakeBackend({});
    render(MicButton, { props: { target: { id: 'x', insert: () => {} } as any } });
    const mic = screen.getByTestId('mic-browser');
    expect((mic as HTMLButtonElement).disabled).toBe(true);
    expect(mic.getAttribute('aria-label')).toContain('La voix ne se fait pas dans le navigateur');
    await expect(openPath('/home/escouade/projets')).rejects.toContain('rien à ouvrir sur ce poste');
  });
});

describe('the links and the ports of the server, in the browser', () => {
  it('opens a link of the web in a tab cut from the page, and never one of another kind', async () => {
    const backend = fakeBackend({});
    await openUrl('https://github.com/acme/api/pull/3');
    openOutside('mailto:equipe@example.org');
    openOutside('javascript:alert(1)');
    await waitFor(() => expect(opened).toHaveBeenCalledTimes(2));
    expect(opened.mock.calls.map((c) => c[2])).toEqual(['noopener,noreferrer', 'noopener,noreferrer']);
    expect(backend.called('open_url')).toHaveLength(0);
  });

  it('says the tunnel an address of the server’s loopback needs, the address not rewritten, opened at a gesture', async () => {
    const backend = fakeBackend({});
    render(BrowserTunnel);
    await openUrl('http://localhost:5173/');
    expect(opened).not.toHaveBeenCalled();
    expect(await screen.findByTestId('browser-tunnel-line')).toHaveProperty('textContent', 'ssh -N -L 5173:127.0.0.1:5173 escouade@vps-1');
    expect(screen.getByTestId('browser-tunnel').textContent).toContain('Ouvre un tunnel vers le port 5173 du serveur');
    await userEvent.click(screen.getByRole('button', { name: /Ouvrir localhost:5173/ }));
    expect(opened).toHaveBeenCalledWith('http://localhost:5173/', '_blank', 'noopener,noreferrer');
    expect(backend.called('server_relay')).toHaveLength(0);
  });
});

describe('« Nouveau projet » and the logo, in the browser', () => {
  it('browses the server’s folders by the served command, named by its machine', async () => {
    const backend = fakeBackend({
      fs_browse: () => ({
        path: '/home/escouade/projets',
        parent: '/home/escouade',
        home: '/home/escouade',
        repo: false,
        entries: [],
        more: 0,
      }),
    });
    render(ServerFolders, { props: { onpick: () => {} } });
    await screen.findByText('Aucun dossier ici.');
    expect(backend.called('fs_browse')).toHaveLength(1);
  });

  it('chooses the logo in the browser’s picker, reads it here and sends its bytes, never a path', async () => {
    const backend = fakeBackend({});
    const file = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], 'logo.png', { type: 'image/png' });
    const click = vi.spyOn(HTMLInputElement.prototype, 'click').mockImplementation(function (this: HTMLInputElement) {
      expect(this.type).toBe('file');
      expect(this.accept).toContain('.png');
      Object.defineProperty(this, 'files', { value: [file] });
      this.dispatchEvent(new Event('change'));
    });
    const picked = await pickLogo();
    expect(click).toHaveBeenCalledTimes(1);
    expect(picked?.path).toBe('logo.png');
    expect(picked?.url.startsWith('data:image/png;base64,')).toBe(true);
    await saveLogo('p1', picked!.path, picked!.url);
    expect(backend.called('read_logo')).toHaveLength(0);
    expect(backend.called('set_project_logo')).toHaveLength(0);
    const [sent] = backend.called('set_project_logo_bytes');
    expect(sent).toBeTruthy();
  });
});

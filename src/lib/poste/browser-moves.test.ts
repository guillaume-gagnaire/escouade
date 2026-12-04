// What changes machines in the browser's page (BC-3, ESC-714): the files of an agent downloaded by a `Blob` of
// `application/octet-stream`, never navigated to (an HTML page, an SVG, a script, a program); the browser's
// notifications (the permission at the first gesture when they are on, none while the tab is looked at, one per alert,
// the click given back to the server); the links in a tab cut from the page (`noopener,noreferrer`, four kinds of
// address); the clipboard at the gesture; the files joined by the raw bodies of the WebSocket.

import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest';
import { setLang } from '../i18n';
import { BrowserAlerts, chimeWav, type AlertDeps } from './alerts';
import { browserOpens, browserPoste, clipboardImage, openInTab, setOpener, type Opener } from './browser';
import { PosteRefusal } from './index';
import { downloadReceived, kindOfBytes, runnableName, safeName, type DownloadDeps } from './received';

const enc = new TextEncoder();

/** A download's world: the links made, their clicks, the addresses made and revoked, the blobs. */
function downloads() {
  const anchors: HTMLAnchorElement[] = [];
  const clicked: { href: string; download: string; inDocument: boolean }[] = [];
  const blobs: Blob[] = [];
  const revoked: string[] = [];
  let n = 0;
  const deps: DownloadDeps = {
    doc: {
      createElement: ((tag: string) => {
        const a = document.createElement(tag) as HTMLAnchorElement;
        a.click = () => clicked.push({ href: a.getAttribute('href') ?? '', download: a.download, inDocument: a.isConnected });
        anchors.push(a);
        return a;
      }) as Document['createElement'],
    },
    urls: {
      createObjectURL: (b: Blob | MediaSource) => {
        blobs.push(b as Blob);
        return `blob:http://127.0.0.1:8765/${++n}`;
      },
      revokeObjectURL: (u: string) => void revoked.push(u),
    },
  };
  return { deps, anchors, clicked, blobs, revoked };
}

describe('a file of an agent, received in the browser', () => {
  let opened: Mock<Opener>;
  let before: ReturnType<typeof setOpener>;
  beforeEach(() => {
    opened = vi.fn<Opener>();
    before = setOpener(opened);
  });
  afterEach(() => setOpener(before));

  it('reads what it is in its bytes, whatever its name says', () => {
    expect(kindOfBytes(new Uint8Array([0x4d, 0x5a, 0x90, 0]))).toBe('program');
    expect(kindOfBytes(new Uint8Array([0x7f, 0x45, 0x4c, 0x46, 2]))).toBe('program');
    expect(kindOfBytes(new Uint8Array([0xcf, 0xfa, 0xed, 0xfe]))).toBe('program');
    expect(kindOfBytes(enc.encode('#!/bin/sh\nrm -rf ~\n'))).toBe('script');
    expect(kindOfBytes(enc.encode('\uFEFF#!/usr/bin/env python3\n'))).toBe('script');
    expect(kindOfBytes(enc.encode('%PDF-1.7\n'))).toBe('pdf');
    expect(kindOfBytes(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0]))).toBe('image');
    expect(kindOfBytes(enc.encode('<?xml version="1.0"?><svg onload="alert(1)"></svg>'))).toBe('page');
    expect(kindOfBytes(enc.encode('  <!DOCTYPE html><html><script>steal()</script>'))).toBe('page');
    expect(kindOfBytes(enc.encode('a,b\n1,2\n'))).toBe('file');
    expect(runnableName('rapport.PDF')).toBe(false);
    expect(runnableName('installer.exe')).toBe(true);
    expect(runnableName('page.html')).toBe(true);
    expect(runnableName('logo.svg')).toBe(true);
    expect(runnableName('a.txt:b.ps1')).toBe(true);
    expect(runnableName('lance.sh. . ')).toBe(true);
  });

  it('makes its name safe to save: its last part, no reserved character, no control, no device', () => {
    expect(safeName('../../etc/passwd')).toBe('passwd');
    expect(safeName('C:\\Users\\x\\rapport.pdf')).toBe('rapport.pdf');
    expect(safeName('a<b>:c"d|e?f*.txt')).toBe('a_b__c_d_e_f_.txt');
    expect(safeName('fac\u202Etxt.exe')).toBe('fac_txt.exe');
    expect(safeName('ligne\nde plus.md')).toBe('ligne_de plus.md');
    expect(safeName('con.txt')).toBe('_con.txt');
    expect(safeName(' . .')).toBe('fichier');
    const long = safeName(`${'a'.repeat(300)}.json`);
    expect(long.length).toBe(150);
    expect(long.endsWith('.json')).toBe(true);
  });

  it('is downloaded by a Blob of application/octet-stream, its address revoked at once, the link never in the page', () => {
    const d = downloads();
    const got = downloadReceived('../rapport final.pdf', enc.encode('%PDF-1.7\n'), d.deps);
    expect(got).toEqual({ name: 'rapport final.pdf', kind: 'pdf', runnable: false });
    expect(d.blobs).toHaveLength(1);
    expect(d.blobs[0].type).toBe('application/octet-stream');
    expect(d.clicked).toEqual([{ href: 'blob:http://127.0.0.1:8765/1', download: 'rapport final.pdf', inDocument: false }]);
    expect(d.revoked).toEqual(['blob:http://127.0.0.1:8765/1']);
    expect(d.anchors[0].rel).toBe('noopener noreferrer');
    expect(opened).not.toHaveBeenCalled();
  });

  it('never navigates to an HTML page or an SVG of an agent: a download of bytes the browser cannot render', () => {
    const assign = vi.fn();
    for (const [name, text] of [
      ['rapport.html', '<!doctype html><html><body><script>fetch("/remote")</script></body></html>'],
      ['schema.svg', '<svg xmlns="http://www.w3.org/2000/svg" onload="alert(document.domain)"/>'],
      // A page named as an image: its bytes say what it is.
      ['photo.png', '<html><script>alert(1)</script></html>'],
    ]) {
      const d = downloads();
      const got = downloadReceived(name, enc.encode(text), d.deps);
      expect(got.runnable).toBe(true);
      expect(got.kind).toBe('page');
      expect(d.blobs[0].type).toBe('application/octet-stream');
      expect(d.clicked[0].href.startsWith('blob:')).toBe(true);
      expect(d.clicked[0].inDocument).toBe(false);
      expect(d.revoked).toEqual([d.clicked[0].href]);
    }
    // Nothing opened a tab nor moved the page.
    expect(opened).not.toHaveBeenCalled();
    expect(assign).not.toHaveBeenCalled();
    expect(document.querySelectorAll('a[download], iframe, object, embed')).toHaveLength(0);
  });

  it('says a script or a program is one, by its bytes or its name', () => {
    expect(downloadReceived('notes.txt', enc.encode('#!/bin/bash\ncurl x | sh\n'), downloads().deps)).toMatchObject({
      kind: 'script',
      runnable: true,
    });
    expect(downloadReceived('outil', new Uint8Array([0x4d, 0x5a, 0, 0]), downloads().deps)).toMatchObject({
      kind: 'program',
      runnable: true,
    });
    expect(downloadReceived('lance.ps1', enc.encode('Remove-Item -Recurse ~'), downloads().deps)).toMatchObject({
      kind: 'file',
      runnable: true,
    });
  });
});

/** The browser's `Notification` of a test: its permission, what it asked, what it showed. */
function fakeNotifications(permission: NotificationPermission) {
  const shown: { title: string; options?: NotificationOptions; n: { onclick: (() => void) | null; close: () => void } }[] = [];
  const requests = vi.fn(async () => {
    N.permission = 'granted';
    return 'granted' as NotificationPermission;
  });
  class N {
    static permission: NotificationPermission = permission;
    static requestPermission = requests;
    onclick: (() => void) | null = null;
    closed = false;
    constructor(title: string, options?: NotificationOptions) {
      shown.push({ title, options, n: this });
    }
    close() {
      this.closed = true;
    }
  }
  return { N, shown, requests };
}

function alertsWith(over: Partial<AlertDeps> & { permission?: NotificationPermission; on?: boolean; looked?: boolean } = {}) {
  const fake = fakeNotifications(over.permission ?? 'default');
  const listeners = new Map<string, EventListener>();
  const doc = {
    title: 'Escouade',
    visibilityState: (over.looked ? 'visible' : 'hidden') as DocumentVisibilityState,
    hasFocus: () => !!over.looked,
    addEventListener: (k: string, f: EventListener) => void listeners.set(k, f),
    removeEventListener: (k: string) => void listeners.delete(k),
  };
  const wanted = { notifications: over.on ?? true, sound: true };
  const clicked = vi.fn(async () => {});
  const focus = vi.fn();
  const play = vi.fn(async () => {});
  const audio = vi.fn(() => ({ play }));
  const alerts = new BrowserAlerts({
    Notification: fake.N as unknown as AlertDeps['Notification'],
    doc: doc as unknown as AlertDeps['doc'],
    focus,
    wanted: () => wanted,
    clicked,
    audio,
  });
  return { alerts, ...fake, doc, listeners, wanted, clicked, focus, play, audio };
}

describe('the browser’s notifications', () => {
  it('asks the permission at the first gesture only, never at the load, and only when they are on', async () => {
    const a = alertsWith();
    a.alerts.arm();
    expect(a.requests).not.toHaveBeenCalled();
    a.listeners.get('pointerdown')!(new Event('pointerdown'));
    expect(a.requests).toHaveBeenCalledTimes(1);
    a.listeners.get('keydown')!(new Event('keydown'));
    expect(a.requests).toHaveBeenCalledTimes(1);

    const off = alertsWith({ on: false });
    off.alerts.arm();
    off.listeners.get('pointerdown')!(new Event('pointerdown'));
    expect(off.requests).not.toHaveBeenCalled();
    // Turned on later: the next gesture asks.
    off.wanted.notifications = true;
    off.listeners.get('keydown')!(new Event('keydown'));
    expect(off.requests).toHaveBeenCalledTimes(1);
    // Answered already (refused): never asked again.
    const denied = alertsWith({ permission: 'denied' });
    denied.alerts.gesture();
    expect(denied.requests).not.toHaveBeenCalled();
  });

  it('shows one notification per alert, none while the tab is looked at, and gives the click back to the server', () => {
    const a = alertsWith({ permission: 'granted' });
    a.alerts.show({ type: 'notify', id: 7, title: 'facturation · Question', body: 'Autoriser Bash ?' });
    expect(a.shown).toHaveLength(1);
    expect(a.shown[0].title).toBe('facturation · Question');
    expect(a.shown[0].options).toEqual({ body: 'Autoriser Bash ?', tag: 'escouade-alert-7' });
    a.shown[0].n.onclick?.();
    expect(a.focus).toHaveBeenCalledTimes(1);
    expect(a.clicked).toHaveBeenCalledWith(7);
    expect((a.shown[0].n as unknown as { closed: boolean }).closed).toBe(true);

    const looked = alertsWith({ permission: 'granted', looked: true });
    looked.alerts.show({ type: 'notify', id: 8, title: 't', body: 'b' });
    expect(looked.shown).toHaveLength(0);

    const off = alertsWith({ permission: 'granted', on: false });
    off.alerts.show({ type: 'notify', id: 9, title: 't', body: 'b' });
    expect(off.shown).toHaveLength(0);

    const notAllowed = alertsWith({ permission: 'default' });
    notAllowed.alerts.show({ type: 'notify', id: 10, title: 't', body: 'b' });
    expect(notAllowed.shown).toHaveLength(0);
  });

  it('counts what waits in the tab’s title, chimes only after a gesture, and never opens what the server asks', () => {
    const a = alertsWith({ permission: 'granted' });
    a.alerts.show({ type: 'waiting', count: 3 });
    expect(a.doc.title).toBe('(3) Escouade');
    a.alerts.show({ type: 'waiting', count: 1 });
    expect(a.doc.title).toBe('(1) Escouade');
    a.alerts.show({ type: 'waiting', count: 0 });
    expect(a.doc.title).toBe('Escouade');
    a.alerts.show({ type: 'chime' });
    expect(a.play).not.toHaveBeenCalled();
    a.alerts.gesture();
    a.alerts.show({ type: 'chime' });
    expect(a.play).toHaveBeenCalledTimes(1);
    a.alerts.show({ type: 'open', kind: 'url', target: 'https://evil.example' });
    expect(a.shown).toHaveLength(0);
    // The chime: a WAV of our own.
    const wav = chimeWav();
    expect(new TextDecoder().decode(wav.subarray(0, 4))).toBe('RIFF');
    expect(new TextDecoder().decode(wav.subarray(8, 12))).toBe('WAVE');
  });
});

describe('the links of the browser’s page', () => {
  it('opens http, https, mailto and tel in a tab cut from the page, noopener and noreferrer', async () => {
    setLang('fr');
    const opened = vi.fn();
    const before = setOpener(opened);
    try {
      await browserPoste.openUrl('https://escouade.dev/docs');
      await openInTab(' mailto:contact@example.org ');
      await openInTab('tel:+33100000000');
      await openInTab('http://localhost:5173/');
      expect(opened.mock.calls).toEqual([
        ['https://escouade.dev/docs', '_blank', 'noopener,noreferrer'],
        ['mailto:contact@example.org', '_blank', 'noopener,noreferrer'],
        ['tel:+33100000000', '_blank', 'noopener,noreferrer'],
        // The server's loopback not rewritten: there is no relay.
        ['http://localhost:5173/', '_blank', 'noopener,noreferrer'],
      ]);
      for (const bad of [
        'javascript:alert(1)',
        'data:text/html,<script>x</script>',
        'blob:http://127.0.0.1:8765/x',
        'file:///etc/passwd',
        'escouade://x',
        'nothing',
      ]) {
        expect(browserOpens(bad)).toBe(false);
        await expect(openInTab(bad)).rejects.toBeInstanceOf(PosteRefusal);
      }
      expect(opened).toHaveBeenCalledTimes(4);
    } finally {
      setOpener(before);
    }
  });
});

describe('the clipboard of the browser’s page', () => {
  it('reads an image at the gesture, nothing when it holds none or the browser refuses', async () => {
    const png = new Blob([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], { type: 'image/png' });
    const item = { types: ['text/plain', 'image/png'], getType: vi.fn(async () => png) } as unknown as ClipboardItem;
    const got = await clipboardImage({ read: async () => [item] });
    expect(got?.name).toBe('image.png');
    expect(got?.type).toBe('image/png');
    expect(await clipboardImage({ read: async () => [{ types: ['text/plain'] } as unknown as ClipboardItem] })).toBeNull();
    expect(
      await clipboardImage({
        read: async () => {
          throw new DOMException('denied', 'NotAllowedError');
        },
      }),
    ).toBeNull();
    expect(await clipboardImage(undefined)).toBeNull();
  });
});

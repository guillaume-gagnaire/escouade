// A file joined in the page escouade-server serves (BC-3, ESC-714): the browser's `File` (its picker, a drop, a paste)
// copied to the server by the raw bodies of the page's WebSocket (`attach_open`, `attach_chunk` in binary frames,
// `attach_finish`), never by a path nor a route of HTTP; the clipboard read at the gesture of the paste.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Socket } from '../transport';

class FakeSocket implements Socket {
  binaryType = 'blob';
  onopen: (() => void) | null = null;
  onmessage: ((e: { data: unknown }) => void) | null = null;
  onclose: ((e: { code: number; reason: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  sent: (string | Uint8Array)[] = [];
  constructor(public url: string) {}
  send(data: string | ArrayBuffer | Uint8Array) {
    this.sent.push(typeof data === 'string' ? data : new Uint8Array(data as ArrayBuffer).slice());
  }
  close() {
    this.onclose?.({ code: 1000, reason: '' });
  }
  json(m: unknown) {
    this.onmessage?.({ data: JSON.stringify(m) });
  }
  calls(): Record<string, any>[] {
    return this.sent
      .filter((m): m is string => typeof m === 'string')
      .map((m) => JSON.parse(m))
      .filter((m) => m.t === 'call');
  }
  frames(): Uint8Array[] {
    return this.sent.filter((m): m is Uint8Array => typeof m !== 'string');
  }
}

async function servedModules() {
  vi.resetModules();
  document.head.querySelectorAll('meta[name="escouade-served"]').forEach((m) => m.remove());
  const mark = document.createElement('meta');
  mark.name = 'escouade-served';
  mark.content = 'escouade-server';
  document.head.append(mark);
  (await import('../i18n')).setLang('fr');
  const transport = await import('../transport');
  const { refuseDesk } = await import('./browser');
  const sockets: FakeSocket[] = [];
  const t = new transport.RemoteTransport(
    { url: 'ws://127.0.0.1:8765/remote', token: 'x', version: '2.3.0' },
    (url) => {
      const s = new FakeSocket(url);
      sockets.push(s);
      return s;
    },
    refuseDesk,
  );
  expect(transport.attachRemote(t)).toBe(true);
  return { transport, t, sockets };
}

describe('a file joined in the browser’s page', () => {
  let m: Awaited<ReturnType<typeof servedModules>>;
  beforeEach(async () => {
    m = await servedModules();
  });
  afterEach(() => {
    for (const s of m.sockets) s.onclose = null;
    m.t.close();
    document.head.querySelectorAll('meta[name="escouade-served"]').forEach((x) => x.remove());
  });

  it('goes by the raw bodies of the WebSocket, never by a path', async () => {
    const { copyToDisk } = await import('../attachments');
    const { fileOrigins } = await import('../file-origin');
    const { inBrowserPage, coreElsewhere } = await import('../connection.svelte');
    expect(inBrowserPage()).toBe(true);
    expect(coreElsewhere()).toBe(true);
    const file = new File([new Uint8Array([1, 2, 3, 4, 5])], 'données.bin');
    // Even in a browser of Windows, never the path of the file: always a copy, sent.
    expect(await fileOrigins([file], 'windows')).toEqual([null]);

    const copy = copyToDisk(file, 'draft');
    const ws = m.sockets[0];
    ws.onopen?.();
    ws.json({ t: 'welcome', session: 's1', desk: [] });
    const answered = new Set<number>();
    const answer = async () => {
      for (let i = 0; i < 200; i++) {
        for (const c of ws.calls()) {
          if (answered.has(c.id)) continue;
          answered.add(c.id);
          if (c.cmd === 'attach_open') ws.json({ t: 'reply', id: c.id, ok: 'h1' });
          else if (c.cmd === 'attach_chunk') ws.json({ t: 'reply', id: c.id, ok: null });
          else if (c.cmd === 'attach_finish') {
            ws.json({ t: 'reply', id: c.id, ok: { path: '/srv/escouade/attachments/draft/données.bin', name: 'données.bin', size: 5 } });
            return;
          }
        }
        await new Promise((r) => setTimeout(r, 2));
      }
    };
    await answer();
    await expect(copy).resolves.toMatchObject({ name: 'données.bin', size: 5 });
    const calls = ws.calls();
    expect(calls.map((c) => c.cmd)).toEqual(['attach_open', 'attach_chunk', 'attach_finish']);
    expect(calls[0].args).toEqual({ owner: 'draft', name: 'données.bin', size: 5 });
    // The bytes in a binary frame of the raw body, the handle in a header; no path given by the page.
    expect(calls[1]).toMatchObject({ body: 5, headers: { 'x-handle': 'h1' } });
    const [frame] = ws.frames();
    expect(frame[0]).toBe(5);
    expect(Number(new DataView(frame.buffer).getBigUint64(1))).toBe(calls[1].id);
    expect([...frame.subarray(9)]).toEqual([1, 2, 3, 4, 5]);
    expect(JSON.stringify(calls)).not.toMatch(/attach_origin|file_origin/);
  });

  it('reads the clipboard’s image at the gesture of a paste, from the browser and never from the server', async () => {
    const png = new Blob([new Uint8Array([0x89, 0x50])], { type: 'image/png' });
    const read = vi.fn(async () => [{ types: ['image/png'], getType: async () => png }]);
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { read } });
    try {
      const { clipboardImage } = await import('../attachments');
      const got = await clipboardImage();
      expect(read).toHaveBeenCalledTimes(1);
      expect(got?.type).toBe('image/png');
      // Nothing asked of the server's core (`clipboard_image`) nor of a desktop's.
      expect(m.sockets.flatMap((s) => s.calls())).toEqual([]);
    } finally {
      Reflect.deleteProperty(navigator, 'clipboard');
    }
  });
});

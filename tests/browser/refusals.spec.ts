// What the server refuses, seen from a browser (BC-1, docs/REMOTE.md « Le client navigateur, BC-1 »), in Chromium and
// Firefox: a page of another port of the loopback that opens the server's WebSocket is refused before any message (its
// Origin is not the page's); the browser turned off, no page: the browser's request of `/` gets no answer (nothing is
// read before tungstenite, BC-1), a WebSocket's request of `/` a 404, and the API is still there for its clients.

import net from 'node:net';
import { asidePage, browserDevice, expect, pair, test } from './harness';

// Firefox delays a WebSocket after a refused one to the same host and port (up to a minute): without it, the 21 of the
// test below reach the server in a few seconds, as in Chromium. Set for the whole file (Playwright forces a new worker
// for it); no test here needs the links' host of the configuration's launch options.
test.use({ launchOptions: { firefoxUserPrefs: { 'network.websocket.delay-failed-reconnects': false } } });

/** The status line the server answers to `request`, sent raw to its port (empty when it answers nothing). */
function rawAnswer(port: number, request: string): Promise<string> {
  return new Promise((resolve) => {
    const socket = net.connect({ host: '127.0.0.1', port }, () => socket.write(request));
    let got = '';
    socket.on('data', (d) => (got += d.toString('latin1')));
    const status = () => resolve(got.split('\r\n')[0] ?? '');
    socket.on('close', status);
    socket.on('error', status);
    socket.setTimeout(10_000, () => socket.destroy());
  });
}

test('a page of another port opening the server’s WebSocket is refused', async ({ page, space }) => {
  // The other page: it opens the WebSocket of the server's page, as a script of any site of the loopback could.
  const aside = await asidePage(`<!doctype html><title>Autre port</title><script>
    window.result = new Promise((done) => {
      const ws = new WebSocket(${JSON.stringify(`ws://127.0.0.1:${new URL(space.url).port}/remote`)});
      const said = [];
      ws.onopen = () => { said.push('open'); ws.send(JSON.stringify({ t: 'pair', code: 'ABCD-EFGH', name: 'intrus' })); };
      ws.onmessage = (e) => said.push('message:' + e.data);
      ws.onerror = () => said.push('error');
      ws.onclose = (e) => { said.push('close'); done(said); };
    });
  </script>`);
  try {
    await page.goto(aside.url);
    const said: string[] = await page.evaluate(() => (window as unknown as { result: Promise<string[]> }).result);
    expect(said).not.toContain('open');
    expect(said.some((s) => s.startsWith('message:'))).toBe(false);
    expect(said).toContain('close');
    // The same socket from the server's own page opens (the refusal is of the origin, not of the socket).
    await page.goto(space.url);
    const own = await page.evaluate(
      (url) =>
        new Promise<string>((done) => {
          const ws = new WebSocket(url);
          ws.onopen = () => {
            ws.close();
            done('open');
          };
          ws.onclose = () => done('closed');
        }),
      `ws://127.0.0.1:${new URL(space.url).port}/remote`,
    );
    expect(own).toBe('open');
  } finally {
    await aside.close();
  }
});

// BC9-04 (ESC-74): through the forward (a tunnel's one source), a page of another port that opens 21 WebSockets of the
// server, each refused for its Origin, and as many requests of the page, once shut the pairing of the true page for the
// minute (« Trop d'essais faux depuis cette adresse »). A refusal of Origin guesses no secret: the pairing passes.
test.describe('the refusals of a page of another port', () => {
  test('21 WebSockets of a page of another port never shut the pairing of the page', async ({ page, space }) => {
    const port = new URL(space.url).port;
    const aside = await asidePage(`<!doctype html><title>Autre port</title><script>
      window.result = (async () => {
        const said = [];
        for (let i = 0; i < 21; i++) {
          said.push(await new Promise((done) => {
            const ws = new WebSocket(${JSON.stringify(`ws://127.0.0.1:${port}/remote`)});
            ws.onopen = () => { ws.close(); done('open'); };
            ws.onclose = () => done('refused');
          }));
          // A request of the page from this origin too: refused for its Origin.
          said.push(await fetch(${JSON.stringify(`http://127.0.0.1:${port}/`)}).then(() => 'answered', () => 'refused'));
        }
        return said;
      })();
    </script>`);
    try {
      await page.goto(aside.url);
      const said: string[] = await page.evaluate(() => (window as unknown as { result: Promise<string[]> }).result);
      expect(said).toHaveLength(42);
      expect(said.every((s) => s === 'refused')).toBe(true);
      // The true page pairs, in the same minute and from the same source (the forward).
      await pair(page, space);
      expect(browserDevice(space).name).toBe('Navigateur de test');
    } finally {
      await aside.close();
    }
  });
});

test.describe('the browser turned off', () => {
  test.use({ spaceOptions: { browser: false } });

  test('no page: `/` gets no answer in the browser, a WebSocket’s request of it a 404', async ({ page, space }) => {
    // The browser's navigation: no answer at all, no page, nothing run.
    const failed = await page.goto(space.url).then(
      (r) => `status ${r?.status()}`,
      (e: Error) => e.message,
    );
    expect(failed).toMatch(/ERR_EMPTY_RESPONSE|NS_ERROR_NET_RESET|NS_ERROR_NET_INTERRUPT|NS_ERROR_CONNECTION_REFUSED/);
    // The browser's own error page: nothing of Escouade's (its mark, its pairing).
    expect(await page.locator('meta[name="escouade-served"]').count()).toBe(0);
    await expect(page.getByTestId('browser-pairing')).toHaveCount(0);
    const port = Number(new URL(space.url).port);
    // A WebSocket's request of `/`: 404 (the API is at /remote alone); of /remote from the page's Origin: refused (403).
    const upgrade = (path: string, origin?: string) =>
      rawAnswer(
        port,
        [
          `GET ${path} HTTP/1.1`,
          `Host: 127.0.0.1:${port}`,
          'Upgrade: websocket',
          'Connection: Upgrade',
          'Sec-WebSocket-Version: 13',
          'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==',
          ...(origin ? [`Origin: ${origin}`] : []),
          '',
          '',
        ].join('\r\n'),
      );
    expect(await upgrade('/')).toBe('HTTP/1.1 404 Not Found');
    expect(await upgrade('/remote', space.origin)).toBe('HTTP/1.1 403 Forbidden');
    // Its clients still speak to it (the test's own, by its token).
    expect(await space.call('space_glance', { counts: false })).toHaveProperty('agents');
  });
});

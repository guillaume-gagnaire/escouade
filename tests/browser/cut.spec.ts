// The page's WebSocket cut while a terminal writes (BC-2's resume, docs/REMOTE.md « La fondation 2b »), in Chromium and
// Firefox: the local forward that stands for `ssh -L` closed with its connections, the band says the connection is lost,
// then back on the same port, the page proves itself again and the terminal goes on from where it was: no line missing,
// none twice.

import { expect, pair, test } from './harness';

/** The lines the terminal is to print, one every few milliseconds. */
const N = 400;
const line = (i: number) => `L${String(i).padStart(4, '0')}.`;
const WINDOWS = process.platform === 'win32';

test('a cut while a terminal writes: the band, then the rest of the terminal with no line missing or twice', async ({ page, space }) => {
  await space.project('demo-api');
  await pair(page, space);
  await page.getByRole('button', { name: 'Nouveau terminal' }).click();
  await page
    .getByRole('menuitem', { name: WINDOWS ? /PowerShell/ : /bash/i })
    .first()
    .click();
  const term = page.locator('.xterm').first();
  await expect(term).toBeVisible();
  /** What the terminals show, as their user reads them. */
  const shown = () =>
    page.evaluate(() => {
      const terms = (window as unknown as { __escouadeTerminals?: () => { text: string }[] }).__escouadeTerminals?.() ?? [];
      return terms.map((t) => t.text).join('\n');
    });
  // The shell's prompt first.
  await expect.poll(async () => (await shown()).trim().length, { timeout: 30_000 }).toBeGreaterThan(0);
  await term.click();
  await page.keyboard.type(
    WINDOWS
      ? `1..${N} | % { 'L{0:d4}.' -f $_; Start-Sleep -Milliseconds 12 }`
      : `for i in $(seq 1 ${N}); do printf 'L%04d.\\n' $i; sleep 0.012; done`,
  );
  await page.keyboard.press('Enter');
  await expect.poll(shown, { timeout: 30_000 }).toContain(line(40));

  // The tunnel falls: the band says the connection is lost.
  space.cut();
  const band = page.getByTestId('connection-band');
  await expect(band).toHaveText('Connexion au cœur perdue · nouvel essai…');
  await page.waitForTimeout(1500);
  // Back on the same port: a new challenge signed, the band gone, the terminal to its last line.
  await space.restore();
  await expect(band).toBeHidden({ timeout: 30_000 });
  await expect.poll(shown, { timeout: 60_000 }).toContain(line(N));
  const text = await shown();
  let at = -1;
  for (let i = 1; i <= N; i++) {
    const l = line(i);
    const first = text.indexOf(l);
    expect(first, `${l} shown`).toBeGreaterThan(at);
    expect(text.indexOf(l, first + 1), `${l} shown once`).toBe(-1);
    at = first;
  }
  expect(text).not.toContain('perdus pendant la coupure');
  // The page speaks to the server again: a command typed in the terminal runs there.
  await term.click();
  await page.keyboard.type(WINDOWS ? `'apres' + '-la-coupure'` : `echo apres-la-''coupure`);
  await page.keyboard.press('Enter');
  await expect.poll(shown, { timeout: 20_000 }).toContain('apres-la-coupure');
});

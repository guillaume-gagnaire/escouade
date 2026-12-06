// ESC-81: on 2026-12-06 at 3:04 escouade.exe fell, the machine out of memory, and nothing went on before the user started it
// again at 10:17. Now the start after a brutal stop finds the marker `running.json` the run left, and each agent the stop cut
// goes on by itself on its session with a message that says so; a notice says it until it is closed. Here the app is killed
// for good (`taskkill /F`, `app.crash()`) during a turn of the fake claude, of a free agent, then of the Overseer.
import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, send, test } from './fixture';

/** What the fake CLI read on its stdin since the test began: each message of the user, its text. */
function stdinTexts(data: string): string[] {
  const file = path.join(path.dirname(data), 'fake-claude.stdin.jsonl');
  if (!fs.existsSync(file)) return [];
  return fs
    .readFileSync(file, 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((l) => JSON.parse(l).message?.content)
    .map((c) => (typeof c === 'string' ? c : (c ?? []).map((b: { text?: string }) => b.text ?? '').join(' ')));
}

const SAID = /^Escouade s’est arrêtée brutalement à \d\d:\d\d pendant ton travail\./;

/** The launches of the agents' sessions, not the one-shot questions on the side (`-p`: the title of an agent). */
function sessions(app: { launches: () => { argv: string[]; pid: number }[] }) {
  return app.launches().filter((l) => l.argv.includes('--input-format') && !l.argv.includes('--no-session-persistence'));
}

async function band(page: Page) {
  const b = page.getByTestId('crash-band');
  await expect(b).toBeVisible({ timeout: 60_000 });
  await expect(b).toContainText(/Escouade s’est arrêtée brutalement le .+ à \d\d:\d\d/);
  return b;
}

test('a free agent killed in its turn by taskkill /F goes on by itself on its session, told so, and the notice stays until closed', async ({
  app,
}) => {
  test.setTimeout(240_000);
  let page = app.page;
  await addProject(page, app.repo);
  await send(page, 'slow 600s');
  await expect(page.locator('main.conv .working')).toBeVisible();
  // Read by the CLI, so its session is kept: killed before (the CI's Windows, the bêta 10's, 2026-12-06), it has none to
  // resume, as Claude Code has none before its first message, and the agent starts again on a new one.
  await expect.poll(() => stdinTexts(app.data).some((t) => t.includes('slow 600s')), { timeout: 60_000 }).toBe(true);
  const before = sessions(app).length;
  const session = sessions(app).at(-1)!;
  // The marker of the run is there, with the turn under way.
  await expect
    .poll(() => {
      const f = path.join(app.data, 'running.json');
      return fs.existsSync(f) ? Object.values(JSON.parse(fs.readFileSync(f, 'utf8')).work ?? {}).some((w: any) => w.turn) : false;
    })
    .toBe(true);

  page = await app.crash();

  const b = await band(page);
  const row = b.getByTestId('crash-agent');
  await expect(row).toHaveCount(1);
  await expect(row).toHaveAttribute('data-state', 'resumed', { timeout: 60_000 });
  await expect(row).toContainText('repris');
  // Started again on its session, with the message of the resume.
  await expect.poll(() => sessions(app).length, { timeout: 60_000 }).toBeGreaterThan(before);
  const again = sessions(app).at(-1)!;
  expect(again.argv).toContain(`--resume=sess-${session.pid}`);
  await expect.poll(() => stdinTexts(app.data).filter((t) => SAID.test(t)), { timeout: 60_000 }).toHaveLength(1);
  const said = stdinTexts(app.data).find((t) => SAID.test(t))!;
  expect(said).toContain('Relis où en est ton travail (git status, ce que tu attendais), puis reprends là où tu en étais.');
  await expect(page.locator('main.conv').getByText(SAID).first()).toBeVisible();
  // The log says the stop found and the resume.
  const log = fs.readFileSync(path.join(app.data, 'app.log'), 'utf8');
  expect(log).toContain('the run before stopped brutally');
  expect(log).toMatch(/brutal stop: agent .+ resumed/);

  // At both sizes of the design, in both themes: within the window, nothing cut; the captures kept with the test.
  for (const width of [1440, 1024])
    for (const theme of ['light', 'dark'] as const) {
      await page.setViewportSize({ width, height: 900 });
      await page.evaluate((t) => {
        document.documentElement.dataset.theme = t;
        document.documentElement.style.colorScheme = t;
      }, theme);
      const box = (await b.boundingBox())!;
      expect(box.x + box.width).toBeLessThanOrEqual(width);
      expect(await b.evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
      await b.screenshot({ path: test.info().outputPath(`crash-band-${width}-${theme}.png`) });
    }

  // The notice stays across a clean restart, until it is closed; then it is gone for good, and nothing is resumed twice.
  page = await app.restart();
  await expect(page.getByTestId('crash-band')).toBeVisible({ timeout: 60_000 });
  await page.getByTestId('crash-close').click();
  await expect(page.getByTestId('crash-band')).toHaveCount(0);
  page = await app.restart();
  await expect(page.locator('main.conv')).toBeVisible();
  await expect(page.getByTestId('crash-band')).toHaveCount(0);
  expect(stdinTexts(app.data).filter((t) => SAID.test(t))).toHaveLength(1);
});

test.describe('the Overseer', () => {
  test.use({
    appEnv: { ESCOUADE_OVERSEER_HOLD_MS: '200', ESCOUADE_OVERSEER_GROUP_MS: '300' },
    preStart: { run: () => ({ overseer: { enabled: true }, mcpEnabled: true }) },
  });

  test('killed by taskkill /F in its turn, it goes on by itself on its session, told so', async ({ app }) => {
    test.setTimeout(240_000);
    let page = app.page;
    await addProject(page, app.repo, { firstAgent: false });
    const panel = page.locator('[data-overseer-panel]');
    // Its button, once the window answers (a start on a loaded machine may let a first click go).
    await expect(async () => {
      if (!(await panel.isVisible())) await page.locator('[data-overseer-button]').click();
      await expect(panel).toBeVisible({ timeout: 3_000 });
    }).toPass({ timeout: 60_000 });
    const field = panel.getByRole('textbox', { name: 'Demande à l’Overseer…' });
    await field.fill('Regarde le Kanban [lent:600]');
    await field.press('Enter');
    await expect.poll(() => stdinTexts(app.data).some((t) => t.includes('[lent:600]')), { timeout: 60_000 }).toBe(true);
    const before = sessions(app).length;
    const session = sessions(app).at(-1)!;

    page = await app.crash();

    const b = await band(page);
    const row = b.getByTestId('crash-agent');
    await expect(row).toHaveCount(1);
    await expect(row).toContainText('Overseer');
    await expect(row).toHaveAttribute('data-state', 'resumed', { timeout: 60_000 });
    await expect.poll(() => sessions(app).length, { timeout: 60_000 }).toBeGreaterThan(before);
    const again = sessions(app).at(-1)!;
    expect(again.argv).toContain(`--resume=sess-${session.pid}`);
    await expect.poll(() => stdinTexts(app.data).filter((t) => SAID.test(t)), { timeout: 60_000 }).toHaveLength(1);
    // Its name opens its screen.
    await row.getByRole('button', { name: 'Overseer' }).click();
    await expect(page.locator('[data-overseer-panel]')).toBeVisible();
  });
});

// ESC-898, OshOEz's capture: Claude Code (2.1.341) flags an error on a turn whose text is the agent's final reply, when
// actions did not run for want of a check, a subagent still at work. The turn is finished; those actions are told in amber
// with « Reprendre ». A real error stays a red card, and the band says the agent stopped only when its process did. Also at
// 1024 × 728 (ESCOUADE_E2E_VIEWPORT). The captures go to ESCOUADE_E2E_SHOTS when it is set.

import fs from 'node:fs';
import path from 'node:path';
import { addProject, expect, send, test, type App } from './fixture';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const FAILED = "Le tour s'est terminé en erreur";

async function shot(app: App, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  await app.page.screenshot({ path: path.join(SHOTS, `${name}.png`) });
}

/** What app.log says of the ends of turns flagged an error. */
const flagged = (app: App) =>
  fs
    .readFileSync(path.join(app.root, 'data', 'app.log'), 'utf8')
    .split('\n')
    .filter((l) => l.includes('turn flagged an error'));

test('a reply flagged an error is a finished turn, what did not run told in amber and resumed in a click', async ({ app }) => {
  const { page } = app;
  await addProject(page, app.repo);

  // No cause beside it: nothing but the end of any turn.
  await send(page, 'sous-agent long [fin-en-erreur]');
  await expect(page.getByText('Sous-agent lancé.')).toBeVisible();
  await expect.poll(() => flagged(app).length).toBe(1);
  await expect(page.getByText(FAILED)).toHaveCount(0);
  await expect(page.locator('.banner.err')).toHaveCount(0);
  await expect(page.getByTestId('turn-unchecked')).toHaveCount(0);
  await expect(page.getByText('Tâche terminée')).toBeVisible();

  // An action auto mode gave no verdict on, then one nobody could approve.
  await send(page, 'sous-agent long [fin-non-verifiee]');
  const card = page.getByTestId('turn-unchecked');
  await expect(card).toContainText('Le mode Auto n’a pas pu vérifier 1 action : elle n’a pas tourné.');
  await expect(card).toContainText('Bash');
  await expect(card).not.toContainText('git push');
  await expect(page.getByText(FAILED)).toHaveCount(0);
  await expect(page.locator('.banner.err')).toHaveCount(0);
  const resume = card.getByRole('button', { name: 'Reprendre' });
  await expect(resume).toBeInViewport();
  await shot(app, 'unchecked');
  // Nothing of the card goes past its edge.
  expect(await card.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);

  await resume.click();
  await expect(page.getByText(/^Des actions de ton dernier tour n’ont pas pu être vérifiées/)).toBeVisible();
  await expect(resume).toHaveCount(0);
  await expect(card).toHaveCount(1);

  const log = flagged(app);
  expect(log).toHaveLength(2);
  expect(log[1]).toContain('subtype=success');
  expect(log[1]).toContain('permission_denials=1 auto_mode_unchecked=1');
  expect(log.join('\n')).not.toMatch(/Sous-agent lancé|git push|fin-non-verifiee/);
});

test('a real error keeps its red card; the band says the agent stopped only once its process did', async ({ app }) => {
  const { page } = app;
  await addProject(page, app.repo);
  await send(page, 'faits-workflow-erreur: []');
  await expect(page.getByText(FAILED)).toBeVisible();
  await expect(page.locator('.card.error .err')).toHaveText('Erreur simulée');
  const band = page.locator('.banner.err');
  await expect(band).toHaveText('Le dernier tour s’est terminé en erreur. Envoie un message pour faire repartir Claude.');
  await shot(app, 'failed-alive');

  await send(page, 'crash');
  await expect(band).toHaveText("L'agent s'est arrêté. Envoie un message pour relancer Claude sur la même session.");
  await shot(app, 'stopped');
});

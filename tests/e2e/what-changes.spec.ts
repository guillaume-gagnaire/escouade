import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, send, test } from './fixture';

// « Ce qui change » (ESC-846, Docs B2, design/docs-etude-2-3 direction B), with the fake `claude`: a ticket whose agent
// writes the page of the spec it changes ([page-spec]) goes to « À tester »; another agent leaves in « À toi » a choice
// that settles it ([decision DEM-1], `decision: true`), which the user answers. Where the ticket is approved, in the
// box's screen, « Ce qui change » shows why (the agent's report, its criteria), the answer that settled it (question,
// option, day) and the page of the spec, which opens its diff; then « Valider » merges it, the page with it.

test.use({ preStart: { run: () => ({ mcpEnabled: true, agentsAnswer: 'all' }) } });

async function invoke<T>(page: Page, cmd: string, args: Record<string, unknown> = {}) {
  return page.evaluate(
    ([c, a]) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a: unknown): Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
        c as string,
        a,
      ),
    [cmd, args] as const,
  ) as Promise<T>;
}

/** The captures of the screen as it is, dark then light, named by `name` and the window's width. */
async function shoot(page: Page, name: string) {
  const dir = process.env.ESCOUADE_E2E_SHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  const width = page.viewportSize()?.width ?? (await page.evaluate(() => innerWidth));
  const size = width < 1100 ? '-1024' : '';
  for (const theme of ['dark', 'light'] as const) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(150);
    await page.screenshot({ path: path.join(dir, `${name}${theme === 'light' ? '-clair' : ''}${size}.png`) });
  }
  await page.evaluate(() => (document.documentElement.dataset.theme = 'dark'));
}

test('the validation shows what changes: why, the answer that settled it, the page of the spec and its diff', async ({ app }) => {
  test.slow();
  const { page } = app;
  await addProject(page, app.repo, { firstAgent: false });
  const tile = page.getByTestId('inbox-tile');
  await expect(tile).toBeVisible();

  // A ticket that changes how the product behaves: its agent writes the page of the spec, then waits « À tester ».
  await page.getByRole('button', { name: /^Kanban/ }).click();
  await page.getByRole('button', { name: 'Nouveau ticket' }).click();
  await page.getByRole('textbox', { name: 'Titre du ticket' }).fill('Appeler un agent depuis la voiture [page-spec]');
  await page.getByRole('button', { name: 'Ajouter', exact: true }).click();
  const review = page.getByRole('region', { name: 'À tester' });
  await expect(review.getByText('DEM-1', { exact: true })).toBeVisible({ timeout: 60_000 });

  // Another agent leaves the choice that settles it; the user answers it in the box.
  await page.getByRole('button', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Nouvel agent', exact: true }).first().click();
  await expect(page.getByRole('heading', { name: 'agent-2', level: 1 })).toBeVisible();
  await send(page, '[decision DEM-1]');
  await expect(page.getByText(/Demande a-1 déposée/)).toBeVisible({ timeout: 30_000 });
  await tile.click();
  const queue = page.getByTestId('inbox-queue');
  await queue.getByTestId('inbox-row').filter({ hasText: 'Comment appeler un agent depuis la voiture ?' }).click();
  const askPane = page.getByTestId('ask-pane');
  await expect(askPane.getByTestId('ask-choose')).toContainText('Choisir B');
  await askPane.getByTestId('ask-choose').click();
  await expect
    .poll(async () => (await invoke<{ state: string }>(page, 'inbox_get', { id: 'a-1' })).state, { timeout: 40_000 })
    .toBe('read');

  // Where it is approved: from its card on the Kanban, « Ce qui change » opens the box on the ticket's view.
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: /^Kanban/ }).click();
  await review.getByTestId('card-changes').click();
  const ticket = queue.locator('[data-testid="ivw-row"][data-source="ticketReview"]');
  await expect(ticket).toContainText('Appeler un agent depuis la voiture');
  await expect(ticket).toHaveAttribute('aria-current', /true|page/);
  const pane = page.getByTestId('ivw-pane');
  const changes = pane.getByRole('region', { name: 'Ce qui change' });
  await expect(changes).toBeVisible();
  // Why: the answer that settled it, its question, the option chosen and the day…
  const choice = changes.getByTestId('wc-choice');
  await expect(choice).toContainText('Ton choix · « À toi » a-1 ·');
  await expect(choice).toContainText('Comment appeler un agent depuis la voiture ?');
  await expect(choice).toContainText('Comme des contacts qu’on appelle');
  // …what its agent says it did, and its criteria.
  await expect(changes.getByTestId('wc-agent')).toContainText('Fichier dem-1.txt écrit');
  await expect(changes.getByRole('img', { name: 'atteint' }).first()).toBeVisible();
  // The page of the spec its work changes, not committed yet, read in its diff.
  const pageButton = changes.getByRole('button', { name: 'Ouvrir le diff de a-distance/en-voiture.md' });
  await expect(pageButton).toBeVisible({ timeout: 20_000 });
  await expect(pageButton).toContainText('+4');
  await expect(pageButton).toContainText('La liste, comme des contacts');
  await pageButton.scrollIntoViewIfNeeded();
  await shoot(page, 'ce-qui-change');

  // By the keyboard: the page's diff opens on it, and closes with Échap.
  await pageButton.focus();
  await page.keyboard.press('Enter');
  const diff = page.getByRole('dialog', { name: 'La spec dans DEM-1' });
  await expect(diff).toBeVisible();
  await expect(diff).toContainText('.escouade/spec/a-distance/en-voiture.md');
  await expect(diff).toContainText('Un agent qu’on vient d’appeler ne quitte pas la liste.');
  await shoot(page, 'ce-qui-change-diff');
  await page.keyboard.press('Escape');
  await expect(diff).toBeHidden();

  // The section stays whole in the pane, at either size.
  const outside = await page.evaluate(
    () =>
      [...document.querySelectorAll('[data-testid="what-changes"] *')]
        .map((e) => e.getBoundingClientRect())
        .filter((r) => r.width && (r.right > innerWidth + 1 || r.left < -1)).length,
  );
  expect(outside).toBe(0);

  // Approved: merged, the page of the spec with the code.
  await pane.getByRole('button', { name: 'Valider' }).click();
  await expect(ticket).toHaveCount(0, { timeout: 60_000 });
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: /^Kanban/ }).click();
  await expect(page.getByRole('region', { name: 'Terminé' }).getByText('Mergé dans main · squash')).toBeVisible({ timeout: 60_000 });
  expect(fs.readFileSync(path.join(app.repo, '.escouade', 'spec', 'a-distance', 'en-voiture.md'), 'utf8')).toContain('comme des contacts');
});

import { addProject, closeSettings, expect, openSettingsPage, send, test } from './fixture';

// « Garder le cache chaud » (ESC-981, ESC-982, docs/AUTOWARM.md): the plugin Claude Code of the workspace declares it
// (`caps.warm`), so its card in Réglages › Comptes et harness has its three settings, off by default, kept across a
// restart, and no other harness's card has them; an agent of Claude Code has « Ne pas garder chaud » in its menu once
// it is on for Claude Code, which it keeps too. No warm-up runs here: it is off, and the calendar waits
// 50 minutes after a turn (its rules and its launches are tested in the core, on the fake `claude`).

test('the settings of « Garder le cache chaud » are in the card of Claude Code, and an agent can be left out', async ({ app }) => {
  const { page } = app;
  await addProject(page, app.repo);
  await send(page, 'Bonjour');
  await expect(page.getByText('Bonjour, tu as dit : Bonjour')).toBeVisible();

  // Off: nothing to leave out in an agent's menu.
  await page.locator('aside.side .agent').first().click({ button: 'right' });
  await expect(page.getByRole('menuitem').first()).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Ne pas garder chaud' })).toHaveCount(0);
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const dialog = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(dialog, 'Comptes et harness');
  const card = dialog.getByRole('region', { name: 'Claude Code', exact: true });
  await expect(dialog.getByRole('region', { name: 'Garder le cache chaud' })).toHaveCount(1);
  const group = card.getByRole('region', { name: 'Garder le cache chaud' });
  await expect(group).toContainText('Escouade relit son contexte un peu avant que son cache n’expire');
  const on = group.getByRole('switch', { name: 'Garder le cache chaud' });
  await expect(on).toHaveAttribute('aria-checked', 'false');
  const hours = group.getByLabel('Pendant au plus');
  const quota = group.getByLabel('Jusqu’à ce que le quota atteigne');
  await expect(hours).toHaveValue('4');
  await expect(quota).toHaveValue('80');
  await on.click();
  await expect(on).toHaveAttribute('aria-checked', 'true');
  await hours.selectOption('6');
  await expect(hours).toHaveValue('6');
  await closeSettings(dialog);

  // « Ne pas garder chaud » in the menu of its card, then back.
  const side = page.locator('aside.side');
  const agent = side.locator('.agent').first();
  await agent.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Ne pas garder chaud' }).click();
  await agent.click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Garder chaud comme les réglages le disent' })).toBeVisible();
  await page.keyboard.press('Escape');

  // Restarted: the settings and the agent's choice are kept.
  const page2 = await app.restart();
  await page2.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const again = page2.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(again, 'Comptes et harness');
  const group2 = again.getByRole('region', { name: 'Claude Code', exact: true }).getByRole('region', { name: 'Garder le cache chaud' });
  await expect(group2.getByRole('switch', { name: 'Garder le cache chaud' })).toHaveAttribute('aria-checked', 'true');
  await expect(group2.getByLabel('Pendant au plus')).toHaveValue('6');
  await closeSettings(again);
  await page2.locator('aside.side .agent').first().click({ button: 'right' });
  await expect(page2.getByRole('menuitem', { name: 'Garder chaud comme les réglages le disent' })).toBeVisible();
});

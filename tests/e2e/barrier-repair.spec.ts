// WB-5 (ESC-713): « Réparer la barrière », under « Ses fichiers » of a private project, on Windows only. The e2e build
// has no barrier (ESCOUADE_DATA_DIR, docs/WINDOWS-ISOLATION.md § 5.7): its register is empty, so the repair goes through
// no folder and says so; the folders it walks for real are the Rust tests' (fencerun_retire_tests).

import { addProject, closeSettings, expect, openSettingsPage, test } from './fixture';

test.describe('« Réparer la barrière »', () => {
  test.skip(process.platform !== 'win32', 'the barrier of a private project is Windows’s');

  test('is offered for a private project and says what it repaired', async ({ app }) => {
    const { page } = app;
    await addProject(page, app.repo, { firstAgent: false });
    let dialog = await openSettingsPage(page, 'Confidentialité');
    // Not private yet: nothing to repair.
    await expect(dialog.getByTestId('repair-barrier')).toHaveCount(0);
    await dialog.getByRole('switch', { name: 'Projet privé' }).click();
    await closeSettings(dialog);

    dialog = await openSettingsPage(page, 'Confidentialité');
    const button = dialog.getByTestId('repair-barrier');
    await button.scrollIntoViewIfNeeded();
    await expect(button).toHaveText('Réparer la barrière');
    await expect(dialog.getByText(/^Un fichier déplacé dans un dossier refusé depuis le même disque/)).toBeVisible();
    // Inside the window at every size the CI takes (1028 × 779 included).
    const box = (await button.boundingBox())!;
    const width = await page.evaluate(() => window.innerWidth);
    expect(box.x + box.width).toBeLessThanOrEqual(width);
    await button.click();
    await expect(dialog.getByTestId('repair-done')).toHaveText('0 dossiers refusés repris, 0 fichiers et dossiers parcourus.');
    await expect(button).toBeEnabled();
    await closeSettings(dialog);
  });
});

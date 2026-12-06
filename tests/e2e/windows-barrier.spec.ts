// WB-6 (ESC-716): under native Windows, « Projet privé » says what the system's barrier does. Switched on, the line of W8
// is said once with the end of the pose; « Ses fichiers » says « Barrière » for Claude Code because the core says it
// holds for the project (never inferred by the window), with what stays a guard; an agent on the Principal (the user's own
// harness folder, never labeled « bas ») is not started, and its conversation says why with the gesture, which opens
// « Projet privé ». The barrier is asked of this debug build (`ESCOUADE_E2E_BARRIER=1`); it poses its rules on the test's
// own folders alone.

import { addProject, closeSettings, expect, openSettingsPage, send, test } from './fixture';

const W8 =
  'Sous Windows, Escouade pose sur les dossiers des projets une règle de refus pour les agents des autres projets, et une étiquette d’intégrité basse là où ses agents écrivent.';
const BEHIND =
  'Sous Windows, il tourne derrière la barrière du système, avec tout ce qu’il lance : Windows refuse ces chemins à toutes ses commandes, et il n’écrit que dans le dossier de l’agent, son dossier temporaire et le dossier de son compte.';

test.describe('the Windows barrier of « Projet privé »', () => {
  test.skip(process.platform !== 'win32', 'the barrier is Windows’s');
  test.use({ appEnv: { ESCOUADE_E2E_BARRIER: '1' } });

  test('« Ses fichiers » says « Barrière » once the core says it holds, and a refused launch says why with its gesture', async ({
    app,
  }) => {
    const { page } = app;
    await addProject(page, app.repo);

    // Switched on: the line of W8, said once, without a consent of its own; then the end of the pose.
    let dialog = await openSettingsPage(page, 'Confidentialité');
    await dialog.getByRole('switch', { name: 'Projet privé' }).click();
    const said = dialog.getByTestId('barrier-on');
    await expect(said).toContainText(W8);
    await expect(said.getByRole('button')).toHaveCount(0);
    await expect(said).toContainText('Règle posée.', { timeout: 60_000 });

    // « Ses fichiers »: Claude Code behind the barrier, with what stays a guard; what it leaves open said under it.
    const files = dialog.getByRole('list', { name: 'Ses fichiers' });
    const claude = files.getByRole('listitem').filter({ has: page.locator('.engine', { hasText: /^Claude Code$/ }) });
    await expect(claude.locator('.kind')).toHaveText('Barrière');
    await expect(claude).toContainText(BEHIND);
    await expect(claude).toContainText('Reste un garde-fou : ce que Claude Code tient lui-même pour tous les projets');
    await expect(dialog.getByText(/^La barrière ne ferme ni le presse-papiers/)).toContainText('« Compte inconnu (S-1-9-…) »');
    await expect(dialog.getByTestId('barrier-refused')).toHaveCount(0);
    // SEC-08, revised: a command gets around only what stays a guard.
    await expect(dialog.getByText(/^Les agents des autres projets ne le voient pas/)).toContainText(
      'Sous Windows, les agents des harness d’Escouade tournent derrière une barrière du système',
    );
    await dialog.screenshot({ path: test.info().outputPath('ses-fichiers.png') });
    await closeSettings(dialog);

    // Its agent, on the Principal of Claude Code: Claude Code turned on for the private project (ESC-404), then not
    // started (W3), said as the barrier's with the gesture.
    await page.locator('.agents .card').first().click();
    const held = page.getByTestId('harness-held');
    await held.getByRole('button', { name: 'Activer' }).click();
    await page.getByRole('dialog', { name: 'Activer Claude Code pour ce projet privé ?' }).getByRole('button', { name: 'Activer' }).click();
    await expect(held).toBeHidden();
    await send(page, 'bonjour');
    const note = page.locator('main.conv').getByRole('note', { name: 'Barrière de « Projet privé »' });
    await expect(note).toContainText('La barrière de « Projet privé » ne peut pas tenir', { timeout: 60_000 });
    await expect(note).toContainText('L’agent n’est pas lancé. Donne à l’agent un compte d’Escouade');
    await note.screenshot({ path: test.info().outputPath('refus.png') });
    await note.getByRole('button', { name: 'Ouvrir « Projet privé »' }).click();
    dialog = page.getByRole('dialog', { name: 'Réglages' });
    await expect(dialog.getByRole('switch', { name: 'Projet privé' })).toBeChecked();
    // Opened again, already private: the line of W8 is not said again.
    await expect(dialog.getByTestId('barrier-on')).toHaveCount(0);
  });
});

import { defineConfig } from '@playwright/test';

// L'essai de Docs en utilisateur lambda (ESC-839), dans la vraie app de debug, sur un dossier de données jetable et une fenêtre
// cachée (la fixture des e2e : ESCOUADE_DATA_DIR sous ce dossier, ESCOUADE_HIDDEN_WINDOW=1, Docs allumé dans ses réglages à
// elle seulement). Jamais l'app ni le dossier ~/.escouade de l'utilisateur.
//   ESCOUADE_E2E_ROOT=D:\escouade-tmp\esc839-essai npx playwright test -c design/docs-etude-2-3/essai/playwright.config.ts
// Les captures vont dans design/docs-etude-2-3/captures/, les mesures dans design/docs-etude-2-3/essai/mesures.json.
process.env.ESCOUADE_E2E_ROOT ??= 'D:\\escouade-tmp\\esc839-essai';

export default defineConfig({
  testDir: '.',
  testMatch: '**/*.spec.ts',
  globalSetup: '../../../tests/e2e/global-tmp.ts',
  timeout: 900_000,
  expect: { timeout: 30_000 },
  use: { actionTimeout: 30_000 },
  workers: 1,
  reporter: 'list',
});

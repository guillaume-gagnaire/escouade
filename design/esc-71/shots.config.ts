// The captures of ESC-71 (one scale of buttons), before and after, in both themes: the real app on the e2e's fixture.
// `ESCOUADE_E2E_EXE=<the app of before> ESCOUADE_ESC71_OUT=avant npx playwright test -c design/esc-71/shots.config.ts`,
// then the same with the app built from the branch and `apres`. Run by no suite (design/ is outside them).
import { defineConfig } from '@playwright/test';
import '../../tests/hide-consoles';

// A folder that shows nothing of the machine in the captures.
process.env.ESCOUADE_E2E_ROOT ??= 'C:\\escouade-esc-71';

export default defineConfig({
  testDir: '.',
  testMatch: 'shots.spec.ts',
  globalSetup: '../../tests/e2e/global-tmp.ts',
  timeout: 400_000,
  expect: { timeout: 30_000 },
  workers: 1,
  reporter: 'list',
});

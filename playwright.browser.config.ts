import { defineConfig, devices } from '@playwright/test';
// The tests' processes open no console under Windows (ESC-41); each worker loads this config.
import './tests/hide-consoles';
import { LINK_HOST } from './tests/browser/harness';

// The browser's e2e (BC-7, ESC-717, docs/REMOTE.md « Le client navigateur, BC-7 »): the page `escouade-server --browser`
// serves, in Chromium and Firefox, at the two sizes of the app's e2e (1440 × 900, its window's; 1024 × 728, the CI
// runner's) and at 1028 × 779; each test against a server of its own (tests/browser/harness.ts). No server of Vite: the
// page is the one the binary carries. From the repository's root:
//
//   npm run build:web
//   sh scripts/plugins-wasm.sh claude
//   (cd src-tauri && ESCOUADE_WEB_DIST=dist-web cargo build --bin escouade-server)
//   npm run test:browser                      (one spec: npm run test:browser -- tests/browser/<spec>.spec.ts)
//
// ESCOUADE_PORT_BASE gives the worktree's ports (the server on base + 7, its forward on base + 8, a page of the test's on
// base + 9); ESCOUADE_BROWSER_E2E_ONLY=chromium (or firefox) runs one browser.

const SIZES = [
  { name: '1440', viewport: { width: 1440, height: 900 } },
  { name: '1024', viewport: { width: 1024, height: 728 } },
  { name: '1028', viewport: { width: 1028, height: 779 } },
];

const BROWSERS = [
  {
    name: 'chromium',
    // Chromium itself in its new headless mode, not the headless shell: the shell refuses every notification.
    use: {
      ...devices['Desktop Chrome'],
      channel: 'chromium',
      launchOptions: { args: [`--host-resolver-rules=MAP ${LINK_HOST} 127.0.0.1`] },
    },
  },
  {
    name: 'firefox',
    use: { ...devices['Desktop Firefox'], launchOptions: { firefoxUserPrefs: { 'network.dns.localDomains': LINK_HOST } } },
  },
].filter((b) => !process.env.ESCOUADE_BROWSER_E2E_ONLY || b.name === process.env.ESCOUADE_BROWSER_E2E_ONLY);

export default defineConfig({
  testDir: 'tests/browser',
  testMatch: '**/*.spec.ts',
  timeout: 120_000,
  expect: { timeout: 15_000 },
  // One server at a time: each test's takes the worktree's ports.
  workers: 1,
  retries: process.env.CI ? 2 : 0,
  maxFailures: process.env.CI ? 4 : 0,
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  use: { trace: process.env.CI ? 'on-first-retry' : 'retain-on-failure', locale: 'fr-FR', acceptDownloads: true },
  projects: BROWSERS.flatMap((b) =>
    SIZES.map((s) => ({ name: `${b.name}-${s.name}`, use: { ...b.use, viewport: s.viewport, screen: s.viewport } })),
  ),
});

import { defineConfig, devices } from '@playwright/test';
// The tests' processes open no console under Windows (ESC-41); each worker loads this config.
import './tests/hide-consoles';

// Today's client against the published escouade-server (ESC-855, tests/compat/released-server.spec.ts, docs/REMOTE.md
// « Le protocole et ses versions »): the page of this commit, served by the test's forward, on the API of a server of
// tests/compat/servers.json fetched and checked by scripts/compat-server.mjs. Chromium at the CI runner's size, one
// server at a time (the worktree's ports, ESCOUADE_PORT_BASE, as the browser's e2e).

export default defineConfig({
  testDir: 'tests/compat',
  testMatch: '**/*.spec.ts',
  timeout: 300_000,
  expect: { timeout: 15_000 },
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  use: { trace: process.env.CI ? 'on-first-retry' : 'retain-on-failure', locale: 'fr-FR' },
  projects: [
    {
      name: 'chromium',
      use: {
        ...devices['Desktop Chrome'],
        channel: 'chromium',
        viewport: { width: 1440, height: 900 },
        screen: { width: 1440, height: 900 },
      },
    },
  ],
});

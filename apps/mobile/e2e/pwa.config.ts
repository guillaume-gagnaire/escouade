import { defineConfig, devices } from '@playwright/test';

// The PWA's e2e (ESC-5): the phone's app as escouade-server serves it at /m/, in Chromium in a phone's emulation (an
// Android, 360 × 780; an iPhone's size and user agent, 430 × 932), against an `escouade-server --browser` of each test
// (harness.ts, `startPwaSpace`). No server of Vite: the page is the one the binary carries. From the repository's root:
//
//   npm run build:web
//   (cd src-tauri && ESCOUADE_WEB_DIST=dist-web cargo build --bin escouade-server)
//   npx playwright test -c apps/mobile/e2e/pwa.config.ts
//
// ESCOUADE_PORT_BASE gives the worktree's ports (the server on base + 6).
const phone = { isMobile: true, hasTouch: true, deviceScaleFactor: 2 };

export default defineConfig({
  testDir: '.',
  testMatch: 'pwa.spec.ts',
  timeout: 120_000,
  expect: { timeout: 15_000 },
  workers: 1,
  retries: process.env.CI ? 2 : 0,
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  use: { trace: process.env.CI ? 'on-first-retry' : 'retain-on-failure', locale: 'fr-FR', serviceWorkers: 'allow' },
  projects: [
    {
      name: 'android-360',
      use: { ...devices['Pixel 7'], ...phone, viewport: { width: 360, height: 780 }, screen: { width: 360, height: 780 } },
    },
    {
      name: 'ios-430',
      use: {
        userAgent: devices['iPhone 15 Pro Max'].userAgent,
        ...phone,
        viewport: { width: 430, height: 932 },
        screen: { width: 430, height: 932 },
      },
    },
  ],
});

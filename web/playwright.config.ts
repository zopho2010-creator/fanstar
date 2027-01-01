import {defineConfig, devices} from '@playwright/test';

const channel = process.env.PLAYWRIGHT_CHANNEL || (process.env.CI ? undefined : 'msedge');
// Two worktrees tested at the same time need a port each: a server that is there already is used as it is, with the pages of the other.
const port = process.env.FAN_E2E_PORT || '4173', address = `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: './e2e',
  testIgnore: 'real/**',
  timeout: 30_000,
  expect: {timeout: 10_000},
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: [['list']],
  outputDir: '../test-results/playwright',
  use: {
    baseURL: address,
    headless: true,
    serviceWorkers: 'block',   // it only shows notifications, and its requests would go past the test data
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    {
      name: 'desktop-light',
      use: {
        channel,
        viewport: {width: 1280, height: 800},
        colorScheme: 'light',
        hasTouch: false,
      },
    },
    {
      name: 'mobile-dark',
      use: {
        channel,
        viewport: {width: 390, height: 844},
        colorScheme: 'dark',
        hasTouch: true,
      },
    },
    // Safari's engine, not Safari itself. Once per computer: npx playwright install webkit
    {name: 'mobile-iphone-dark', use: {...devices['iPhone 15'], colorScheme: 'dark'}},
    // The engine of the Android app (its WebView is Chromium), with the size and the touch of a phone.
    {name: 'mobile-android-light', use: {...devices['Pixel 7'], channel, colorScheme: 'light'}},
  ],
  webServer: {
    command: `npx vite preview --host 127.0.0.1 --port ${port} --strictPort`,
    url: `${address}/`,
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
});

import {defineConfig} from '@playwright/test';

/** Real pages against a real server: `npm run real`. The database has to run (tools/pg.ps1 start); no model is needed. */
export default defineConfig({
  testDir: './e2e/real',
  timeout: 30_000,
  expect: {timeout: 10_000},
  workers: 1,
  reporter: [['list']],
  outputDir: '../test-results/real',
  use: {channel: process.env.PLAYWRIGHT_CHANNEL || (process.env.CI ? undefined : 'msedge'), viewport: {width: 1280, height: 800}, trace: 'retain-on-failure', screenshot: 'only-on-failure'},
});

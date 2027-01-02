import fs from 'node:fs';
import path from 'node:path';
import {expect, type Page, type TestInfo} from '@playwright/test';
import type {News} from '../src/protocol';
import {installMocks} from './mock';

export const SHOTS_DIR = path.resolve(import.meta.dirname, 'shots');
fs.mkdirSync(SHOTS_DIR, {recursive: true});

export interface Guards {
  consoleErrors: string[];
  pageErrors: string[];
  unmocked: string[];
}

export async function setup(page: Page, info: TestInfo, more?: News[]): Promise<Guards> {
  const theme = info.project.name.includes('dark') ? 'dark' : 'light';
  const unmocked = await installMocks(page, theme, more);
  const consoleErrors: string[] = [];
  const pageErrors: string[] = [];

  page.on('console', msg => {
    // Safari does not know this part of the viewport line and says so; it is for Android.
    if (msg.type() === 'error' && !msg.text().includes('interactive-widget')) consoleErrors.push(msg.text());
  });
  page.on('response', res => {
    if (res.status() >= 400) consoleErrors.push(`HTTP ${res.status()} ${new URL(res.url()).pathname}`);
  });
  page.on('pageerror', err => pageErrors.push(err.message));

  return {consoleErrors, pageErrors, unmocked};
}

export async function checkPage(page: Page, info: TestInfo, slug: string, guards: Guards) {
  await page.waitForLoadState('networkidle').catch(() => {});
  const theme = info.project.name.includes('dark') ? 'dark' : 'light';
  await expect(page.locator('html')).toHaveAttribute('data-theme', theme);

  const overflow = await page.evaluate(() => ({
    scrollWidth: document.documentElement.scrollWidth,
    innerWidth: window.innerWidth,
  }));
  expect(
    overflow.scrollWidth,
    `horizontal overflow on ${slug}: scrollWidth=${overflow.scrollWidth}, innerWidth=${overflow.innerWidth}`,
  ).toBeLessThanOrEqual(overflow.innerWidth + 1);

  expect(guards.pageErrors, `pageerror on ${slug}`).toEqual([]);
  expect(guards.consoleErrors, `console.error on ${slug}`).toEqual([]);
  expect(guards.unmocked, `unmocked /api calls on ${slug}`).toEqual([]);

  const shotPath = path.join(SHOTS_DIR, `${info.project.name}-${slug}.png`);
  await page.screenshot({path: shotPath, fullPage: false});
}

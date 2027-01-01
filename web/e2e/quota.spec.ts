import {expect, test} from '@playwright/test';
import type {News} from '../src/protocol';
import {installMocks} from './mock';
import {DIRECT_BOT_CHAT} from './mocks/chats';
import {USER_NEWS} from './mocks/user';

test('a chat opens although the account of the Bot is not on the computer any more', async ({page}, info) => {
  const news = structuredClone(USER_NEWS) as News & {machines: {harnesses: {accounts?: unknown[]}[]}[]};
  for (const machine of news.machines) for (const harness of machine.harnesses) harness.accounts = [];
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light', [news]);
  await page.goto('/chat/c_direct_bot');
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await expect(page.locator('.menu')).toContainText('无法读取');
  expect(errors).toEqual([]);
});

/** The Bot of the first chat with a subscription that is read, and what its last run was like. */
const withQuota = (run: object = {}) => {
  const news = structuredClone(USER_NEWS) as News & {machines: {harnesses: {accounts?: unknown[]}[]}[]}, now = Date.now();
  const quota = (minutes: number, left: number) => ({group: '', models: [], minutes, left, resets_at: now + minutes * 30_000});
  for (const machine of news.machines) for (const harness of machine.harnesses) harness.accounts = [{id: 'acc_work', name: 'a', state: 'ready', note: '', link: null, quota_at: now, quotas: [quota(300, 74), quota(10_080, 95)]}];
  return [news, {...DIRECT_BOT_CHAT, runs: [{...DIRECT_BOT_CHAT.runs[0], ...run}]}] as News[];
};

test('an open popup about the quota is drawn once, not all the time', async ({page}) => {
  // Every drawing asks for the time. On a slow phone it once went on without end.
  await page.addInitScript(() => { const w = window as unknown as {asked: number}, now = Date.now.bind(Date); w.asked = 0; Date.now = () => { w.asked++; for (const end = performance.now() + 2; performance.now() < end;); return now(); }; });
  await installMocks(page, 'light', withQuota());
  await page.goto('/chat/c_direct_bot');
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await expect(page.locator('.menu')).toContainText('剩余 74%');
  await page.waitForTimeout(500);
  await page.evaluate(() => { (window as unknown as {asked: number}).asked = 0; });
  await page.waitForTimeout(1500);
  expect(await page.evaluate(() => (window as unknown as {asked: number}).asked)).toBeLessThan(60);
});

test('the popup says when the program went over to another model by itself', async ({page}, info) => {
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light', withQuota({session_id: 's_direct_dev', state: 'done', model: 'gpt-5-codex', ran_on: 'gpt-4.1'}));
  await page.goto('/chat/c_direct_bot');
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await expect(page.locator('.menu').getByRole('button', {name: /^当前模型/})).toContainText('上次回复自动改用了');
  await page.screenshot({path: `../test-results/swapped-${info.project.name}.png`});
});

test('with a model API the popup says which one it is', async ({page}, info) => {
  // One the program was given on the computer: it says whose its models are, but nothing about a quota.
  const news = structuredClone(USER_NEWS) as News & {bots: {id: string; api_id: string | null}[]; machines: {harnesses: {models: {id: string; name: string; group?: string}[]; accounts?: unknown[]}[]}[]}, theme = info.project.name.includes('dark') ? 'dark' : 'light';
  for (const machine of news.machines) for (const harness of machine.harnesses) { harness.accounts = []; harness.models = harness.models.map(m => ({...m, group: 'DeepSeek'})); }
  await installMocks(page, theme, [news]);
  await page.goto('/chat/c_direct_bot');
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await expect(page.locator('.menu')).toContainText('额度DeepSeek');
  await expect(page.locator('.menu')).not.toContainText('无法读取');
  await page.screenshot({path: `../test-results/api-name-${info.project.name}.png`});
  // One of fan, of which it is known how much is left.
  news.bots.find(b => b.id === 'b_dev')!.api_id = 'api_oa';
  await page.goto('about:blank');   // or the page that is open asks the server while nobody answers for it
  await page.unrouteAll();
  await installMocks(page, theme, [news]);
  await page.route('**/api/chats/c_direct_bot/bots/b_dev/quota*', route => route.fulfill({json: {shown: true, quotas: [], quota_at: null, balance: {left: 18.5, unit: 'USD', at: Date.now()}}}));
  await page.goBack();
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await expect(page.locator('.menu')).toContainText('额度OpenAI 主站');
  await expect(page.locator('.menu')).toContainText('余额18.50 USD');
  await page.screenshot({path: `../test-results/api-balance-${info.project.name}.png`});
});

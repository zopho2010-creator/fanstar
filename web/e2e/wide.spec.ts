import {expect, test} from '@playwright/test';
import type {News} from '../src/protocol';
import {DIRECT_BOT_CHAT} from './mocks/chats';
import {installMocks} from './mock';

test('signing in on a phone held sideways', async ({page}) => {
  await page.setViewportSize({width: 740, height: 340});
  await installMocks(page, 'light');
  await page.route('**/api/stream', r => r.fulfill({status: 401, json: {code: 'signed_out', message: '请先登录'}}));
  await page.goto('/');
  for (const what of [page.getByLabel('账户名'), page.getByLabel('密码'), page.getByRole('button', {name: '登录', exact: true})]) await expect(what).toBeInViewport({ratio: 1});
  await page.screenshot({path: 'e2e/shots/wide-login.png'});
});

// A phone held sideways, a phone unfolded, and one upright: the first two have room for the list beside the chat.
for (const [width, height, both] of [[844, 390, true], [673, 780, true], [430, 932, false]] as const) test(`a phone of ${width}x${height}`, async ({page}) => {
  await page.setViewportSize({width, height});
  await installMocks(page, 'light');
  await page.goto('/chat/c_direct_bot');
  const field = page.getByPlaceholder('发消息');
  await expect(field).toBeInViewport({ratio: 1});
  await expect(page.locator('.rail')).toHaveCount(both ? 1 : 0);
  await expect(page.locator('.side')).toHaveCount(both ? 1 : 0);
  if (both) for (const name of [/聊天/, /我$/]) await expect(page.locator('.rail').getByRole('link', {name})).toBeInViewport({ratio: 1});
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  // Turning the phone keeps what was written.
  await field.fill('还没发出去');
  await page.setViewportSize({width: height, height: width});
  await expect(field).toHaveValue('还没发出去');
  await page.screenshot({path: `e2e/shots/wide-${width}.png`});
});

// A large screen gives its room to the messages; at the size of a laptop they are as wide as before. What is written stays in line with them.
for (const [width, height, least, most] of [[2560, 1440, 1200, 1200], [2091, 1100, 1000, 1200], [1280, 800, 0, 720], [1000, 800, 0, 720]] as const) test(`messages on a screen of ${width}`, async ({page}, info) => {
  test.skip(!['desktop-light', 'mobile-dark'].includes(info.project.name), 'a large screen, by day and by night');
  await page.setViewportSize({width, height});
  const long = '## 本周进展\n\n' + '登录、消息同步和文件上传都已经接好，剩下的是离线时的提示，以及弱网下重新连接的速度，这两项放在下周处理。'.repeat(3) + '\n\n| 事项 | 负责人 | 状态 | 说明 |\n|---|---|---|---|\n| 登录 | 林知夏 | 完成 | 已在三台设备上核对 |\n| 离线提示 | 周行远 | 进行中 | 下周三前给出结果 |\n';
  const said = (n: number, from: number, text: string) => ({...DIRECT_BOT_CHAT.messages[from], id: `m_wide_${n}`, seq: n, parts: [{kind: 'text' as const, text}]});
  const mine = DIRECT_BOT_CHAT.messages.findIndex(m => m.sender_kind === 'user'), its = DIRECT_BOT_CHAT.messages.findIndex(m => m.sender_kind === 'bot');
  const messages = [said(1, mine, '这周做到哪了？'), said(2, its, long), said(3, mine, '好，离线提示做完告诉我。'), said(4, its, '好的，周三前给你。')];
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light', [{...DIRECT_BOT_CHAT, runs: [], parts: [], messages, last_seq: 4} as News]);
  await page.goto('/chat/c_direct_bot');
  await expect(page.locator('.bub.doc table')).toBeVisible();
  await page.screenshot({path: `e2e/shots/wide-${width}-${info.project.name}.png`});
  const list = (await page.locator('.msgs').boundingBox())!, field = (await page.locator('.foot > .comp, .foot > *').first().boundingBox())!;
  expect(list.width).toBeGreaterThanOrEqual(least);
  expect(list.width).toBeLessThanOrEqual(most);
  expect(Math.abs(list.x + list.width / 2 - field.x - field.width / 2)).toBeLessThanOrEqual(5);
  expect(field.width - list.width).toBeLessThanOrEqual(17);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
});

test('the chat and the plugins share the room as drawn, neither narrower than a phone', async ({page}, info) => {
  test.skip(!['desktop-light', 'mobile-dark'].includes(info.project.name), 'on a computer, by day and by night');
  await page.setViewportSize({width: 1500, height: 860});
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light');
  await page.goto('/chat/c_group');
  const bar = page.getByRole('separator', {name: '调整插件宽度'}), plugins = page.locator('.insp'), chat = page.locator('.talks-in'), shot = (name: string) => page.screenshot({path: `e2e/shots/divide-${name}-${info.project.name}.png`});
  const wide = async (what: typeof chat) => Math.round((await what.boundingBox())!.width);
  const draw = async (by: number) => { const b = (await bar.boundingBox())!, x = b.x + b.width / 2, y = b.y + 300; await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.move(x + by / 2, y, {steps: 4}); await page.mouse.move(x + by, y, {steps: 4}); };
  await expect(plugins.getByText('订植物园门票')).toBeVisible();
  expect(await wide(plugins)).toBe(360);
  await shot('usual');
  await draw(-150);
  await page.mouse.up();
  expect(await wide(plugins)).toBe(510);
  await shot('desk');
  // As far as it goes to one side, over a plugin that is a page of its own; the chat is a phone then.
  await plugins.getByRole('button', {name: '记账', exact: true}).click();
  await expect(plugins.locator('iframe')).toBeVisible();
  await draw(-900);
  await shot('plugin');
  await page.mouse.up();
  expect(await wide(chat)).toBe(360);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(1500);
  const most = await wide(plugins);
  // It is remembered, gives way to a smaller window, and comes back with a larger one.
  await page.reload();
  await expect.poll(() => wide(plugins)).toBe(most);
  await page.setViewportSize({width: 1100, height: 860});
  await expect.poll(() => wide(chat)).toBe(360);
  await shot('small');
  await page.setViewportSize({width: 1500, height: 860});
  await expect.poll(() => wide(plugins)).toBe(most);
  // To the other side, over the plugin.
  await draw(900);
  await page.mouse.up();
  expect(await wide(plugins)).toBe(360);
  await bar.press('ArrowLeft');
  expect(await wide(plugins)).toBe(380);
  await bar.dblclick();
  expect(await wide(plugins)).toBe(360);
  // Where there is no room for two phones, the plugins are a page.
  await page.setViewportSize({width: 1080, height: 860});
  await expect(bar).toHaveCount(0);
});

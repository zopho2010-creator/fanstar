import fs from 'node:fs';
import path from 'node:path';
import {expect, test, type Locator, type Page, type TestInfo} from '@playwright/test';
import {encodeQR} from 'qr';
import type {} from '../src/lib/client';
import type {News} from '../src/protocol';
import {installMocks} from './mock';
import {DIRECT_BOB_CHAT, DIRECT_BOT_CHAT, GROUP_CHAT, FIRST_TOPIC, TOPIC_PREFS, TOPICS} from './mocks/chats';
import {MIN, NOW} from './mocks/helpers';
import {USER_NEWS} from './mocks/user';

const SHOTS_DIR = path.resolve(import.meta.dirname, 'shots');
fs.mkdirSync(SHOTS_DIR, {recursive: true});

interface Guards {
  consoleErrors: string[];
  pageErrors: string[];
  unmocked: string[];
}

async function setup(page: Page, info: TestInfo, more?: News[]): Promise<Guards> {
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

async function checkPage(page: Page, info: TestInfo, slug: string, guards: Guards) {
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

test('1. chat: list, search popup, stickers & voice triggers', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/');
  await expect(page.getByRole('heading', {name: '聊天'})).toBeVisible();
  await expect(page.getByText('产品开发群')).toBeVisible();
  await checkPage(page, info, 'chat-list', guards);

  // Search popup
  await page.getByRole('button', {name: '搜索'}).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('搜索', {exact: true})).toBeVisible();
  await dialog.getByRole('searchbox').fill('接口');
  await expect(dialog.getByText('人、Bot、群和话题')).toBeVisible();
  await expect(dialog.getByText('聊天内容')).toBeVisible();
  await expect(dialog.getByText('文件')).toBeVisible();
  await checkPage(page, info, 'chat-search', guards);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();

  // Open group chat and verify composer menu exposes voice + stickers triggers
  await page.getByRole('link', {name: '产品开发群'}).click();
  await expect(page.getByRole('button', {name: '产品开发群的资料'})).toBeVisible();
  // The info of a chat is behind its face and name, and gives its place back.
  await page.getByRole('button', {name: '产品开发群的资料'}).click();
  await expect(page.getByText('仅群主可管理插件')).toBeVisible();
  await expect(page.getByText('接力上限')).toBeVisible();
  await checkPage(page, info, 'chat-info', guards);
  // From there to a page and back: the chat is there, not the popup.
  if (info.project.name.startsWith('desktop')) {
    await page.getByRole('dialog').getByRole('link', {name: '老周'}).click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(page).toHaveURL(/\/person\/u_bob$/);
    await page.goBack();
    await expect(page).toHaveURL(/chat\/[^/]+$/);
    await page.getByRole('button', {name: '产品开发群的资料'}).click();
    await page.getByRole('button', {name: '关闭', exact: true}).click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(page.getByText('记账')).toBeVisible();
  } else await page.goBack();
  await expect(page.getByLabel('发消息')).toBeVisible();
  await expect(page.getByText('👍')).toBeVisible();
  await expect(page.getByRole('button', {name: '语音', exact: true})).toBeVisible();
  await page.getByRole('button', {name: '添加', exact: true}).click();
  await expect(page.getByRole('menuitem', {name: '表情'})).toBeVisible();
  await page.getByRole('menuitem', {name: '表情'}).click();
  await expect(page.getByRole('dialog').getByText('表情', {exact: true})).toBeVisible();
  await expect(page.getByRole('button', {name: '发送表情'})).toBeVisible();
  await checkPage(page, info, 'chat-stickers', guards);

  // Holding a face in a group calls them at once; twice writes the name once.
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  const composer = page.getByRole('textbox', {name: '发消息'});
  const avatar = page.locator('.msgs').getByRole('button', {name: '查看老周的资料'});
  for (let k = 0; k < 2; k++) {
    await hold(page, avatar, info);
    await expect(composer).toHaveValue('@周行远 ');
    await expect(page.locator('.menu')).toHaveCount(0);
  }
  await avatar.click();
  await expect(page).toHaveURL(/\/person\/|\/bot\//);
});

async function expectPageTitle(page: Page, title: string) {
  await expect(page.locator('header.back .t')).toHaveText(title);
}

test('archive: only a Bot of mine can be archived, and it is found in the contacts', async ({page}, info) => {
  const guards = await setup(page, info), menu = async (name: string) => { await page.locator('.chatrow').getByRole('link', {name}).click({button: 'right'}); await expect(page.getByRole('menuitem', {name: '删除聊天'})).toBeVisible(); };
  await page.goto('/');
  for (const [name, can] of [['老周', false], ['产品开发群', false], ['星河', true]] as const) {
    await menu(name);
    await expect(page.getByRole('menuitem', {name: '归档'})).toHaveCount(can ? 1 : 0);
    if (can) await checkPage(page, info, 'archive-menu', guards);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menuitem', {name: '删除聊天'})).toBeHidden();
  }
  const contacts = page.getByRole('navigation').getByRole('link', {name: '通讯录'});
  await contacts.click();
  await expect(page.getByText('旧助手')).toBeHidden();
  await checkPage(page, info, 'archive-contacts', guards);
  await page.getByRole('link', {name: '已归档的 Bot'}).click();
  await expectPageTitle(page, '已归档的 Bot');
  if (info.project.name.startsWith('desktop')) await expect(contacts).toHaveAttribute('aria-current', 'page');
  await checkPage(page, info, 'archive-page', guards);
  await page.locator('main').getByRole('link', {name: '旧助手'}).click();
  await expect(page.getByRole('button', {name: '恢复'})).toBeVisible();
  await checkPage(page, info, 'archive-bot', guards);
});

/** A finger held down on a phone, a right click on a computer. `at`: from the top left corner of it. */
async function hold(page: Page, what: Locator, info: TestInfo, at?: {x: number; y: number}, did = !at) {
  if (!info.project.name.includes('mobile')) { await what.click({button: 'right', position: at}); return; }
  await what.scrollIntoViewIfNeeded();
  // Made by hand: Safari's engine lets no page make a Touch.
  const it = (await what.elementHandle())!;   // an open menu hides the page behind it from roles
  const send = (type: string) => it.evaluate((el, {type, at}) => {
    const r = el.getBoundingClientRect(), x = r.x + (at?.x ?? r.width / 2), y = r.y + (at?.y ?? r.height / 2), on = document.elementFromPoint(x, y)!, list = type === 'touchend' ? [] : [{identifier: 1, target: on, clientX: x, clientY: y}];
    const e = Object.assign(new Event(type, {bubbles: true, cancelable: true}), {touches: list, targetTouches: list, changedTouches: list});
    (type === 'touchend' ? el : on).dispatchEvent(e);
    return e.defaultPrevented;
  }, {type, at});
  await send('touchstart');
  await page.waitForTimeout(600);
  const kept = await send('touchend');
  // Lifting the finger must not count as a tap on what was held.
  if (did) expect(kept).toBe(true);
}
test('1e. what a long press opens depends on what is held', async ({page}, info) => {
  const guards = await setup(page, info), menu = page.locator('.menu .mi:not([aria-label])');
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
  await page.route('**/api/files/f_pic*', route => route.fulfill({contentType: 'image/png', body: png}));
  await page.route('**/api/files/f_doc*', route => route.fulfill({contentType: 'text/plain', body: '报价'}));
  const parts = DIRECT_BOT_CHAT.messages[1].parts, had = parts.length;
  parts.push({kind: 'file', id: 'f_pic', name: '截图.png', mime: 'image/png', size: 70, width: null, height: null}, {kind: 'file', id: 'f_doc', name: '报价.txt', mime: 'text/plain', size: 6, width: null, height: null});
  const close = async () => { await page.keyboard.press('Escape'); await expect(page.locator('.menu')).toHaveCount(0); };
  const shows = async (what: Locator, name: string, items: string[]) => { await hold(page, what, info); await expect(menu).toHaveText(items); await expect(page.locator('.menu')).toHaveCSS('opacity', '1'); await checkPage(page, info, name, guards); };
  try {
    await page.goto('/chat/c_direct_bot');
    const picture = page.getByRole('button', {name: '查看图片 截图.png'}), file = page.getByRole('button', {name: '打开 报价.txt'}), talk = page.locator('.msgs'), face = talk.getByRole('button', {name: '查看星河的资料'}).last();
    await expect(picture).toBeVisible();
    await shows(picture, 'hold-picture', ['保存图片', '添加到表情', '引用', '转发', '多选', '反馈问题']);
    await menu.getByText('引用').click();
    await expect(page.locator('.comp')).toContainText('星河：已经核对过了');   // the whole message, as it will be shown
    await shows(file, 'hold-file', ['下载', '引用', '转发', '多选', '反馈问题']);
    const saved = page.waitForEvent('download');
    await menu.getByText('下载').click();
    expect((await saved).suggestedFilename()).toBe('报价.txt');
    await hold(page, talk.locator('.bub').last(), info);
    await expect(menu.filter({hasText: '复制'})).toBeVisible();
    await expect(menu.filter({hasText: /保存图片|下载|添加到表情|@/})).toHaveCount(0);
    await checkPage(page, info, 'hold-words', guards);
    await close();
    // Beside the picture there is nothing.
    const row = talk.locator('.m').filter({has: picture}), wide = (await row.boundingBox())!;
    await hold(page, row, info, {x: wide.width - 6, y: wide.height - 6});
    await page.waitForTimeout(200);
    await expect(page.locator('.menu')).toHaveCount(0);
    // A tap on the face opens what the head opens.
    await face.click();
    if (info.project.name.includes('mobile')) await expect(page).toHaveURL(/c_direct_bot\/info$/); else await expect(page.getByRole('dialog', {name: '聊天资料'})).toBeVisible();
    // Holding it begins one new topic at once, without a menu.
    await page.goto('/chat/c_direct_bot');
    let begun = 0;
    page.on('request', r => { if (r.url().endsWith('/topics') && r.method() === 'POST') begun++; });
    await hold(page, face, info);
    await expect.poll(() => begun).toBe(1);
    await expect(page.locator('.menu')).toHaveCount(0);
    // Beside a person it leads to their assistant, without a menu either.
    await page.goto(`/chat/${DIRECT_BOB_CHAT.id}`);
    const visited = page.waitForRequest(r => r.url().endsWith('/bots/b_trip/visit') && r.method() === 'POST');
    await hold(page, talk.getByRole('button', {name: '查看老周的资料'}).first(), info);
    await visited;
    await expect(page.locator('.menu')).toHaveCount(0);
    expect(begun).toBe(1);
  } finally { parts.length = had; }
});

test('1c. pictures and files show whoever sent them, a Bot too', async ({page}, info) => {
  await setup(page, info);
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
  await page.route('**/api/files/f_pic', route => route.fulfill({contentType: 'image/png', body: png}));
  const parts = DIRECT_BOT_CHAT.messages[1].parts, had = parts.length;
  parts.push({kind: 'file', id: 'f_pic', name: '截图.png', mime: 'image/png', size: 70, width: null, height: null}, {kind: 'file', id: 'f_doc', name: '报价.txt', mime: 'text/plain', size: 6, width: null, height: null});
  try {
    await page.goto('/chat/c_direct_bot');
    const picture = page.getByRole('button', {name: '查看图片 截图.png'});
    await expect(picture).toBeVisible();
    await expect.poll(() => picture.locator('img').evaluate((el: HTMLImageElement) => el.naturalWidth)).toBe(1);
    await expect(page.getByRole('button', {name: '打开 报价.txt'})).toBeVisible();
    await page.screenshot({path: path.join(SHOTS_DIR, `${info.project.name}-bot-files.png`)});
  } finally { parts.length = had; }
});

test('1f. what a Bot sent stays on its computer, and a path it writes opens at the line', async ({page}, info) => {
  const guards = await setup(page, info);
  const scene = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"><path fill="#cfe3b4" d="M0 0h400v300H0z"/><path fill="#3f6b45" d="M0 200q120-60 230 0t170-10v120H0z"/></svg>');
  const asked: string[] = [];
  await page.route('**/api/files/f_held*', route => { asked.push(new URL(route.request().url()).search); return route.fulfill({contentType: 'image/svg+xml', body: scene}); });
  await page.route('**/api/files/f_plan*', route => route.fulfill({status: 409, json: {code: 'machine_offline', message: '电脑离线，暂时无法下载'}}));
  await page.route('**/api/chats/c_direct_bot/bots/b_dev/file?*', route => {
    asked.push(new URL(route.request().url()).searchParams.get('path') ?? '');
    return route.fulfill({contentType: 'text/plain', body: Array.from({length: 200}, (_, k) => `第 ${k + 1} 行：let value_${k + 1} = ${k + 1};`).join('\n')});
  });
  const message = DIRECT_BOT_CHAT.messages[1], parts = message.parts, words = parts[0] as {text: string}, said = DIRECT_BOT_CHAT.parts.find(p => p.body.kind === 'text')?.body as {text: string} | undefined, was = [words.text, said?.text];
  const text = '改好了，重名的图片不再互相覆盖。\n\n改动在 `E:\\agent\\fan\\host\\src\\work\\start.rs:120`，测试在 `tests/tests/host.rs`，用 `cargo test` 运行。';
  words.text = text;
  if (said) said.text = text;
  parts.push({kind: 'file', id: 'f_held', name: '效果图.png', mime: 'image/png', size: 820_000, width: 1600, height: 1200, held: true}, {kind: 'file', id: 'f_plan', name: '方案.md', mime: 'application/octet-stream', size: 5200, width: null, height: null, held: true});
  try {
    await page.goto('/chat/c_direct_bot');
    const picture = page.getByRole('button', {name: '查看图片 效果图.png'});
    await expect.poll(() => picture.locator('img').evaluate((el: HTMLImageElement) => el.naturalWidth)).toBe(400);
    expect(asked).toEqual(['?small=true']);
    await expect(page.locator('.say').getByRole('link')).toHaveCount(2);
    await page.screenshot({path: path.join(SHOTS_DIR, `${info.project.name}-held-files.png`)});

    await page.getByRole('link', {name: 'start.rs:120'}).click();
    const dialog = page.getByRole('dialog'), line = dialog.locator('mark');
    await expect(line).toHaveText('第 120 行：let value_120 = 120;');
    await expect(line).toBeInViewport();
    expect(asked[1]).toBe('E:\\agent\\fan\\host\\src\\work\\start.rs');
    await checkPage(page, info, 'file-line', guards);
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();

    // The computer is away: the card says so when it is opened.
    await page.getByRole('button', {name: '打开 方案.md'}).click();
    await expect(dialog.getByText('电脑离线，暂时无法下载')).toBeVisible();
  } finally { parts.length = 1; [words.text] = was as string[]; if (said) said.text = was[1]!; }
});

test('1d. earlier messages come in above, and what is being read stays where it is', async ({page}, info) => {
  const one = DIRECT_BOB_CHAT.messages[0], at = Date.now() - 5 * 3600_000;
  const some = (from: number, to: number) => Array.from({length: to - from + 1}, (_, k) => ({...one, id: `m_long_${from + k}`, seq: from + k, parts: [{kind: 'text' as const, text: `第 ${from + k} 条`}], created_at: at + (from + k) * 60_000}));
  await setup(page, info, [{...DIRECT_BOB_CHAT, messages: some(41, 80), last_seq: 80}]);
  let asked = 0;
  await page.route('**/api/chats/*/messages?*', async route => {
    asked++;
    await new Promise(done => setTimeout(done, 700));   // the top is reached before they are there
    await route.fulfill({json: {messages: some(1, 40), more: false, runs: [], parts: [], dues: [], changes: [], drafts: [], uses: [], proposals: []}});
  });
  await page.goto(`/chat/${DIRECT_BOB_CHAT.id}`);
  const row = page.locator('[data-key="m_long_41"]'), top = () => row.evaluate(el => Math.round(el.getBoundingClientRect().top));
  await expect(page.locator('[data-key="m_long_80"]')).toBeVisible();
  await page.locator('.talk').evaluate(el => { el.scrollTop = 0; });
  await expect(page.getByText('正在加载更早的消息')).toBeVisible();
  const before = await top();
  await expect(page.locator('[data-key="m_long_1"]')).toBeAttached();
  await page.waitForTimeout(300);
  expect(Math.abs(await top() - before)).toBeLessThan(3);
  expect(asked).toBe(1);
});

test('1b. a row on the phone is closed without any script, slides under the finger and closes by itself', async ({page}, info) => {
  test.skip(!info.project.name.startsWith('mobile'), 'only under a finger');
  // Safari can drop a scroll position set for a row that is not laid out yet. Here none is ever taken.
  await page.addInitScript(() => { Element.prototype.scrollTo = () => {}; });
  await setup(page, info);
  await page.goto('/');
  const rows = page.locator('.swipe'), chromium = info.project.use.defaultBrowserType !== 'webkit', cdp = chromium ? await page.context().newCDPSession(page) : null;
  await expect(rows.first()).toBeVisible();
  const at = (n = 0) => rows.nth(n).evaluate(el => { const row = el.querySelector('.row')!; return Math.round(row.getBoundingClientRect().left - el.getBoundingClientRect().left); });
  const top = () => rows.first().evaluate(el => Math.round(el.querySelector('.row')!.getBoundingClientRect().top - el.getBoundingClientRect().top));
  const slide = async (dx: number, dy = 0, wait = 40, n = 0) => {
    const b = (await rows.nth(n).boundingBox())!, x = b.x + b.width / 2, y = b.y + b.height / 2;
    if (cdp) {
      await cdp.send('Input.dispatchTouchEvent', {type: 'touchStart', touchPoints: [{x, y}]});
      for (let k = 1; k <= 8; k++) { await cdp.send('Input.dispatchTouchEvent', {type: 'touchMove', touchPoints: [{x: x + dx * k / 8, y: y + dy * k / 8}]}); await page.waitForTimeout(wait); }
      await cdp.send('Input.dispatchTouchEvent', {type: 'touchEnd', touchPoints: []});
      return;
    }
    // Safari's engine lets no test move a finger: the same events, sent by hand.
    await page.evaluate(async ({x, y, dx, dy, wait}) => {
      Element.prototype.setPointerCapture = () => {};
      const on = document.elementFromPoint(x, y)!, send = (type: string, k: number) => on.dispatchEvent(new PointerEvent(type, {bubbles: true, cancelable: true, isPrimary: true, pointerId: 7, pointerType: 'touch', clientX: x + dx * k / 8, clientY: y + dy * k / 8}));
      send('pointerdown', 0);
      for (let k = 1; k <= 8; k++) { send('pointermove', k); await new Promise(done => setTimeout(done, wait)); }
      send('pointerup', 8);
    }, {x, y, dx, dy, wait});
  };
  for (let n = 0; n < await rows.count(); n++) expect(await at(n)).toBe(0);
  await slide(30);                                    // not far enough
  await expect.poll(() => at()).toBe(0);
  await slide(0, 40);                                 // up and down belongs to the list
  expect([await at(), await top()]).toEqual([0, 0]);
  await slide(90);
  await expect.poll(() => at()).toBe(74);
  await slide(-200);                                  // back to closed, not on to the other side
  await expect.poll(() => at()).toBe(0);
  await slide(-140);
  await expect.poll(() => at()).toBe(-148);
  // Both buttons fill the row, side by side and up to its edge.
  expect(await rows.first().evaluate(el => { const o = el.getBoundingClientRect(); return [...el.querySelectorAll('[data-at=right] > button')].map(x => { const r = x.getBoundingClientRect(); return [Math.round(o.right - r.right) || 0, Math.round(r.width), Math.round(o.height - r.height)]; }); })).toEqual([[74, 74, 0], [0, 74, 0]]);
  await slide(90, 0, 40, 1);                          // another row: the first one closes
  await expect.poll(async () => [await at(), await at(1)]).toEqual([0, 74]);
  await page.locator('.scrolls').first().evaluate(el => el.dispatchEvent(new Event('scroll')));
  await expect.poll(() => at(1)).toBe(0);
  await slide(90);
  await expect.poll(() => at()).toBe(74);
  await page.waitForTimeout(400);
  const b = (await rows.first().boundingBox())!;
  await page.touchscreen.tap(b.x + 200, b.y + 30);    // a touch on the open row only closes it
  await expect.poll(() => at()).toBe(0);
  await expect(page).toHaveURL(/\/$/);
  await slide(-140);
  await rows.first().getByRole('button', {name: /免打扰|提醒/}).tap();
  await expect.poll(() => at()).toBe(0);
  await page.waitForTimeout(400);
  await page.touchscreen.tap(b.x + 200, b.y + 30);
  await expect(page).toHaveURL(/\/chat\//);
});

test('2. memory: what each Bot knows, alone and in a group, and what the group is for', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/me/memory');
  await expectPageTitle(page, '记忆');
  await expect(page.locator('.page .label')).toHaveText(['Bot 记忆', '群内记忆']);
  await checkPage(page, info, 'memory-overview', guards);
  await page.locator('.page .row', {hasText: '产品开发群'}).click();
  await expectPageTitle(page, '群内记忆');
  await expect(page.getByText('仅用于本群。')).toBeVisible();
  await expect(page.getByRole('button', {name: /首页改版由我负责/})).toBeVisible();
  await checkPage(page, info, 'group-bot-memory', guards);
  await page.getByRole('button', {name: /首页改版由我负责/}).click();
  await page.getByRole('dialog', {name: '记忆'}).getByRole('button', {name: '更多'}).click();
  const shared = page.waitForRequest(r => r.url().endsWith('/memories/mem_m1/confirm'));
  await page.getByRole('menuitem', {name: '添加到群简介'}).click();
  await page.getByRole('alertdialog').getByRole('button', {name: '添加'}).click();
  await shared;
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.waitForTimeout(300);

  await page.goto('/chat/c_group/info');
  await expect(page.locator('.crew').getByRole('link', {name: '星河，负责人'})).toBeVisible();
  const intro = page.getByRole('button', {name: '群简介'});
  await expect(page.locator('.row', {has: intro})).toContainText('开发预约小程序，元旦前上线。');
  await checkPage(page, info, 'memory-group-info', guards);
  await intro.click();
  const text = page.getByRole('dialog', {name: '群简介'}).getByRole('textbox');
  await expect(page.getByText('群成员和 Bot 可见。')).toBeVisible();
  await checkPage(page, info, 'group-intro', guards);
  await text.fill('只做首页');
  const saved = page.waitForRequest(r => r.url().endsWith('/groups/c_group') && r.method() === 'PATCH');
  await page.getByRole('button', {name: '保存'}).click();
  expect((await saved).postDataJSON()).toEqual({goal: '只做首页'});
});

test('1y. the switch for members says what they are left with, and is not there without them', async ({page}, info) => {
  const with_ = (rooms: boolean, members = GROUP_CHAT.members) => ({...GROUP_CHAT, members, bots: GROUP_CHAT.bots.map(b => (b.id === 'b_dev' ? {...b, harness: {...b.harness, name: 'Cursor', rooms, ranges: false}} : b))}) as unknown as News;
  const row = page.locator('.row', {hasText: '允许群成员操作电脑'});
  const guards = await setup(page, info, [with_(false)]);
  await page.goto('/chat/c_group/bot/b_dev');
  await expect(row).toContainText('Cursor 暂不支持，关闭时成员无法使用');
  await checkPage(page, info, 'group-bot-unfit', guards);
  // Nobody else is there: it would be for nobody.
  await page.goto('about:blank');   // or the page that is open asks the server while nobody answers for it
  await page.unrouteAll();
  await setup(page, info, [with_(true, GROUP_CHAT.members.filter(m => m.id !== 'u_bob'))]);
  await page.goBack();
  await expect(page.getByText('操作权限')).toBeVisible();
  await expect(row).toHaveCount(0);
});

test('1z. what a Bot may do is opened to a group, after one question when nothing is asked any more', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/chat/c_group/bot/b_dev');
  const row = page.locator('.row', {hasText: '允许群成员操作电脑'}), open = page.getByRole('switch', {name: '允许群成员操作电脑'});
  await expect(row).toContainText('成员可聊天和使用插件，不能使用 MCP');
  await checkPage(page, info, 'group-bot', guards);
  const saved = page.waitForRequest(r => r.url().endsWith('/bots/b_dev') && r.method() === 'PATCH');
  await open.click();
  expect((await saved).postDataJSON()).toEqual({for_members: true});
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
});

test('2a. who a Bot is, what it knows, and what it runs with', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/bot/b_dev');
  // What it is stands below its name; everything that can be changed there has a pencil.
  for (const name of ['更换头像', '修改名称', '修改人设']) await expect(page.getByRole('button', {name})).toBeVisible();
  await expect(page.getByRole('link', {name: '能力包'})).toBeVisible();
  await checkPage(page, info, 'bot', guards);
  await page.getByRole('button', {name: '所在群聊'}).click();
  await expect(page.getByRole('dialog', {name: '所在群聊'}).getByText('产品开发群')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.getByRole('button', {name: '修改人设'}).click();
  await expect(page.getByText('仅自己可见，请勿填写隐私信息。')).toBeVisible();
  await page.getByRole('textbox', {name: '人设'}).fill('帮我们写代码，说话简短');
  await checkPage(page, info, 'bot-persona', guards);
  const saved = page.waitForRequest(r => r.url().endsWith('/bots/b_dev') && r.method() === 'PATCH');
  await page.getByRole('button', {name: '保存'}).click();
  expect((await saved).postDataJSON()).toEqual({persona: '帮我们写代码，说话简短'});
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.waitForTimeout(300);
  await page.goto('/bot/b_dev/memory');
  await checkPage(page, info, 'bot-memory', guards);
  const gone = page.waitForRequest(r => r.url().endsWith('/memories/mem_b2') && r.method() === 'DELETE');
  await page.locator('.row', {hasText: '发布脚本在 tools/release 里'}).getByRole('button', {name: '删除', exact: true}).click();
  await page.getByRole('alertdialog').getByRole('button', {name: '删除'}).click();
  await gone;
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await page.waitForTimeout(300);
  await page.goto('/bot/b_dev/advanced');
  await expectPageTitle(page, '运行');
  await expect(page.locator('.label')).toHaveText(['位置', '默认设置', '权限']);
  await checkPage(page, info, 'bot-run', guards);
  await page.getByRole('button', {name: '自动压缩'}).click();
  const limit = page.waitForRequest(r => r.url().endsWith('/bots/b_dev') && r.method() === 'PATCH');
  await page.getByRole('dialog').getByRole('button', {name: '100K'}).click();
  expect((await limit).postDataJSON()).toEqual({context_limit: 100_000});
});

test('a program that makes its context shorter by itself does so until somebody chooses', async ({page}, info) => {
  const bots = DIRECT_BOT_CHAT.bots.map(bot => ({...bot, harness: {...bot.harness, shortens: true}}));
  const guards = await setup(page, info, [{...DIRECT_BOT_CHAT, bots} as unknown as News]);
  await page.goto('/chat/c_direct_bot');
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await expect(page.locator('.menu').getByRole('button', {name: /^自动压缩/})).toContainText('由程序决定');
  await page.locator('.menu').getByRole('button', {name: /^自动压缩/}).click();
  const auto = page.getByRole('dialog', {name: '自动压缩'}), chosen = page.waitForRequest(r => r.url().endsWith('/bots/b_dev') && r.method() === 'PATCH');
  await expect(auto.locator('.row .t')).toHaveText(['100K', '其他数值', '接近上限时', '由程序决定（默认）']);
  await checkPage(page, info, 'compact-itself', guards);
  await auto.getByRole('button', {name: '接近上限时', exact: true}).click();
  expect((await chosen).postDataJSON()).toEqual({context_limit: 0});
});

test('2c. a new Bot needs a name, and something to run with', async ({page}, info) => {
  const user = USER_NEWS as Extract<News, {type: 'user'}>, guards = await setup(page, info);
  const open = async () => { await page.goto('/contacts'); await page.getByRole('button', {name: '添加', exact: true}).click(); await page.getByRole('menuitem', {name: /Bot/}).click(); return page.getByRole('dialog', {name: '新建 Bot'}); };
  const form = await open();
  await form.getByLabel('名称').fill('小管家');
  await form.getByLabel('人设').fill('帮我们家记账、排日程');
  await checkPage(page, info, 'new-bot', guards);
  const made = page.waitForRequest(r => r.url().endsWith('/api/bots') && r.method() === 'POST');
  await form.getByRole('button', {name: '创建'}).click();
  expect((await made).postDataJSON()).toMatchObject({name: '小管家', persona: '帮我们家记账、排日程', machine_id: 'm_studio'});
  // Without anything to run with, it is made step by step; another service has its own form.
  await page.goto('about:blank');   // or the page that is open asks the server while nobody answers for it
  await page.unrouteAll({behavior: 'ignoreErrors'});
  await setup(page, info, [{...user, machines: [], bots: [], apis: []}]);
  await page.goto('/contacts');
  await page.getByRole('button', {name: '添加', exact: true}).click();
  await page.getByRole('menuitem', {name: /Bot/}).click();
  await page.getByRole('button', {name: /模型 API/}).click();
  await page.getByRole('button', {name: '其他服务商'}).click();
  const api = page.getByRole('dialog', {name: '添加模型 API'});
  await expect(api.getByLabel('地址')).toBeVisible();   // of another service it is typed in
  await api.getByRole('button', {name: '服务商'}).click();
  await page.getByRole('dialog', {name: '选择服务商'}).getByRole('button', {name: 'DeepSeek'}).click();
  await api.getByLabel('密钥').fill('sk-test');
  await expect(api.getByLabel('地址')).toHaveCount(0);
  await checkPage(page, info, 'new-api', guards);
  const added = page.waitForRequest(r => r.url().endsWith('/api/apis') && r.method() === 'POST');
  await api.getByRole('button', {name: '添加', exact: true}).click();
  expect((await added).postDataJSON()).toMatchObject({name: 'DeepSeek', protocol: 'openai', base_url: 'https://api.deepseek.com/v1', key: 'sk-test'});
});

test('2b. the plugins beside a chat', async ({page}, info) => {
  const guards = await setup(page, info), wide = (page.viewportSize()?.width ?? 0) >= 1092;
  const enter = async () => { await page.goto('/chat/c_group'); if (!wide) await page.getByRole('button', {name: '插件', exact: true}).click(); };
  await enter();
  await expect(page.getByText('订植物园门票')).toBeVisible();
  await expect(page.getByText('已经办完的事')).toHaveCount(0);
  await expect(page.getByText('218.5')).toBeVisible();
  await checkPage(page, info, 'desk', guards);
  // Laid out anew: smaller, and what stood below moves up.
  await expect(page.getByRole('button', {name: '添加插件'})).toHaveCount(0);
  await page.getByRole('button', {name: '摆放插件'}).click();
  await expect(page.getByRole('button', {name: '添加插件'})).toBeInViewport();
  await page.getByRole('button', {name: '调整状态'}).click();
  await checkPage(page, info, 'desk-size', guards);
  const saved = page.waitForRequest(r => r.method() === 'PATCH' && r.url().endsWith('/chats/c_group') && 'desk' in (r.postDataJSON() ?? {}));
  await page.getByRole('menuitem', {name: '图标'}).click();
  expect((await saved).postDataJSON().desk[0]).toEqual({id: 'pl_status', size: 'icon'});
  await page.getByRole('button', {name: '完成', exact: true}).click();
  // What was open is open again.
  await page.getByRole('button', {name: '状态', exact: true}).click();
  await expect(page.getByText('本周').first()).toBeVisible();
  await checkPage(page, info, 'desk-status', guards);
  await enter();
  await expect(page.getByText('本周').first()).toBeVisible();
  await page.getByRole('button', {name: '返回'}).first().click();
  await expect(page.getByText('订植物园门票')).toBeVisible();
  if (!wide) {
    // The same with the key of the phone: from the plugin to the desk, from there to the chat.
    await page.getByRole('button', {name: '状态', exact: true}).click();
    await expect(page.getByText('本周').first()).toBeVisible();
    await page.goBack();
    await expect(page.getByText('订植物园门票')).toBeVisible();
    await page.goBack();
    await expect(page.getByLabel('发消息')).toBeVisible();
  }

  // A tall component iframe stays bounded by the viewport and scrolls inside its body (iOS WebKit safety).
  const frameCss = fs.readFileSync(path.resolve(import.meta.dirname, '../../gateway/components/frame.css'), 'utf8');
  await page.route(/\/component\/h_todo/, route => route.fulfill({
    contentType: 'text/html; charset=utf-8',
    body: `<!doctype html><html><head><style>@layer base, components;\n${frameCss}</style></head><body><div id="app">${Array.from({length: 40}, (_, i) => `<div style="height:60px">第 ${i + 1} 项</div>`).join('')}</div></body></html>`,
  }));
  await page.goto('/chat/c_group/c/pl_todo');
  const iframe = page.locator('main iframe');
  await expect(iframe).toBeVisible();
  const box = await iframe.boundingBox();
  expect(box && box.height < (page.viewportSize()?.height ?? 900)).toBe(true);
  const frame = iframe.contentFrame();
  await expect(frame.getByText('第 1 项')).toBeVisible();
  const scrolled = await frame.locator('body').evaluate(el => {
    const htmlOverflow = getComputedStyle(document.documentElement).overflowY;
    const before = el.scrollTop;
    el.scrollTop = 400;
    return {htmlOverflow, clientHeight: el.clientHeight, scrollHeight: el.scrollHeight, before, after: el.scrollTop};
  });
  expect(scrolled.htmlOverflow).toBe('hidden');
  expect(scrolled.scrollHeight).toBeGreaterThan(scrolled.clientHeight + 500);
  expect(scrolled.after).toBeGreaterThanOrEqual(350);

  // Group component drafts are previewable by everyone, while only the requester sees “添加到聊天”.
  await page.goto('about:blank');   // or the page that is open asks the server while nobody answers for it
  await page.unrouteAll({behavior: 'ignoreErrors'});
  await setup(page, info, [{
    ...GROUP_CHAT,
    drafts: [
      {id: 'd_mine', run_id: 'r_done', user_id: 'u_me', component_id: null, hash: 'h_draft_ok', name: '每周健身计划', icon: 'dumbbell', color: 160, created_at: NOW - MIN},
      {id: 'd_other', run_id: 'r_done', user_id: 'u_bob', component_id: null, hash: 'h_draft_ok', name: '周末出游计划', icon: 'map', color: 210, created_at: NOW},
    ],
  }]);
  await page.route(/\/api\/code\/h_draft_ok$/, route => route.fulfill({
    json: {manifest: {name: '每周健身计划', icon: 'dumbbell', color: 160, about: '', format: 1, collections: {}, summary: [], empty: '', permissions: [], hosts: [], sample: {}}, html: '<div id="app"></div>'},
  }));
  await page.route(/\/component\/h_draft_ok/, route => route.fulfill({
    contentType: 'text/html; charset=utf-8',
    body: `<!doctype html><html><head><style>@layer base, components;\n${frameCss}</style></head><body><div id="app">预览内容</div></body></html>`,
  }));
  await page.goto('/chat/c_group/d/d_mine');
  await expect(page.getByRole('button', {name: '添加到聊天'})).toBeVisible();
  await page.goto('/chat/c_group/d/d_other');
  await expect(page.getByText(/待老周添加/)).toBeVisible();
  await expect(page.getByRole('button', {name: '添加到聊天'})).toHaveCount(0);
});

test('3. library: skills and servers of mine, of a pack and of a Bot', async ({page}, info) => {
  const guards = await setup(page, info), sent: Array<{at: string; body: unknown}> = [];
  await page.route(/\/api\/(bots\/b_dev\/abilities|machines\/m_studio\/abilities|packs\/pk_dev|abilities\/ab_proposed\/accept)$/, route => {
    if (route.request().method() === 'GET') return route.fallback();
    const at = new URL(route.request().url()).pathname, body = route.request().postDataJSON() as {unlicensed?: boolean};
    sent.push({at, body});
    if (at.endsWith('m_studio/abilities') && !body.unlicensed) return route.fulfill({status: 409, json: {code: 'no_license', message: 'web-review 未声明许可证，请确认可用后再导入'}});
    return route.fulfill({json: {id: 'ab_proposed', ids: ['ab_new'], pack_id: 'pk_dev'}});
  });
  await page.goto('/me/abilities');
  await expectPageTitle(page, '能力包');
  await expect(page.getByText('Bot 提议')).toBeVisible();
  await expect(page.getByText('星河：最近三次发版都重复做了这几步')).toBeVisible();
  await expect(page.locator('.row', {hasText: '前端开发'})).toContainText('1 个 Bot');
  await expect(page.locator('.row', {hasText: '前端开发'})).toContainText('1 个 Skill，1 个 MCP');
  await expect(page.locator('.row', {hasText: '发布检查'})).toContainText('未使用');
  await checkPage(page, info, 'library-list', guards);

  // Opening global Skill and MCP libraries from /me/abilities.
  await page.getByRole('link', {name: '全部 Skill'}).click();
  await expect(page).toHaveURL(/\/me\/abilities\/skill$/);
  await expectPageTitle(page, 'Skill');
  await expect(page.getByRole('link', {name: 'ui-review'})).toBeVisible();
  await page.goto('/me/abilities');
  await page.getByRole('link', {name: '全部 MCP'}).click();
  await expect(page).toHaveURL(/\/me\/abilities\/mcp$/);
  await expectPageTitle(page, 'MCP');
  await expect(page.getByRole('link', {name: 'notes'})).toBeVisible();
  await page.goto('/me/abilities');

  // A proposal goes into the pack of the Bot that made it.
  await page.getByRole('link', {name: 'release-check'}).click();
  await expect(page.locator('.row', {hasText: '添加到'})).toContainText('前端开发');
  await page.getByRole('button', {name: '接受'}).click();
  await expect.poll(() => sent.map(x => x.at)).toEqual(['/api/abilities/ab_proposed/accept', '/api/bots/b_dev/abilities']);

  await page.goto('/me/abilities/pack/pk_dev');
  await expectPageTitle(page, '前端开发');
  await expect(page.getByRole('link', {name: 'ui-review'})).toBeVisible();
  await checkPage(page, info, 'library-pack', guards);

  await page.goto('/bot/b_dev/abilities');
  await expect(page.locator('.row', {hasText: '当前能力包'})).toContainText('前端开发');
  await expect(page.getByRole('link', {name: 'ui-review'})).toBeVisible();
  await checkPage(page, info, 'library-bot', guards);
  await page.getByRole('button', {name: /MCP · 1/}).click();
  await expect(page.getByText('缺少密钥')).toBeVisible();
  await page.getByRole('button', {name: /程序自带/}).click();
  await expect(page.locator('.row', {hasText: 'github'})).toContainText('未连接');
  await checkPage(page, info, 'library-mcp', guards);

  // Ticked on the computer, taken in and put into the pack at once; without a licence only after a question.
  await page.goto('/bot/b_dev/abilities/skill/add');
  await expect(page.locator('.row', {hasText: 'ui-review'})).toContainText('已添加');
  await expect(page.locator('.row', {hasText: 'web-review'})).toHaveCount(2);
  await page.getByRole('button', {name: 'web-review'}).first().click();
  await page.getByRole('button', {name: 'unslop'}).click();
  await expect(page.locator('.ck.y')).toHaveCount(4);
  await checkPage(page, info, 'library-add', guards);
  sent.length = 0;
  await page.getByRole('button', {name: '添加 2 个'}).click();
  await page.getByRole('button', {name: '仍然添加'}).click();
  await expect(page).toHaveURL(/\/bot\/b_dev\/abilities$/);
  expect(sent.at(-1)).toEqual({at: '/api/machines/m_studio/abilities', body: {ids: ['f_web-review', 'f_unslop'], unlicensed: true, bot_id: 'b_dev'}});
  await page.goto('/bot/b_dev/abilities/mcp/add');
  await expect(page.locator('.row', {hasText: 'calendar'})).toContainText('需要密钥');
  await page.goto('/bot/b_dev/abilities');
  await page.getByRole('button', {name: '移除 ui-review'}).click();
  await expect.poll(() => sent.at(-1)).toEqual({at: '/api/packs/pk_dev', body: {name: '前端开发', items: ['ab_mcp_notes']}});
});

test('4. models: /me/apis list', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/me/apis');
  await expectPageTitle(page, '模型 API');
  await expect(page.getByText('OpenAI 主站')).toBeVisible();
  await expect(page.getByText('18.50 USD')).toBeVisible();
  await expect(page.getByText('DeepSeek')).toBeVisible();
  await expect(page.getByText('Claude', {exact: true})).toBeVisible();
  await checkPage(page, info, 'models-apis', guards);
});

test('5. machines: list, detail & harness update/multi-account quotas', async ({page}, info) => {
  await page.clock.setFixedTime(NOW); // the quotas in the test data have times
  const guards = await setup(page, info);
  await page.goto('/me/machines');
  await expect(page.getByRole('heading', {name: '电脑'}).or(page.locator('header.back .t', {hasText: /^电脑$/}))).toBeVisible();
  await expect(page.getByText('主力笔记本').first()).toBeVisible();
  await expect(page.getByText('有账户未登录')).toBeVisible();
  // Each computer has its own settings, right below it.
  const auto = page.getByRole('switch', {name: '主力笔记本自动更新'}), saved = () => page.waitForRequest(r => r.url().endsWith('/api/machines/m_studio') && r.method() === 'PATCH');
  await expect(auto).toBeChecked();
  await checkPage(page, info, 'machines-list', guards);
  let change = saved();
  await auto.click();
  expect((await change).postDataJSON()).toEqual({auto_update: false});
  await page.getByRole('button', {name: '主力笔记本防止睡眠'}).click();
  await expect(page.getByText('合上盖子时，仍按电脑自己的电源设置。')).toBeVisible();
  await checkPage(page, info, 'machines-awake', guards);
  change = saved();
  await page.getByRole('dialog').getByRole('button', {name: '始终'}).click();
  expect((await change).postDataJSON()).toEqual({awake: 'always'});
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.getByRole('button', {name: '关闭 主力笔记本 的屏幕'}).click();
  await expect(page.getByText('动一下鼠标或按任意键，屏幕会重新亮起。')).toBeVisible();
  await checkPage(page, info, 'machines-screen', guards);
  const dark = page.waitForRequest(r => r.url().endsWith('/api/machines/m_studio/ask'));
  await page.getByRole('button', {name: '关闭屏幕', exact: true}).click();
  expect((await dark).postDataJSON()).toEqual({op: 'screen.off'});
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await expect(page).toHaveURL(/\/me\/machines(\/m_studio)?$/);

  await page.goto('/me/machines/m_studio');
  await expectPageTitle(page, '主力笔记本');
  await expect(page.getByText('有新版本')).toBeVisible();
  await expect(page.getByRole('button', {name: '更新电脑程序'})).toBeVisible();
  await expect(page.getByText('Codex')).toBeVisible();
  await expect(page.getByText('Claude Code')).toBeVisible();
  await checkPage(page, info, 'machines-detail', guards);

  await page.goto('/me/machines/m_studio/h/codex');
  await expectPageTitle(page, 'Codex');
  await expect(page.getByRole('button', {name: '更新'})).toBeVisible();
  await expect(page.getByText('程序副本')).toBeVisible();
  await expect(page.getByText('剩余 76%')).toBeVisible();
  await expect(page.getByText('剩余 12%')).toBeVisible();
  await expect(page.getByText('剩余 0%')).toBeVisible();
  await expect(page.getByText('工作账户')).toBeVisible();
  await expect(page.getByRole('link', {name: '导入会话'})).toBeVisible();
  await checkPage(page, info, 'machines-harness', guards);
});

const away = (id: string, name: string) => ({...(USER_NEWS as Extract<News, {type: 'user'}>).machines[0], id, name, online: false, harnesses: []});
const withMachines = (...more: ReturnType<typeof away>[]): News[] => { const user = USER_NEWS as Extract<News, {type: 'user'}>; return [{...user, machines: [...user.machines, ...more]}]; };

test('5b. a computer without a window comes in with a code', async ({page}, info) => {
  const guards = await setup(page, info, withMachines(away('m_home', 'HOME'), away('m_old', '旧电脑')));
  await page.goto('/me/machines/new');
  await page.getByRole('button', {name: 'Linux'}).click();
  await expect(page.getByLabel('配对码')).toBeVisible();
  await checkPage(page, info, 'machines-new', guards);

  // The one of the same name is offered by itself.
  await page.getByLabel('配对码').fill('k7qf 3mxa');
  await expect(page.getByRole('heading', {name: '添加这台电脑？'})).toBeVisible();
  await expect(page.locator('.row', {hasText: '关联已有电脑'})).toContainText('HOME');
  await checkPage(page, info, 'machines-confirm', guards);
  const said = page.waitForRequest(r => r.url().endsWith('/pairings/K7QF3MXA') && r.method() === 'POST');
  await page.getByRole('button', {name: '添加', exact: true}).click();
  expect((await said).postDataJSON()).toEqual({name: 'home', machine_id: 'm_home'});
  await expect(page).toHaveURL(/\/me\/machines\/m_studio$/);
});

test('5c. a new Bot and old conversations from the page of a program', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/me/machines/m_studio');
  await page.locator('.row', {hasText: 'Claude Code'}).getByRole('button', {name: '新建 Bot'}).click();
  await expect(page.getByText('Claude Code').last()).toBeVisible();
  await page.getByRole('button', {name: '取消'}).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.waitForTimeout(300);
  await expect(page.getByText('可导入历史数据')).toBeVisible();
  await page.goto('/me/machines/m_studio/h/codex');
  await page.getByRole('link', {name: '导入会话'}).click();
  await expect(page.getByRole('button', {name: '导入', exact: true})).toBeDisabled();
  await expect(page.getByText('正在使用的会话')).toHaveCount(0);
  await page.getByRole('button', {name: '整理接口文档', exact: true}).click();
  await checkPage(page, info, 'machines-import', guards);
  const brought = page.waitForRequest(r => r.url().endsWith('/sessions/import'));
  await page.getByRole('button', {name: '导入 1 段'}).click();
  expect((await brought).postDataJSON()).toMatchObject({harness: 'codex', id: 's_2', topic: true});
  await expect(page).toHaveURL(/\/chat\/c_group_1$/);
});

test('5d. what a program remembered comes in', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/me/machines/m_studio/h/claude');
  await checkPage(page, info, 'machines-harness-before', guards);
  await page.getByRole('link', {name: '导入记忆'}).click();
  await expect(page.locator('.row', {hasText: '家庭账本'}).locator('.ck')).toHaveClass(/y/);
  await expect(page.locator('.row', {hasText: '旧网站'}).locator('.ck')).not.toHaveClass(/y/);
  await expect(page.getByText('12 条，8 个月没有更新')).toBeVisible();
  await checkPage(page, info, 'memories-choose', guards);
  const begun = page.waitForRequest(r => r.url().endsWith('/harnesses/claude/memories') && r.method() === 'POST');
  await page.getByRole('button', {name: '整理并导入'}).click();
  expect((await begun).postDataJSON()).toEqual({bot_id: 'b_dev', projects: ['', 'E--home']});
  await expect(page.getByRole('heading', {name: '已导入 23 条'})).toBeVisible();
  await checkPage(page, info, 'memories-done', guards);
  await page.getByRole('link', {name: '重复或过时'}).click();
  await expect(page.getByText('含密码，不保存')).toBeVisible();
  await expect(page.getByRole('button', {name: '加回'})).toHaveCount(2);
  await checkPage(page, info, 'memories-left', guards);
  const back = page.waitForRequest(r => r.url().endsWith('/memory-imports/imp_1/back'));
  await page.getByRole('button', {name: '加回'}).first().click();
  expect((await back).postDataJSON()).toEqual({n: 0});
  await page.goBack();
  const undone = page.waitForRequest(r => r.url().endsWith('/memory-imports/imp_1') && r.method() === 'DELETE');
  await page.getByRole('button', {name: '撤销这次导入'}).click();
  await page.getByRole('alertdialog').getByRole('button', {name: '撤销'}).click();
  await undone;
});

/** The client for Windows around the page: it says what it knows, and has a code when asked to connect. */
async function insideClient(page: Page, name: string) {
  await page.addInitScript(name => {
    const now = {name, paired: false, id: null as string | null, code: null as string | null, wrong: ''}, tell = () => window.fanComputer?.({...now});
    window.ipc = {postMessage: text => {
      const what = (JSON.parse(text) as {do: string}).do;
      if (what === 'connect') now.code = 'K7QF3MXA';
      if (what === 'computer' || what === 'connect') setTimeout(tell, 20);
    }};
    (window as unknown as {paired: (id: string) => void}).paired = id => { Object.assign(now, {paired: true, id, code: null}); tell(); };
  }, name);
  page.on('response', r => { if (r.url().endsWith('/pairings/K7QF3MXA') && r.request().method() === 'POST') void page.evaluate(() => (window as unknown as {paired: (id: string) => void}).paired('m_studio')); });
}

const USER = USER_NEWS as Extract<News, {type: 'user'}>, STUDIO = USER.machines[0];
const given = {machine_id: 'm_studio', user_id: 'u_bob', harnesses: ['codex'], level: 'workspace' as const, folders: [], show_quota: false, revoked: false};
const lentBy = (revoked: boolean): News[] => [{...USER, contacts: USER.contacts.map(c => ({...c, state: 'friend' as const})),
  shared_machines: [{id: 'm_bob', owner_id: 'u_bob', name: '老周的台式机', platform: 'win32', protocol: 2, online: true, harnesses: [{...STUDIO.harnesses[1], accounts: undefined, updating: false}], level: 'workspace', show_quota: false, revoked}],
  bots: [...USER.bots, {...USER.bots[0], id: 'b_lent', name: '小帮手', machine_id: 'm_bob', harness: 'claude', model: null, effort: null, directory: null, account: null, lent: true}],
  prefs: [...USER.prefs, {...USER.prefs[1], chat_id: 'c_lent'}]},
  {...DIRECT_BOT_CHAT, id: 'c_lent', members: [{kind: 'user', id: 'u_me', nickname: null, left: false}, {kind: 'bot', id: 'b_lent', nickname: null, left: false}], placements: [], runs: [], parts: [], dues: [], slots: [], changes: [], drafts: [],
    bots: [{...DIRECT_BOT_CHAT.bots[0], id: 'b_lent', name: '小帮手', off: revoked ? 'not_shared' : null, online: true}],
    messages: [{...DIRECT_BOT_CHAT.messages[0], id: 'm_l1', seq: 1, parts: [{kind: 'text', text: '帮我想三个周末去处'}]}, {...DIRECT_BOT_CHAT.messages[1], id: 'm_l2', seq: 2, sender_id: 'b_lent', parts: [{kind: 'text', text: '植物园、江边骑行、美术馆。'}]}]},
  {...DIRECT_BOB_CHAT, last_seq: 2, messages: [...DIRECT_BOB_CHAT.messages, {...DIRECT_BOB_CHAT.messages[0], id: 'm_card', seq: 2, parts: [{kind: 'card', type: 'machine', id: 'm_bob', name: '老周的台式机', text: '分享的电脑'}]}]}];

test('5h. sharing a computer: with whom, what they may use, and taking it back', async ({page}, info) => {
  const guards = await setup(page, info, [{...USER, contacts: USER.contacts.filter(c => c.id === 'u_bob' || c.id === 'u_carol'), machine_shares: [given]}]);
  await page.goto('/me/machines/m_studio');
  const row = page.getByRole('link', {name: '老周'});
  await expect(page.locator('.row', {has: row})).toContainText('Codex，仅自己的文件夹');
  await row.scrollIntoViewIfNeeded();
  await checkPage(page, info, 'share-list', guards);
  await page.getByRole('button', {name: '分享给好友'}).click();
  await expect(page.getByRole('dialog').getByText('老周')).toHaveCount(0);   // it is shared with them already
  await page.getByRole('dialog').getByRole('button', {name: '陈语'}).click();
  const box = page.getByRole('dialog', {name: '分享 主力笔记本'});
  await expect(box.getByRole('switch', {name: 'Codex'})).toBeChecked();
  await checkPage(page, info, 'share-new', guards);
  await box.getByRole('button', {name: '再加上指定目录'}).click();
  await expect(box.getByRole('button', {name: '分享', exact: true})).toBeDisabled();   // no folder yet
  await checkPage(page, info, 'share-folders', guards);
  await box.getByRole('button', {name: '允许运行命令'}).click();
  const sent = page.waitForRequest(r => r.url().endsWith('/machines/m_studio/shares/u_carol') && r.method() === 'PUT');
  await box.getByRole('button', {name: '分享', exact: true}).click();
  await expect(page.getByRole('alertdialog')).toContainText('全部文件');
  await page.getByRole('alertdialog').getByRole('button', {name: '允许'}).click();
  expect((await sent).postDataJSON()).toEqual({harnesses: ['codex'], level: 'commands', folders: [], show_quota: false});
  await expect(box).toHaveCount(0);

  await row.click();
  await expect(page.getByText('收回分享')).toBeVisible();
  await checkPage(page, info, 'share-page', guards);
  const back = page.waitForRequest(r => r.url().endsWith('/machines/m_studio/shares/u_bob') && r.method() === 'DELETE');
  await page.getByRole('button', {name: '收回分享'}).click();
  await page.getByRole('alertdialog').getByRole('button', {name: '收回'}).click();
  await back;
});

test('5i. the computer of a friend: the card, a Bot of my own there, and after it was taken back', async ({page}, info) => {
  const guards = await setup(page, info, lentBy(false));
  await page.goto('/chat/c_direct_bob');
  await expect(page.locator('.card', {hasText: '分享的电脑'})).toBeVisible();
  await checkPage(page, info, 'lent-card', guards);
  await page.getByRole('button', {name: '新建 Bot'}).click();
  const form = page.getByRole('dialog', {name: '新建 Bot'});
  await expect(form.getByText('对方能看到')).toBeVisible();
  await expect(form.getByRole('button', {name: '运行'})).toBeVisible();
  await form.getByLabel('名称').fill('小帮手');
  await checkPage(page, info, 'lent-new-bot', guards);
  await form.getByRole('button', {name: '运行'}).click();
  const runs = page.getByRole('dialog', {name: '运行'});
  await expect(runs.locator('.row', {hasText: '老周分享的，在线'}).locator('.ck')).toHaveClass(/y/);
  await expect(runs.getByText('目录', {exact: true})).toHaveCount(0);
  await checkPage(page, info, 'lent-new-bot-run', guards);
  await page.keyboard.press('Escape');
  await expect(runs).toHaveCount(0);
  const made = page.waitForRequest(r => r.url().endsWith('/api/bots') && r.method() === 'POST');
  await form.getByRole('button', {name: '创建'}).click();
  expect((await made).postDataJSON()).toMatchObject({machine_id: 'm_bob', harness: 'claude', api_id: null, directory: null});
  await page.goto('/me/machines/m_bob');
  await expect(page.getByText('对方能看到运行记录')).toBeVisible();
  await checkPage(page, info, 'lent-computer', guards);
  if (info.project.name.includes('mobile')) { await page.goto('/me/machines'); await expect(page.getByText('好友分享的')).toBeVisible(); await checkPage(page, info, 'lent-list', guards); }
});
test('5j. a computer that was taken back: the chat stays, the Bot moves', async ({page}, info) => {
  const guards = await setup(page, info, lentBy(true));
  await page.goto('/chat/c_lent');
  await expect(page.getByText('老周已停止分享 老周的台式机')).toBeVisible();
  await expect(page.locator('.hd')).toContainText('无法使用');
  await checkPage(page, info, 'lent-over', guards);
  await page.getByRole('button', {name: '更换'}).click();
  await expect(page).toHaveURL(/\/bot\/b_lent\/advanced$/);
  await page.getByRole('button', {name: '电脑', exact: true}).click();
  const moved = page.waitForRequest(r => r.url().endsWith('/bots/b_lent') && r.method() === 'PATCH');
  await page.getByRole('dialog').getByRole('button', {name: '主力笔记本'}).click();
  expect((await moved).postDataJSON()).toMatchObject({machine_id: 'm_studio'});
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await checkPage(page, info, 'lent-move', guards);
});

test('5k. an assistant takes messages from friends', async ({page}, info) => {
  const bot = {...DIRECT_BOT_CHAT.bots[0], id: 'b_trip', owner_id: 'u_bob', name: '旅行助手', shape: 1, color: 4, duty: ''}, at = NOW - 30 * MIN;
  const guest: News = {...DIRECT_BOT_CHAT, id: 'c_guest', guest_until: Date.now() + 30 * 24 * 3600_000, members: [{kind: 'user', id: 'u_me', nickname: null, left: false}, {kind: 'bot', id: 'b_trip', nickname: null, left: false}], bots: [bot], people: DIRECT_BOB_CHAT.people, placements: [], runs: [], parts: [],
    messages: [{...DIRECT_BOT_CHAT.messages[0], id: 'm_g1', seq: 1, parts: [{kind: 'text', text: '在吗？打电话没接'}]}, {...DIRECT_BOT_CHAT.messages[1], id: 'm_g2', seq: 2, sender_id: 'b_trip', parts: [{kind: 'text', text: '老周本周出差，周日返回。请问有什么事需要转达？'}]}], last_seq: 2};
  const letter = {kind: 'letter' as const, user_id: 'u_bob', name: '周行远', chat_id: 'c_x', from: 1, to: 5, count: 5, begin: at, end: at + 4 * MIN, lines: ['在吗？打电话没接', '周六的聚餐想改到周日晚上六点，地点不变', '今晚十点前要订位']};
  const letters: News = {...DIRECT_BOT_CHAT, id: 'c_letters', parent_id: DIRECT_BOT_CHAT.id, title: '留言', placements: [], runs: [], parts: [], people: DIRECT_BOB_CHAT.people, last_seq: 2, messages: [
    {...DIRECT_BOT_CHAT.messages[1], id: 'm_l1', seq: 1, created_at: at + 15 * MIN, parts: [letter, {kind: 'text', text: '内容：周六的聚餐想改到周日晚上六点，地点不变。\n待答复：能否参加周日晚上的聚餐，今晚十点前答复。'}]},
    {...DIRECT_BOT_CHAT.messages[1], id: 'm_l2', seq: 2, created_at: at + 25 * MIN, parts: [{...letter, count: 1, lines: ['订位取消了，改天再约']}]}]};
  const guards = await setup(page, info, [{...USER, prefs: [...USER.prefs, {...USER.prefs[1], chat_id: 'c_guest', muted: true}, {...USER.prefs[1], chat_id: 'c_letters'}]}, guest, letters]);
  // On the page of a friend, and at once by holding their face.
  await page.goto('/person/u_bob');
  await expect(page.getByRole('button', {name: '留言助手'})).toBeVisible();
  await checkPage(page, info, 'assistant-person', guards);
  await page.goto('/chat/c_direct_bob');
  await hold(page, page.locator('.msgs').getByRole('button', {name: '查看老周的资料'}).first(), info, undefined, false);
  await expect(page).toHaveURL(/\/chat\/c_guest$/);
  await expect(page.locator('.hd')).toContainText('老周的留言助手');
  await expect(page.locator('.hd')).toContainText('对话内容将转达给老周');
  await expect(page.getByRole('button', {name: '插件', exact: true})).toHaveCount(0);
  await expect(page.locator('.comp').getByRole('button', {name: '添加'})).toHaveCount(0);
  await checkPage(page, info, 'assistant-chat', guards);
  // It is in no list.
  await page.goto('/');
  await expect(page.locator('.list').getByText('星河').first()).toBeVisible();
  await expect(page.locator('.list').getByText('留言助手')).toHaveCount(0);
  // Its owner gets what was said in order, or as it was said.
  await page.goto('/chat/c_letters');
  const first = page.getByRole('region', {name: '老周的留言'}).first(), second = page.getByRole('region', {name: '老周的留言'}).nth(1);
  await expect(first).toContainText('能否参加周日晚上的聚餐');
  await expect(first).not.toContainText('待答复：');
  await expect(second).toContainText('订位取消了，改天再约');
  await checkPage(page, info, 'assistant-letter', guards);
  await first.getByRole('button', {name: '查看原文'}).click();
  await expect(page.getByRole('dialog', {name: '老周的留言'})).toContainText('打电话没接');
  await checkPage(page, info, 'assistant-words', guards);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.waitForTimeout(300);
  await first.getByRole('button', {name: '回复'}).click();
  await expect(page).toHaveURL(/\/chat\/c_direct_bob$/);
  // One Bot, chosen by its owner.
  await page.goto('/me/assistant');
  await expect(page.getByText('仅支持对话，不能使用工具。对话计入你的额度。')).toBeVisible();
  await checkPage(page, info, 'assistant-own', guards);
  const some = page.waitForRequest(r => r.url().endsWith('/me/assistant') && r.method() === 'PUT');
  await page.getByRole('button', {name: '使用权限'}).click();
  await page.getByRole('dialog', {name: '使用权限'}).getByRole('button', {name: '指定好友'}).click();
  const which = page.getByRole('dialog', {name: '指定好友'});
  await which.getByRole('button', {name: '老周'}).click();
  await which.getByRole('button', {name: '完成'}).click();
  expect((await some).postDataJSON()).toEqual({enabled: true, bot_id: 'b_api', friends: ['u_bob'], status: '本周出差，周日返回。紧急事项请电话联系。'});
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.waitForTimeout(300);
  // Beside its page the list says at once whether it is on.
  if (!info.project.name.startsWith('mobile')) {
    let now = {enabled: true, bot_id: 'b_api', friends: null, status: '', able: ['b_api']};
    await page.route('**/api/me/assistant', async route => { if (route.request().method() === 'PUT') now = {...now, ...route.request().postDataJSON()}; await route.fulfill({json: now}); });
    await page.goto('/me/assistant');
    const row = page.locator('.list .row', {hasText: '留言助手'});
    await expect(row).toContainText('已启用');
    await page.getByRole('switch', {name: '启用'}).click();
    await expect(row).toContainText('未启用');
    await page.unroute('**/api/me/assistant');
  }
  // A Bot of a friend comes into a group with its owner.
  await page.goto('/contacts');
  await page.getByRole('button', {name: '添加', exact: true}).click();
  await page.locator('.menu').getByText('创建群聊').click();
  const group = page.getByRole('dialog', {name: '创建群聊'});
  await expect(group.getByText('旅行助手')).toHaveCount(0);
  await group.getByRole('button', {name: '老周', exact: true}).click();
  await expect(group.getByText('老周的 Bot')).toBeVisible();
  await expect(group.getByText('今天吃什么')).toHaveCount(0);
});

test('5d. one click adds the computer the client runs on', async ({page}, info) => {
  test.skip(info.project.name.startsWith('mobile'), 'the client is a window on a computer');
  const guards = await setup(page, info, withMachines(away('m_home', 'HOME'), away('m_old', '旧电脑')));
  await insideClient(page, 'home');
  await page.goto('/');
  await expect(page.getByText('添加这台电脑')).toBeVisible();
  await checkPage(page, info, 'here-card', guards);
  const said = page.waitForRequest(r => r.url().endsWith('/pairings/K7QF3MXA') && r.method() === 'POST');
  await page.locator('.addhere').getByRole('button', {name: '添加', exact: true}).click();
  expect((await said).postDataJSON()).toEqual({name: 'home', machine_id: 'm_home'});
  await expect(page.getByText('已添加这台电脑')).toBeVisible();
  await expect(page.locator('.addhere')).toHaveCount(0);
});

test('5e. a computer nobody knows is a new one, and the card can be put away', async ({page}, info) => {
  test.skip(info.project.name.startsWith('mobile'), 'the client is a window on a computer');
  await setup(page, info, withMachines(away('m_old', '旧电脑'), {...away('m_two', 'NEW-PC'), known: true}));
  await insideClient(page, 'NEW-PC');
  await page.goto('/');
  await page.getByRole('button', {name: '不再提示'}).click();
  await expect(page.locator('.addhere')).toHaveCount(0);
  // It is still offered where the computers are.
  await page.locator('.rail a[href="/me/machines"]').click();
  const said = page.waitForRequest(r => r.url().endsWith('/pairings/K7QF3MXA') && r.method() === 'POST');
  await page.locator('.row', {hasText: 'NEW-PC'}).getByRole('button', {name: '添加'}).click();
  expect((await said).postDataJSON()).toEqual({name: 'NEW-PC'});
});

test('5e2. a computer that was here before is known by itself, not by its name', async ({page}, info) => {
  test.skip(info.project.name.startsWith('mobile'), 'the client is a window on a computer');
  await setup(page, info, withMachines({...away('m_home', 'HOME'), known: true}, {...away('m_two', 'NEW-PC'), known: true}));
  await page.route('**/api/pairings/K7QF3MXA', route => (route.request().method() === 'GET' ? route.fulfill({json: {name: 'NEW-PC', platform: 'windows', machine_id: 'm_home'}}) : route.fallback()));
  await insideClient(page, 'NEW-PC');
  await page.goto('/');
  const said = page.waitForRequest(r => r.url().endsWith('/pairings/K7QF3MXA') && r.method() === 'POST');
  await page.locator('.addhere').getByRole('button', {name: '添加', exact: true}).click();
  expect((await said).postDataJSON()).toEqual({name: 'NEW-PC', machine_id: 'm_home'});
  await expect(page.getByText('已添加这台电脑')).toBeVisible();
});

test('5f. signing in with a phone', async ({page}, info) => {
  test.skip(info.project.use.defaultBrowserType === 'webkit', 'this build of the engine has no camera: only a real iPhone can tell');
  const guards = await setup(page, info);
  if (info.project.name.startsWith('desktop')) {
    let allowed = false, entered = false;
    await page.route('**/api/stream', route => (entered ? route.fallback() : route.fulfill({status: 401, json: {code: 'signed_out', message: '请先登录'}})));
    await page.route('**/api/login/ticket', route => { entered = allowed; return route.fulfill({json: allowed ? {token: 't'} : {waiting: true}}); });
    await page.goto('/');
    await expect(page.getByRole('img', {name: '二维码'})).toBeVisible();
    await expect(page.getByLabel('密码').first()).toBeVisible();
    await page.screenshot({path: path.join(SHOTS_DIR, `${info.project.name}-login-scan.png`)});
    allowed = true;
    await expect(page.getByRole('heading', {name: '繁星'}).or(page.locator('.rail')).last()).toBeVisible();
    await expect(page.locator('.rail')).toBeVisible();
    return;
  }
  // The camera sees the picture on the screen of the computer, which opened the server under another of its addresses.
  const dots = encodeQR('https://another.address.example/scan/K7QF3MXAK7QF3MXA', 'raw', {ecc: 'medium', border: 4});
  await page.addInitScript(dots => {
    navigator.mediaDevices.getUserMedia = () => {
      const canvas = document.createElement('canvas'), at = 8, pen = canvas.getContext('2d')!;
      canvas.width = canvas.height = dots.length * at;
      const draw = () => dots.forEach((line, y) => line.forEach((dark, x) => { pen.fillStyle = dark ? '#000' : '#fff'; pen.fillRect(x * at, y * at, at, at); }));
      draw(); setInterval(draw, 100);
      return Promise.resolve(canvas.captureStream(10));
    };
  }, dots);
  await page.goto('/');
  await page.getByRole('button', {name: '新建'}).or(page.getByRole('button', {name: '添加', exact: true})).first().click();
  await page.getByRole('menuitem', {name: '扫一扫'}).click();
  await expect(page.getByRole('heading', {name: '在 HOME 上登录？'})).toBeVisible();
  await checkPage(page, info, 'scan-allow', guards);
  await page.getByRole('button', {name: '登录', exact: true}).click();
  await expect(page.getByRole('heading', {name: '已在 HOME 上登录'})).toBeVisible();
});

test('5f2. a code that ran out can be asked for again, also in the dark', async ({page}, info) => {
  test.skip(!info.project.name.startsWith('desktop'), 'only a computer shows a code');
  await installMocks(page, 'dark');
  await page.route('**/api/stream', route => route.fulfill({status: 401, json: {code: 'signed_out', message: '请先登录'}}));
  await page.route('**/api/login/ticket', route => route.fulfill({status: 404, json: {code: 'gone', message: '二维码已失效'}}));
  await page.emulateMedia({colorScheme: 'dark'});
  await page.goto('/');
  const again = page.getByRole('button', {name: '刷新'});
  await expect(again).toBeVisible();
  await expect(page.locator('.qr')).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await page.screenshot({path: path.join(SHOTS_DIR, `${info.project.name}-login-over.png`)});
  await again.click();
  await expect(page.getByRole('img', {name: '二维码'})).toBeVisible();
});
test('5g. the camera is refused', async ({page}, info) => {
  await setup(page, info);
  await page.addInitScript(() => { navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('no', 'NotAllowedError')); });
  await page.goto('/scan');
  await expect(page.getByText('未获得相机权限')).toBeVisible();
  await page.screenshot({path: path.join(SHOTS_DIR, `${info.project.name}-scan-refused.png`)});
});

test('6. market: browse, external indexes & admin reports tabs', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/components/market');
  await expectPageTitle(page, '插件市场');
  await expect(page.getByRole('main').getByText('任务看板')).toBeVisible();
  await expect(page.getByRole('main').getByText('专注计时器')).toBeVisible();
  await checkPage(page, info, 'market-browse', guards);

  await page.getByRole('button', {name: '外部索引'}).click();
  await expect(page.getByText('团队内部插件源')).toBeVisible();
  await checkPage(page, info, 'market-indexes', guards);

  await page.getByRole('button', {name: '举报管理'}).click();
  await expect(page.getByText('建议核实外部域名 api.example.com 的用途说明。')).toBeVisible();
  await expect(page.getByRole('button', {name: '忽略', exact: true})).toBeVisible();
  await expect(page.getByRole('button', {name: '下架', exact: true})).toBeVisible();
  await expect(page.getByRole('button', {name: '停用', exact: true})).toBeVisible();
  await checkPage(page, info, 'market-reports', guards);
});

test('7a. who I am, what friends see of it, and the account', async ({page}, info) => {
  const guards = await setup(page, info), saved = () => page.waitForRequest(r => r.url().endsWith('/api/me') && r.method() === 'PATCH');
  await page.goto('/me');
  await checkPage(page, info, 'me', guards);
  await page.goto('/me/profile');
  await expect(page.getByText('好友可见')).toBeVisible();
  await checkPage(page, info, 'profile', guards);
  await page.getByRole('button', {name: '修改名称'}).click();
  const name = saved();
  await page.getByRole('dialog', {name: '昵称'}).getByRole('textbox').fill('小远');
  await page.getByRole('button', {name: '保存'}).click();
  expect((await name).postDataJSON()).toEqual({display_name: '小远'});
  await page.getByRole('button', {name: '个人简介'}).click();
  const about = saved();
  await page.getByRole('dialog', {name: '个人简介'}).getByRole('textbox').fill('喜欢徒步和摄影');
  await page.getByRole('button', {name: '保存'}).click();
  expect((await about).postDataJSON()).toEqual({about: '喜欢徒步和摄影'});
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.waitForTimeout(300);   // the way back of the popup is over
  // How my Bots call me, and what they all shall know: nobody else sees it.
  await page.getByRole('button', {name: /个人偏好/}).click();
  await page.getByRole('textbox', {name: '个人偏好'}).fill('回复先说结论');
  await expect(page.getByText('仅 Bot 可见，不用于群聊。')).toBeVisible();
  await checkPage(page, info, 'profile-wishes', guards);
  const wishes = page.waitForRequest(r => r.url().endsWith('/me') && r.method() === 'PATCH');
  await page.getByRole('button', {name: '保存'}).click();
  expect((await wishes).postDataJSON()).toEqual({wishes: '回复先说结论'});
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.waitForTimeout(300);
  await page.goto('/me/account');
  await expectPageTitle(page, '账户与安全');
  for (const text of ['账户名', '修改密码', '登录设备', '数据导出', '退出登录', '注销账户']) await expect(page.getByText(text, {exact: true})).toBeVisible();
  await checkPage(page, info, 'account', guards);
  await page.goto('/me/look');
  await expect(page.getByText('字号', {exact: true})).toBeVisible();
  await checkPage(page, info, 'look', guards);
  await page.goto('/person/u_bob');
  await expect(page.getByText('做预约系统的，周末爬山')).toBeVisible();
  await checkPage(page, info, 'person', guards);
});

const WAITS = {run_id: 'r_t3', pos: 0, body: {kind: 'ask', about: 'permission', title: 'npm test login', detail: 'npm test login', tool: 'execute', paths: [], diffs: [], closed: false, fields: null, options: [{id: 'y', name: '允许', kind: 'allow_once'}, {id: 'n', name: '拒绝', kind: 'reject_once'}]}} as const;
const BUSY = [{...USER_NEWS, reset: false, prefs: TOPIC_PREFS} as News, FIRST_TOPIC, ...TOPICS.map(t => (t.id === 'c0_3' ? {...t, parts: [WAITS]} as unknown as News : t))];
test('8. everything that waits for me is answered in one place', async ({page}, info) => {
  await page.clock.setFixedTime(NOW + MIN);
  const guards = await setup(page, info, BUSY);
  await page.goto('/waiting');
  const ask = page.getByRole('region', {name: '运行一条命令'}), pack = page.getByRole('region', {name: 'release-check'}), note = page.getByRole('region', {name: /修改代码前/});
  await expect(ask).toContainText('npm test login');
  await expect(ask).toContainText('升级测试库');
  await expect(pack).toContainText('添加到能力包');
  await expect(note).toContainText('添加到个人偏好');
  await expect(page.getByRole('region', {name: '测试环境每晚重置'})).toContainText('添加到群简介，产品开发群');
  await checkPage(page, info, 'waiting', guards);
  const said = page.waitForRequest(r => r.url().endsWith('/runs/r_t3/answers/0'));
  await ask.getByRole('button', {name: '允许', exact: true}).click();
  expect((await said).postDataJSON()).toEqual({option: 'y'});
  const added = page.waitForRequest(r => r.url().endsWith('/memories/mem_pending/confirm'));
  await note.getByRole('button', {name: '添加'}).click();
  await added;
  await pack.getByRole('button', {name: '查看'}).click();
  await expect(page).toHaveURL(/\/me\/abilities\//);
});
test('8a. what goes on today stands beside the list while no chat is open', async ({page}, info) => {
  test.skip(!info.project.name.startsWith('desktop'), 'a phone shows the list alone');
  await page.clock.setFixedTime(NOW + MIN);
  const guards = await setup(page, info, BUSY);
  await page.goto('/');
  const today = page.locator('.today');
  await expect(today.locator('.label')).toHaveText(['待处理', '正在处理', '今日完成']);
  await expect(today.getByRole('link', {name: '修复登录超时'})).toBeVisible();
  await checkPage(page, info, 'today', guards);
  const said = page.waitForRequest(r => r.url().endsWith('/runs/r_t3/answers/0'));
  await today.getByRole('button', {name: '拒绝'}).first().click();
  expect((await said).postDataJSON()).toEqual({option: 'n'});
  await page.setViewportSize({width: 1000, height: 800});
  await checkPage(page, info, 'today-1000', guards);
});
test('8b. topics by day, and found by name and by what was said', async ({page}, info) => {
  await page.clock.setFixedTime(NOW + MIN);
  const guards = await setup(page, info, BUSY);
  await page.goto('/bot/b_dev/topics');
  await expect(page.locator('.page .label')).toHaveText(['今天', '最近 7 天']);
  await checkPage(page, info, 'topics-page', guards);
  const asked = page.waitForRequest(r => r.url().endsWith('/api/search'));
  await page.getByRole('searchbox', {name: '搜索话题'}).fill('接口');
  expect((await asked).postDataJSON()).toMatchObject({kind: 'messages', text: '接口', chat_id: 'c_direct_bot', topics: true});
  await expect(page.locator('.page .label')).toHaveText(['话题', '聊天内容']);
  await expect(page.locator('.page').getByRole('link', {name: '整理接口文档'})).toBeVisible();
  await checkPage(page, info, 'topics-search', guards);
});
test('8c. the search finds settings too', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/');
  await page.getByRole('button', {name: '搜索'}).click();
  const box = page.getByRole('dialog');
  await box.getByRole('searchbox').fill('睡眠');
  await expect(box.getByRole('button', {name: '防止睡眠'}).first()).toBeVisible();
  await checkPage(page, info, 'search-settings', guards);
  await box.getByRole('searchbox').fill('密码');
  await box.getByRole('button', {name: '修改密码'}).click();
  await expect(page).toHaveURL(/\/me\/account$/);
});

test('7. account: export, logins & /me/notifications', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/me/account/export');
  await expectPageTitle(page, '数据导出');
  await expect(page.getByText('数据已准备好')).toBeVisible();
  await expect(page.getByRole('button', {name: '下载 ZIP'})).toBeVisible();
  await checkPage(page, info, 'account-export', guards);

  await page.goto('/me/account/logins');
  await expectPageTitle(page, '登录设备');
  await expect(page.getByText('Edge · Windows')).toBeVisible();
  await expect(page.getByText('iPhone 16 Pro')).toBeVisible();
  await expect(page.getByText('退出其他全部设备')).toBeVisible();
  await checkPage(page, info, 'account-logins', guards);

  await page.goto('/me/notifications');
  await expectPageTitle(page, '通知');
  await expect(page.getByText('推送通道')).toBeVisible();
  await expect(page.getByText('网页', {exact: true})).toBeVisible();
  await expect(page.getByText('苹果')).toBeVisible();
  await expect(page.getByText('华为')).toBeVisible();
  await expect(page.getByText('小米')).toBeVisible();
  await checkPage(page, info, 'account-notifications', guards);
});

test('sign in and register: both buttons, a pasted invitation, and the app keeps the login it is given', async ({page}, info) => {
  await page.addInitScript(() => Object.assign(window, {Capacitor: {isNativePlatform: () => true, getPlatform: () => 'android'}}));
  const guards = await setup(page, info);
  let login = '';
  await page.route('**/api/stream', route => (login = route.request().headers().authorization ?? '') ? route.abort() : route.fulfill({status: 401, json: {code: 'signed_out', message: '请先登录'}}));
  await page.goto('/');
  await page.getByRole('button', {name: '登录'}).click();
  await expect(page.getByRole('alert')).toHaveText('请输入账户名');
  const middle = await page.getByRole('heading', {name: '繁星'}).evaluate(el => { const box = el.getBoundingClientRect(); return Math.abs(box.left + box.width / 2 - innerWidth / 2); });
  expect(middle).toBeLessThan(1);

  await page.getByText('注册', {exact: true}).click();
  let asked: unknown;
  await page.route('**/api/join/aB3x9', route => { asked = route.request().postDataJSON(); return route.fulfill({json: {token: 'given', expires_at: 1}}); });
  await page.getByLabel('邀请码或邀请链接').fill('小雨邀请你来繁星：https://a.example/join/aB3x9');
  await page.getByLabel('昵称', {exact: true}).fill('阿远');
  await page.getByLabel(/^账户名/).fill('yuan');
  await page.getByLabel(/^密码/).fill('123456');
  await page.getByRole('button', {name: '注册'}).click();
  await expect.poll(() => login).toBe('Bearer given');
  expect(asked).toEqual({display_name: '阿远', username: 'yuan', password: '123456'});
  expect(guards.pageErrors).toEqual([]);
});

test('late: what waited for the computer for hours is asked about first', async ({page}, info) => {
  const now = Date.now(), H = 3_600_000;
  const said = (seq: number, by: string, text: string, ago: number) => ({id: `m_l${seq}`, seq, sender_kind: 'user' as const, sender_id: by, parts: [{kind: 'text' as const, text}], created_at: now - ago * H, recalled: false});
  const due = (seq: number, by: string) => ({message_id: `m_l${seq}`, bot_id: 'b_dev', turn: 0, seq, root_id: `m_l${seq}`, hop: 0, via: 'user' as const, session_id: 's_l', requested_by: by, dropped: false, hurry: false, late: true});
  const news = {...GROUP_CHAT, rev: 9, last_seq: 7, messages: [...GROUP_CHAT.messages.map(m => ({...m, created_at: m.created_at - 24 * H})), said(4, 'u_me', '@星河 把登录页的超时改成 10 秒', 17.2), said(5, 'u_me', '@星河 顺便看下 Safari 的样式', 17), said(6, 'u_bob', '@星河 接口文档更新一下', 16.5), said(7, 'u_me', '早，先不急', 0.01)], dues: [due(4, 'u_me'), due(5, 'u_me'), due(6, 'u_bob')]};
  const guards = await setup(page, info, [news as unknown as News]);
  await page.goto('/chat/c_group');
  await expect(page.getByText('2 条消息已等待 17 小时')).toBeVisible();
  await expect(page.getByText('老周的 1 条消息已等待 16 小时')).toBeVisible();
  // Only who asked decides.
  await expect(page.getByRole('button', {name: '继续处理'})).toHaveCount(1);
  await checkPage(page, info, 'late', guards);
  const sent: unknown[] = [];
  await page.route('**/api/chats/c_group/late', route => { sent.push(route.request().postDataJSON()); return route.fulfill({json: {}}); });
  await page.getByRole('button', {name: '不处理'}).click();
  await expect.poll(() => sent).toEqual([{go_on: false}]);
  await page.getByRole('button', {name: '继续处理'}).click();
  await expect.poll(() => sent).toEqual([{go_on: false}, {go_on: true}]);
});

test('group: its card shows everybody, and only the owner puts out', async ({page}, info) => {
  const dev = GROUP_CHAT.bots[0], more = Array.from({length: 9}, (_, k) => ({...dev, id: `b_x${k}`, name: `助手 ${k + 1}`, shape: k % 8, color: k}));
  const guards = await setup(page, info, [{...GROUP_CHAT, last_seq: 4, messages: [...GROUP_CHAT.messages, {id: 'm_g4', seq: 4, sender_kind: 'bot', sender_id: 'b_dev', parts: [{kind: 'text', text: '收到，我按新字段验证。'}], created_at: Date.now() - 60_000, recalled: false}]} as unknown as News]);
  const show = async () => { await page.goto('/chat/c_group'); await page.getByRole('button', {name: '产品开发群的资料'}).click(); await expect(crew.getByText('添加', {exact: true})).toBeVisible(); };
  const crew = page.locator('.crew');
  await page.goto('/chat/c_group');
  await expect(page.locator('.msgs .tagged')).toHaveText('负责人');
  await checkPage(page, info, 'group-tag', guards);
  await show();
  await expect(crew.locator('.n')).toHaveText(['我', '星河', '老周', /./, '添加', '移出']);
  await expect(crew.locator('.mark')).toHaveText(['群主', '负责人']);
  await checkPage(page, info, 'group-card', guards);
  const pinned = page.waitForRequest(r => r.method() === 'PATCH' && r.url().endsWith('/chats/c_group'));
  const pin = page.getByRole('switch', {name: '置顶'}), was = await pin.isChecked();
  await pin.click();
  expect((await pinned).postDataJSON()).toEqual({pinned: !was});
  await crew.getByText('移出', {exact: true}).click();
  await page.route('**/api/groups/c_group/members/user/u_bob', route => route.fulfill({json: {}}));
  const gone = page.waitForRequest(r => r.method() === 'DELETE');
  await page.getByRole('button', {name: '移出老周'}).click();
  await checkPage(page, info, 'group-remove', guards);
  await page.getByRole('alertdialog').getByRole('button', {name: '移出', exact: true}).click();
  expect((await gone).url()).toContain('/groups/c_group/members/user/u_bob');
  await page.goto('/chat/c_group/settings');
  await expect(page.getByText('仅群主可管理插件')).toBeVisible();
  await checkPage(page, info, 'group-settings', guards);

  // Somebody else's, with many in it.
  await page.goto('about:blank');   // or the page that is open asks the server while nobody answers for it
  await page.unrouteAll({behavior: 'ignoreErrors'});
  const many = {...GROUP_CHAT, owner_id: 'u_bob', group: {...GROUP_CHAT.group!, coordinator_id: 'b_dev'}, bots: [...GROUP_CHAT.bots, ...more], members: [...GROUP_CHAT.members, ...more.map(b => ({kind: 'bot' as const, id: b.id, nickname: null, left: false}))]};
  const again = await setup(page, info, [many as unknown as News]);
  await show();
  await expect(crew.locator('.n')).toHaveCount(10);
  await expect(crew.locator('.n').first()).toHaveText('老周');
  await expect(crew.getByText('移出', {exact: true})).toHaveCount(0);
  await checkPage(page, info, 'group-card-many', again);
  await crew.getByText('全部成员').click();
  await expect(crew.locator('.n')).toHaveCount(14);
  await page.goto('/chat/c_group/settings');
  await expect(page.getByText('退出群聊')).toBeVisible();
  // Only what is one's own is a switch: muted and pinned.
  await expect(page.locator('.row', {hasText: '仅群主可管理插件'})).toContainText('关闭');
  await expect(page.getByRole('switch', {name: '仅群主可管理插件'})).toHaveCount(0);
  await expect(page.getByRole('switch', {name: '独立分支'})).toHaveCount(0);
  await expect(page.getByText('删除群聊')).toHaveCount(0);
  await checkPage(page, info, 'group-settings-member', again);
});

test('at: a name in the list is taken, on a phone too', async ({page}, info) => {
  const phone = info.project.name.startsWith('mobile'), dev = GROUP_CHAT.bots[0], more = Array.from({length: 9}, (_, k) => ({...dev, id: `b_x${k}`, name: `助手 ${k + 1}`}));
  const many = {...GROUP_CHAT, bots: [...GROUP_CHAT.bots, ...more], members: [...GROUP_CHAT.members, ...more.map(b => ({kind: 'bot' as const, id: b.id, nickname: null, left: false}))]};
  const guards = await setup(page, info, [many as unknown as News]);
  await page.goto('/chat/c_group');
  const box = page.getByRole('textbox', {name: '发消息'}), press = (l: Locator) => (phone ? l.tap() : l.click());
  // What a keyboard leaves of a phone.
  if (phone) await page.setViewportSize({width: page.viewportSize()!.width, height: 340});
  await press(box);
  await page.keyboard.type('@');
  const first = page.getByRole('option', {name: '星河'}), list = page.getByRole('listbox');
  await expect(first).toBeInViewport({ratio: 1});
  const [top, head] = [(await list.boundingBox())!.y, (await page.locator('section > .hd').boundingBox())!];
  expect(top).toBeGreaterThanOrEqual(head.y + head.height);
  await checkPage(page, info, 'mention', guards);
  // The list keeps its place while the chat goes on.
  const rows = list.locator('> div').first();
  await rows.evaluate(el => { el.scrollTop = 120; });
  await page.evaluate(() => dispatchEvent(new Event('offline')));
  await page.waitForTimeout(300);
  expect(await rows.evaluate(el => el.scrollTop)).toBe(120);
  // An iPhone takes the cursor away between the touch and the click.
  await page.evaluate(() => document.addEventListener('pointerup', () => (document.activeElement as HTMLElement | null)?.blur(), {capture: true, once: true}));
  await press(page.getByRole('option', {name: '助手 7'}));
  await expect(box).toHaveValue('@助手 7 ');
  await expect(list).toHaveCount(0);
  // A press elsewhere closes it and takes nobody.
  await page.keyboard.type('@');
  await expect(list).toBeVisible();
  await page.locator('section > .hd').click({position: {x: 2, y: 2}});
  await expect(list).toHaveCount(0);
  await expect(box).toHaveValue('@助手 7 @');
});

test('at: a Bot that does nothing for members is marked and cannot be taken', async ({page}, info) => {
  const shut = {...GROUP_CHAT, bots: GROUP_CHAT.bots.map(b => (b.id === 'b_dev' ? {...b, owner_id: 'u_bob', harness: {...b.harness, rooms: false, ranges: false}} : b))};
  const guards = await setup(page, info, [shut as unknown as News]);
  await page.goto('/chat/c_group');
  const box = page.getByRole('textbox', {name: '发消息'}), row = page.getByRole('option', {name: '星河'});
  await box.click();
  await page.keyboard.type('@');
  await expect(row).toContainText('暂不支持');
  await expect(row).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByRole('option').first()).not.toContainText('星河');
  await expect(page.getByRole('option', {name: '所有 Bot'})).toContainText(`${GROUP_CHAT.bots.length - 1} 个`);
  await checkPage(page, info, 'mention-shut', guards);
  await row.click({force: true});
  await expect(box).toHaveValue('@');
  // The keys go past it.
  await page.keyboard.press('Enter');
  await expect(box).not.toHaveValue(/星河/);
  await expect(box).toHaveValue(/@\S+ /);
});

test('a slash offers what fan and the program can do', async ({page}, info) => {
  const guards = await setup(page, info);
  await page.goto('/chat/c_direct_bot');
  const box = page.getByRole('textbox', {name: '发消息'}), list = page.getByRole('listbox'), offers = list.getByRole('option');
  await box.pressSequentially('/');
  await expect(offers).toHaveCount(6);
  await expect(list).toContainText('繁星');
  await expect(list).toContainText('电脑上的程序');
  await expect(offers.last()).toContainText('/unslop');
  await checkPage(page, info, 'slash', guards);
  await box.pressSequentially('rev');
  await expect(offers).toHaveCount(1);
  await box.press('Enter');
  await expect(box).toHaveValue('/review ');
  await expect(list).toHaveCount(0);
  await box.fill('');
  // One of fan's own is done at once and never sent, also when it is found by its other name.
  const made = page.waitForRequest(r => r.url().endsWith('/bots/b_dev/compact'));
  await box.pressSequentially('/compact');
  await expect(offers.first()).toContainText('/压缩');
  await offers.first().click();
  await made;
  await expect(box).toHaveValue('');
  // Elsewhere in a text it is only a character.
  await box.pressSequentially('看 /rev');
  await expect(list).toHaveCount(0);
  await box.fill('/review 只看登录');
  const sent = page.waitForRequest(r => r.url().endsWith('/messages') && r.method() === 'POST');
  await page.getByRole('button', {name: '发送'}).click();
  expect(JSON.stringify((await sent).postDataJSON())).toContain('/review 只看登录');
  // In a group behind the Bot of mine that is to do it.
  await page.goto('/chat/c_group');
  await box.pressSequentially('/');
  await expect(list).toHaveCount(0);
  await box.fill('@星河 ');
  await box.pressSequentially('/in');
  await expect(offers).toHaveCount(1);
  await offers.first().click();
  await expect(box).toHaveValue('@星河 /init ');
});

test('what is in the context, told by the program or estimated', async ({page}, info) => {
  const guards = await setup(page, info, [{...USER_NEWS, reset: false, prefs: TOPIC_PREFS} as News, ...TOPICS]), box = page.getByRole('dialog', {name: /^(上下文|Skill)/});
  const look = async () => { await page.getByRole('button', {name: '额度和上下文'}).click(); await page.locator('.menu').getByRole('button', {name: /^上下文/}).click(); await expect(page.locator('.menu')).toHaveCount(0); };
  await page.goto('/chat/c_direct_bot');
  await look();
  await expect(box.locator('.row .t')).toHaveText(['对话', '工具', '工具结果', 'Skill', '系统提示和人设', '剩余']);
  await expect(box.getByText('84K / 200K')).toBeVisible();
  await expect(box.getByText('42%', {exact: true})).toBeVisible();
  await expect(box.locator('.row').last()).toContainText('116K58.0%');
  await expect(box.getByText('约')).toHaveCount(0);
  // Each kind has a colour of its own.
  expect(new Set(await box.locator('.row .rounded-full').evaluateAll(dots => dots.map(d => getComputedStyle(d).backgroundColor))).size).toBe(6);
  await checkPage(page, info, 'contents', guards);
  await box.getByRole('button', {name: 'Skill'}).click();
  await expect(box.locator('.row')).toHaveCount(21);
  await expect(box.locator('.row').last()).toContainText('其他 5 个');
  await box.locator('.row').first().scrollIntoViewIfNeeded();
  await checkPage(page, info, 'contents-inside', guards);
  await box.getByRole('button', {name: '返回'}).click();
  await expect(box.getByText('84K / 200K')).toBeVisible();
  await page.goto('/chat/c0_2');
  await look();
  await expect(box.locator('.row').first()).toContainText('约 41K');
  await expect(box.getByText('分项是估算')).toBeVisible();
  await checkPage(page, info, 'contents-estimated', guards);
});

test('a context made shorter by hand leaves a line with the way back', async ({page}, info) => {
  const slot = {...DIRECT_BOT_CHAT.slots[0], session_id: 's_new', previous_id: 's_direct_dev', fresh: true, goes_on: true, context: null}, line = (n: number, by: string, much: object = {}) => ({id: `m_c${n}`, seq: n, sender_kind: 'system', sender_id: null, parts: [{kind: 'event', event: 'compacted', by, who: [], text: '', ...much}], created_at: NOW - MIN, recalled: false});
  const guards = await setup(page, info, [{...DIRECT_BOT_CHAT, last_seq: 4, slots: [slot], messages: [...DIRECT_BOT_CHAT.messages, line(3, 'b_dev', {before: 235_000, after: 43_000}), line(4, 'u_me')]} as unknown as News]);
  await page.goto('/chat/c_direct_bot');
  await expect(page.locator('.msgs').getByText('上下文已自动压缩，235K → 43K')).toBeVisible();
  await checkPage(page, info, 'compacted', guards);
  const back = page.waitForRequest(r => r.url().endsWith('/bots/b_dev/session') && r.method() === 'PUT');
  await page.getByRole('button', {name: '撤销', exact: true}).click();
  expect((await back).postDataJSON()).toEqual({id: 's_direct_dev'});
});

test('model, how full a context may get and making it shorter belong to one topic', async ({page}, info) => {
  const guards = await setup(page, info, [{...USER_NEWS, reset: false, prefs: TOPIC_PREFS} as News, FIRST_TOPIC, ...TOPICS]);
  await page.goto('/chat/c0_2');
  await page.getByRole('button', {name: '额度和上下文'}).click();
  const topicBot = '/chats/c0_2/bots/b_dev', asked = (end: string, method: string) => page.waitForRequest(r => r.url().endsWith(topicBot + end) && r.method() === method);
  // What it may do here is changed at the same place.
  await page.locator('.menu').getByRole('button', {name: /^操作权限/}).click();
  await expect(page.getByRole('dialog', {name: '操作权限'})).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await checkPage(page, info, 'gauge', guards);
  const pressed = asked('/compact', 'POST');
  await page.locator('.menu').getByRole('button', {name: '压缩', exact: true}).click();
  await pressed;
  await page.locator('.menu').getByRole('button', {name: /^自动压缩/}).click();
  const auto = page.getByRole('dialog', {name: '自动压缩'});
  // Numbers, and only those the model can hold (200K); the default stays close to its limit.
  await expect(auto.locator('.row .t')).toHaveText(['100K', '其他数值', '接近上限时（默认）']);
  await expect(page.locator('.menu')).toHaveCount(0);
  await checkPage(page, info, 'compact-at', guards);
  const chosen = asked('', 'PATCH');
  await auto.getByRole('button', {name: '其他数值'}).click();
  const number = page.getByRole('dialog', {name: '自动压缩'}), field = number.getByRole('textbox', {name: '自动压缩'}), save = number.getByRole('button', {name: '保存'});
  await expect(number.getByText('50 到 190，模型上限 200K')).toBeVisible();
  for (const [text, fits] of [['40', false], ['195', false], ['15x0', true]] as const) { await field.fill(text); await expect(save).toBeEnabled({enabled: fits}); }
  await expect(field).toHaveValue('150');
  await checkPage(page, info, 'compact-number', guards);
  await save.click();
  expect((await chosen).postDataJSON()).toEqual({context_limit: 150_000});
  await expect(auto).toHaveCount(0);
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await page.locator('.menu').getByRole('button', {name: /^当前模型/}).click();
  const model = page.getByRole('dialog', {name: '当前模型'}), usual = asked('', 'PATCH');
  await expect(page.locator('.menu')).toHaveCount(0);
  await checkPage(page, info, 'topic-model', guards);
  // What the Bot uses anyway is not kept for the topic: it goes on following the Bot.
  await model.getByRole('button', {name: 'GPT-5 Codex'}).click();
  expect((await usual).postDataJSON()).toEqual({model: null});
  await page.keyboard.press('Escape');
  await expect(model).toHaveCount(0);
});

test('topics: listed below their Bot, opened, folded, begun and deleted', async ({page}, info) => {
  const guards = await setup(page, info, [{...USER_NEWS, reset: false, prefs: TOPIC_PREFS} as News, {...FIRST_TOPIC, messages: FIRST_TOPIC.messages.map(m => ({...m, created_at: NOW}))}, ...TOPICS]);   // where something was said last
  await page.goto('/');
  const row = (name: string) => page.locator('.kids').getByRole('link', {name, exact: true});
  // Folded away until asked for; what is at work, waits for an answer or has something new stays in sight.
  await expect(page.locator('.kids').getByText('工作中')).toBeVisible();
  await expect(page.locator('.kids .row')).toHaveCount(2);
  await expect(page.getByRole('button', {name: '全部话题'})).toHaveCount(0);
  await expect(page.locator('.kids').getByLabel('未读')).toHaveCount(1);
  await checkPage(page, info, 'topics-folded', guards);
  // One topic is handed over, all of it.
  await hold(page, row('整理接口文档'), info);
  await expect(page.getByRole('menuitem', {name: '压缩上下文'})).toHaveCount(0);   // that is in the chat itself
  await checkPage(page, info, 'topic-menu', guards);
  await page.getByRole('menuitem', {name: '转交给其他 Bot'}).click();
  const over = page.getByRole('dialog', {name: '转交“整理接口文档”'});
  await expect(over.getByRole('button', {name: '全部'})).toHaveAttribute('aria-pressed', 'true');
  await checkPage(page, info, 'topic-handover', guards);
  const sent = page.waitForRequest(r => r.url().endsWith('/handover') && r.method() === 'POST');
  await over.getByRole('button', {name: '转交', exact: true}).click();
  const what = await sent;
  expect(what.url()).toContain('/chats/c0_2/');
  expect(what.postDataJSON()).toMatchObject({messages: 400, changes: true});
  await expect(over).toHaveCount(0);
  await page.goto('/');
  await page.getByRole('button', {name: '展开话题'}).click();
  await expect(row('修复登录超时')).toBeVisible();
  await expect(page.locator('.kids .row')).toHaveCount(6);   // the first five, the one the row tells about among them, and the way to the rest
  await expect(page.locator('.kids').getByText('工作中')).toBeVisible();
  await expect(page.locator('.kids').getByText('待确认')).toBeVisible();
  await expect(page.locator('.kids').getByLabel('未读')).toHaveCount(1);
  await page.getByRole('button', {name: '全部话题'}).click();
  await expect(row('调查内存占用')).toBeVisible();
  await checkPage(page, info, 'topics-list', guards);
  await page.getByRole('button', {name: '收起', exact: true}).click();
  await page.getByRole('button', {name: '收起话题'}).click();
  await expect(page.locator('.kids .row')).toHaveCount(2);
  await page.reload();
  await page.getByRole('button', {name: '展开话题'}).click();
  await page.reload();
  await expect(page.getByRole('button', {name: '收起话题'})).toBeVisible();   // unfolded by hand, it stays so
  await row('修复登录超时').click();
  await expect(page.getByRole('button', {name: '修复登录超时的资料'})).toContainText('星河，');
  await expect(page.getByText('从“星河”的聊天分出，带上了之前的内容')).toBeVisible();
  await checkPage(page, info, 'topics-chat', guards);
  // What is left and how full it is, at the top.
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await expect(page.locator('.menu')).toContainText('每日剩余 0%');
  await expect(page.locator('.menu')).toContainText('上下文');
  await expect(page.locator('.menu')).toHaveCSS('opacity', '1');
  await checkPage(page, info, 'gauge', guards);
  await expect(page.locator('.menu').getByRole('button', {name: '压缩', exact: true})).toBeDisabled();   // it is at work
  await page.keyboard.press('Escape');
  await expect(page.locator('.menu')).toHaveCount(0);
  // The plugins are those of the Bot, with a link that leads back here.
  if (info.project.name.startsWith('mobile')) await page.getByRole('button', {name: '插件', exact: true}).click();
  await expect(page.getByRole('button', {name: '待办', exact: true}).last()).toBeVisible();
  if (info.project.name.startsWith('mobile')) await page.goBack();
  // All of them, from the page of the Bot.
  const here = page.url();
  await page.goto('/bot/b_dev');
  await page.getByRole('link', {name: /^话题/}).click();
  await expect(page.locator('main .card .row, .card .row').filter({hasText: '调查内存占用'}).last()).toBeVisible();
  await checkPage(page, info, 'bot-topics', guards);
  await page.goBack();
  await checkPage(page, info, 'bot-with-topics', guards);
  await page.goto(here);
  const made = page.waitForRequest(r => r.url().endsWith('/topics') && r.method() === 'POST');
  await page.locator('.msgs').getByText('登录页等 30 秒').click({button: 'right'});
  await page.getByRole('menuitem', {name: '从这里分支'}).click();
  expect((await made).postDataJSON()).toEqual({message_id: 'm_t1_1'});
  await expect(page).toHaveURL(/c0_2$/);
  await page.getByRole('button', {name: '添加', exact: true}).first().click();
  await expect(page.getByRole('menuitem', {name: '新话题'})).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByRole('button', {name: '整理接口文档的资料'}).click();
  await page.getByRole('button', {name: '更多', exact: true}).last().click();
  await page.getByRole('menuitem', {name: '删除话题'}).click();
  await page.getByRole('button', {name: '删除', exact: true}).click();
  await expect(page).toHaveURL(/c0_3$/);   // the one the row of the Bot opens
});

test('topics: the row of the Bot is the one that waits, else works, else was spoken in last', async ({page}, info) => {
  const phone = info.project.name.startsWith('mobile'), guards = await setup(page, info, [{...USER_NEWS, reset: false, prefs: TOPIC_PREFS} as News, FIRST_TOPIC, ...TOPICS]);
  const kid = (name: string) => page.locator('.kids').getByRole('link', {name, exact: true}), bot = page.locator('.chatrow').getByRole('link', {name: '星河', exact: true}), row = page.locator('.chatrow .row').filter({has: page.getByRole('link', {name: '星河', exact: true})});
  await page.goto('/');
  await expect(bot).toHaveAttribute('href', '/chat/c0_3');
  await expect(row).toContainText('待确认');
  await expect(kid('升级测试库')).toHaveCount(0);   // the row stands for it; unfolded it is named as well
  await page.getByRole('button', {name: '展开话题'}).click();
  await hold(page, kid('整理接口文档'), info);
  await expect(page.getByRole('menuitem', {name: '重命名'})).toBeVisible();
  await expect(page.getByRole('menuitem', {name: '设为主话题'})).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.locator('.menu')).toHaveCount(0);
  // Which one would it be? They are deleted one by one, not with the row.
  await hold(page, bot, info);
  await expect(page.getByRole('menuitem', {name: '归档 Bot'})).toBeVisible();
  await expect(page.getByRole('menuitem', {name: '删除聊天'})).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.locator('.menu')).toHaveCount(0);
  await expect(kid('三千元手机选购')).toBeVisible();
  await checkPage(page, info, 'last-topic', guards);
  // The first chat is one among them, deleted like the others.
  await kid('三千元手机选购').click();
  await expect(page.getByRole('button', {name: '三千元手机选购的资料'})).toContainText('星河');
  if (phone) await page.goBack();
  await hold(page, kid('三千元手机选购'), info);
  await expect(page.getByRole('menuitem', {name: '免打扰'})).toHaveCount(0);
  const gone = page.waitForRequest(r => r.url().endsWith('/chats/c_direct_bot') && r.method() === 'DELETE');
  await page.getByRole('menuitem', {name: '删除话题'}).click();
  await page.getByRole('button', {name: '删除', exact: true}).click();
  await gone;
  await bot.click();
  await expect(page.getByRole('button', {name: '升级测试库的资料'})).toContainText('星河');
  await page.goto('/bot/b_dev/topics');
  const all = page.locator('.page .row');
  await expect(all).toHaveCount(8);
  await expect(all.first()).toContainText('升级测试库');
  await expect(page.getByText('主话题')).toHaveCount(0);
  await checkPage(page, info, 'last-topic-all', guards);
});

/** Three pages with Chinese words in a font that is not part of the file. */
function threePages() {
  const words = (n: number) => { const hex = [...`第${n}页 你好`].map(c => c.charCodeAt(0).toString(16).padStart(4, '0')).join(''), text = `BT /F 48 Tf 60 700 Td <${hex}> Tj ET 0 0 0 rg 60 640 300 8 re f`; return `<</Length ${text.length}>>stream\n${text}\nendstream`; };
  const objects = ['<</Type/Catalog/Pages 2 0 R>>', '<</Type/Pages/Count 3/Kids[3 0 R 4 0 R 5 0 R]>>', ...[6, 7, 8].map(c => `<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F 9 0 R>>>>/Contents ${c} 0 R>>`), ...[1, 2, 3].map(words),
    '<</Type/Font/Subtype/Type0/BaseFont/STSong-Light/Encoding/UniGB-UCS2-H/DescendantFonts[10 0 R]>>', '<</Type/Font/Subtype/CIDFontType0/BaseFont/STSong-Light/CIDSystemInfo<</Registry(Adobe)/Ordering(GB1)/Supplement 2>>/FontDescriptor 11 0 R>>',
    '<</Type/FontDescriptor/FontName/STSong-Light/Flags 6/FontBBox[-25 -254 1000 880]/ItalicAngle 0/Ascent 880/Descent -120/CapHeight 880/StemV 93>>'];
  let out = '%PDF-1.4\n';
  const at = objects.map((o, k) => { const here = out.length; out += `${k + 1} 0 obj${o}endobj\n`; return here; }), end = out.length;
  return Buffer.from(`${out}xref\n0 ${at.length + 1}\n0000000000 65535 f \n${at.map(n => `${String(n).padStart(10, '0')} 00000 n \n`).join('')}trailer<</Size ${at.length + 1}/Root 1 0 R>>\nstartxref\n${end}\n%%EOF`, 'latin1');
}
test('pdf: read in the page, every page of it', async ({page}, info) => {
  const file = {kind: 'file' as const, id: 'f_pdf', name: '说明书.pdf', mime: 'application/pdf', size: 1800, width: null, height: null}, last = GROUP_CHAT.messages.at(-1)!;
  const guards = await setup(page, info, [{...GROUP_CHAT, last_seq: 4, messages: [...GROUP_CHAT.messages, {...last, id: 'm_pdf', seq: 4, parts: [file]}]} as unknown as News]);
  await page.route('**/api/files/f_pdf*', route => route.fulfill({contentType: 'application/pdf', body: threePages()}));
  await page.goto('/chat/c_group');
  await page.getByRole('button', {name: '打开 说明书.pdf'}).click();
  const box = page.getByRole('dialog', {name: '说明书.pdf'}), sheet = (n: number) => box.getByRole('img', {name: `第 ${n} 页`});
  const inked = (n: number) => sheet(n).evaluate(el => { const c = (el.querySelector('canvas') ?? el) as HTMLCanvasElement, {data} = c.getContext('2d')!.getImageData(0, 0, c.width, Math.round(c.height * .16)); let dark = 0; for (let k = 0; k < data.length; k += 4) if (data[k + 3] > 200 && data[k] < 100) dark++; return dark; });
  await expect.poll(() => inked(1).catch(() => 0)).toBeGreaterThan(200);   // the words, above the line
  await checkPage(page, info, 'pdf', guards);
  if (!info.project.name.includes('mobile')) {
    await box.locator('canvas').first().evaluate(el => { const all = el.closest('.gap-2\\.5')!; all.lastElementChild!.scrollIntoView(); });
    await expect.poll(() => inked(3).catch(() => 0)).toBeGreaterThan(200);
    return;
  }

  // A phone: over the whole screen, with the page in sight named above.
  const view = page.locator('.sheets'), wide = page.viewportSize()!.width, width = async () => (await sheet(1).boundingBox())!.width;
  await expect(box.getByText('第 1 页，共 3 页')).toBeVisible();
  const fits = (to = wide) => expect.poll(async () => Math.abs(await width() - to)).toBeLessThan(8);   // rounded to whole dots of the screen
  await fits();
  const twice = async (x: number, y: number) => { await page.touchscreen.tap(x, y); await page.touchscreen.tap(x, y); };
  await twice(100, 150);   // the words
  await expect.poll(width).toBeGreaterThan(wide * 2.4);
  // What was under the finger is still there: 100 of the width from the left edge of the page, now 2.5 times that.
  expect(Math.abs((await sheet(1).boundingBox())!.x + 100 * 2.5 - 100)).toBeLessThan(8);
  // Drawn anew at that size, all of it or the part in sight.
  const dense = () => sheet(1).evaluate(el => Math.max(...[...el.querySelectorAll('canvas')].map(c => c.width / c.getBoundingClientRect().width)));
  await expect.poll(dense).toBeGreaterThan(await page.evaluate(() => devicePixelRatio) * .9);
  await checkPage(page, info, 'pdf-large', guards);
  await twice(200, 400);
  await fits();
  await expect(async () => { await view.evaluate(el => { el.scrollTop = el.scrollHeight; }); await expect(box.getByText('第 3 页，共 3 页')).toBeVisible({timeout: 300}); }).toPass();
  await expect.poll(() => inked(3).catch(() => 0)).toBeGreaterThan(200);
  await view.evaluate(el => { el.scrollTop = 0; });

  if (info.project.name === 'mobile-iphone-dark') return;   // fingers can only be sent to Chromium
  const cdp = await page.context().newCDPSession(page), send = (type: 'touchStart' | 'touchMove' | 'touchEnd', touchPoints: Array<{x: number; y: number}>) => cdp.send('Input.dispatchTouchEvent', {type, touchPoints});
  const pinch = async (from: number, till: number) => {
    const two = (far: number) => [{x: 200 - far, y: 400 - far}, {x: 200 + far, y: 400 + far}];
    await send('touchStart', two(from));
    for (let k = 1; k <= 12; k++) await send('touchMove', two(from + (till - from) * k / 12));
    await send('touchEnd', []);
  };
  await pinch(30, 90);
  await expect.poll(width).toBeGreaterThan(wide * 1.7);
  expect(await page.evaluate(() => visualViewport!.scale)).toBe(1);   // the file is enlarged, not the page around it
  // One finger moves it any way, and a long pull down closes nothing.
  const before = await view.evaluate(el => [el.scrollLeft, el.scrollTop]);
  await send('touchStart', [{x: 250, y: 300}]);
  for (let k = 1; k <= 10; k++) await send('touchMove', [{x: 250 + 6 * k, y: 300 + 6 * k}]);
  await send('touchEnd', []);
  await expect.poll(() => view.evaluate(el => el.scrollLeft)).toBeLessThan(before[0] - 20);
  expect(await view.evaluate(el => el.scrollTop)).toBeLessThan(before[1] - 20);
  await pinch(90, 10);
  await fits();
  await view.evaluate(el => { el.scrollTop = 0; });
  await send('touchStart', [{x: 200, y: 200}]);
  for (let k = 1; k <= 10; k++) await send('touchMove', [{x: 200, y: 200 + 40 * k}]);
  await send('touchEnd', []);
  await expect(box).toBeVisible();
  // Held sideways it stays, as wide as the screen again.
  const {height} = page.viewportSize()!;
  await page.setViewportSize({width: height, height: wide});
  await fits(height);
  await page.setViewportSize({width: wide, height});
  await fits();
  await page.goBack();
  await expect(box).toHaveCount(0);
  await expect(page).toHaveURL(/c_group$/);
});

/** A Bot that said something twice, the second time because what it had left running was over. */
function withBehind(behind: Array<{id: string; name: string; at: number}>) {
  const [asked, said] = DIRECT_BOT_CHAT.messages, base = DIRECT_BOT_CHAT.runs[0], slot = DIRECT_BOT_CHAT.slots[0], now = Date.now();
  const step = (run: string, title: string, tool: string, took: number) => ({run_id: run, pos: 0, body: {kind: 'step', id: 's0', title, tool, status: 'done', paths: [], more: true, took}});
  const run = (id: string, at: number, took: number) => ({...base, id: `r_${id}`, created_at: at, ended_at: at + took, replies: [{message_id: `${id}_a`, from_pos: 0}]});
  const answer = (id: string, seq: number, words: string, at: number) => ({...said, id: `${id}_a`, seq, parts: [{kind: 'text', text: words}], created_at: at});
  const chat = {...DIRECT_BOT_CHAT, last_seq: 3,
    messages: [{...asked, id: 'q', seq: 1, parts: [{kind: 'text', text: '推送后看看自动检查过不过'}], created_at: now - 12 * MIN}, answer('one', 2, '已经推送，检查大约要十分钟，有结果再告诉你。', now - 11 * MIN), answer('two', 3, '第一次检查有 1 项没过，是测试的写法问题。已经改好并重新推送，正在跑第二次。', now - 40_000)],
    runs: [run('one', now - 12 * MIN, 38_000), run('two', now - 60_000, 20_000)], parts: [step('r_one', 'git push', 'execute', 9000), step('r_two', '等待检查', 'background', 625_000)],
    slots: [{...slot, behind}]};
  return chat as unknown as News;
}

test('what goes on after an answer stands below it, and its end is not a success yet', async ({page}, info) => {
  const guards = await setup(page, info, [withBehind([{id: 'b2', name: '等待第二次检查', at: Date.now() - 40_000}])]);
  await page.goto('/chat/c_direct_bot');
  const line = page.locator('.behind'), cards = page.locator('.job');
  await expect(line).toHaveText(/^后台运行：等待第二次检查4\d 秒$/);
  await expect(cards.nth(0).locator('.lucide-circle-check')).toBeVisible();
  await expect(cards.nth(1).getByText('后台任务已结束')).toBeVisible();
  await expect(cards.nth(1).locator('.lucide-circle-check')).toHaveCount(0);
  expect(await line.evaluate(e => e.getBoundingClientRect().top - e.parentElement!.querySelector('.bub')!.getBoundingClientRect().bottom)).toBeGreaterThanOrEqual(0);
  await checkPage(page, info, 'behind', guards);
});

test('a whole command in the background is one line, and all of it when opened', async ({page}, info) => {
  const command = `cd /e/work; B=/e/tools/bin; export PGHOST=127.0.0.1 PGPORT=5433\nsed -n 1,30p tools/pg.ps1 | grep -n "user" ; ${'node scripts/check.mjs --all; '.repeat(12)}\n……（后面的省略了）`;
  const guards = await setup(page, info, [withBehind([{id: 'b2', name: command, at: Date.now() - 22 * MIN}])]);
  await page.goto('/chat/c_direct_bot');
  const line = page.locator('.behind');
  await expect(line).toContainText('后台运行：sed -n 1,30p tools/pg.ps1');
  await expect(line).toContainText(/22 分/);
  expect((await line.boundingBox())!.height).toBeLessThan(34);
  await expect(page.getByText('省略了')).toHaveCount(0);
  await checkPage(page, info, 'behind-command', guards);
  await line.click();
  const box = page.getByRole('dialog', {name: '后台运行'});
  await expect(box).toContainText('export PGHOST=127.0.0.1');
  await expect(box.getByRole('button', {name: '复制命令'})).toBeVisible();
  await expect(page.getByText('省略了')).toHaveCount(0);
  await checkPage(page, info, 'behind-command-open', guards);
});

test('several of them are one line that opens', async ({page}, info) => {
  const guards = await setup(page, info, [withBehind([{id: 'b2', name: '等待第二次检查', at: Date.now() - 40_000}, {id: 'b3', name: '运行网页的开发服务器', at: Date.now() - 18 * MIN}])]);
  if (info.project.name.startsWith('desktop')) await page.setViewportSize({width: 1000, height: 800});
  await page.goto('/chat/c_direct_bot');
  const line = page.getByRole('button', {name: '后台运行：2 项'});
  await expect(page.getByText('运行网页的开发服务器')).toHaveCount(0);
  await line.click();
  await expect(page.getByText('运行网页的开发服务器')).toBeVisible();
  await expect(page.locator('.behind').last()).toContainText(/18 分/);
  await checkPage(page, info, 'behind-open', guards);
});

test('what a Bot saved is told where it was done, and can be taken away there', async ({page}, info) => {
  const memory = (id: string, text: string, more: object = {}) => ({id, scope: 'bot', place_id: 'b_dev', text, always: false, pending: false, deleted: false, by_kind: 'bot', by_id: 'b_dev', source: {}, created_at: NOW, updated_at: NOW, ...more});
  const [asked, said] = DIRECT_BOT_CHAT.messages, run = DIRECT_BOT_CHAT.runs[0], talk = (id: string, seq: number, words: string, answer: string) => [{...asked, id: `${id}_q`, seq, parts: [{kind: 'text', text: words}]}, {...said, id: `${id}_a`, seq: seq + 1, parts: [{kind: 'text', text: answer}]}];
  const chat = {...DIRECT_BOT_CHAT, last_seq: 4, messages: [...talk('one', 1, '登录总是超时，修一下', '登录超时改成 10 秒了，测试都通过。'), ...talk('two', 3, '以后周报都用表格写', '好，以后周报都用表格。')],
    runs: [{...run, id: 'r_one', replies: [{message_id: 'one_a', from_pos: 0}]}, {...run, id: 'r_two', replies: [{message_id: 'two_a', from_pos: 0}]}],
    parts: [{run_id: 'r_one', pos: 0, body: {kind: 'step', title: 'npm test login', tool: 'execute', status: 'done', paths: []}}, {run_id: 'r_one', pos: 1, body: {kind: 'text', text: '登录超时改成 10 秒了，测试都通过。'}}, {run_id: 'r_two', pos: 0, body: {kind: 'text', text: '好，以后周报都用表格。'}}],
    uses: [{run_id: 'r_one', count: 3, saved: 2}, {run_id: 'r_two', count: 0, saved: 1}]};
  const guards = await setup(page, info, [chat as unknown as News]);
  await page.route('**/api/runs/*/memories', route => route.fulfill({json: route.request().url().includes('r_two') ? {items: [], saved: [memory('mem_w', '周报用表格写')]} : {items: [memory('mem_i', '先说结论')], saved: [memory('mem_1', '发版前先跑一遍登录测试'), memory('mem_2', '登录超时统一用 10 秒', {instead: true})]}}));
  await page.goto('/chat/c_direct_bot');
  const card = page.locator('.job');
  await expect(card.locator('.sub')).toContainText('1 步，保存了 2 条记忆');
  await expect(page.getByRole('button', {name: '保存了 1 条记忆'})).toBeVisible();
  await checkPage(page, info, 'saved', guards);
  await card.getByRole('button', {name: /^已完成/}).click();
  await expect(card.getByRole('button', {name: '引用了 3 条记忆'})).toBeVisible();
  await checkPage(page, info, 'saved-open', guards);
  await card.getByRole('button', {name: '保存了 2 条记忆', exact: true}).click();
  const box = page.getByRole('dialog', {name: '保存的记忆'});
  await expect(box.locator('.row .t')).toHaveText(['发版前先跑一遍登录测试', '登录超时统一用 10 秒']);
  await expect(box.getByText('替换了以前的一条')).toBeVisible();
  await checkPage(page, info, 'saved-list', guards);
  const gone = page.waitForRequest(r => r.url().endsWith('/memories/mem_2') && r.method() === 'DELETE');
  await box.locator('.row').nth(1).getByRole('button', {name: '删除', exact: true}).click();
  await page.getByRole('alertdialog').getByRole('button', {name: '删除'}).click();
  await gone;
});

test('of a computer that is off nobody knows what goes on there', async ({page}, info) => {
  await setup(page, info, [withBehind([{id: 'b2', name: '等待第二次检查', at: Date.now()}]), {...USER_NEWS, machines: USER_NEWS.machines.map(m => ({...m, online: false}))}]);
  await page.goto('/chat/c_direct_bot');
  await expect(page.getByText('后台任务已结束')).toBeVisible();
  await expect(page.locator('.behind')).toHaveCount(0);
});

/** A real picture, so that its size can be judged. */
const SCENE = '<svg xmlns="http://www.w3.org/2000/svg" width="640" height="400"><rect width="640" height="400" fill="#dfeaf2"/><rect x="190" y="70" width="260" height="260" rx="22" fill="#fff"/><rect x="220" y="150" width="200" height="34" rx="8" fill="#e3e6ea"/><rect x="220" y="200" width="200" height="34" rx="8" fill="#e3e6ea"/><rect x="220" y="254" width="200" height="40" rx="10" fill="#17171a"/></svg>';

/** A command as programs write them: a folder first, then many lines. */
const LONG = `cd /e/work/login\nnpm test login -- --reporter=dot \\\n  --project=desktop-light\n${Array.from({length: 9}, (_, n) => `echo "第 ${n + 1} 项：核对登录页的超时和重试，写进 /tmp/login-check-${n + 1}.log"`).join('\n')}`;

test('a task is one card: its plan and helpers while it works, its steps in place afterwards', async ({page}, info) => {
  const phone = info.project.name.includes('mobile');
  const [asked, said] = DIRECT_BOT_CHAT.messages, base = DIRECT_BOT_CHAT.runs[0], text = '超时是因为等待时间只有 2 秒。已改成 10 秒，失败时再试一次，登录相关的 12 个测试全部通过。';
  const step = (run: string, pos: number, title: string, tool: string, more: object = {}) => ({run_id: run, pos, body: {kind: 'step', id: `s${pos}`, title, tool, status: 'done', paths: [], more: true, took: 900, ...more}});
  const plan = (run: string, states: string[]) => ({run_id: run, pos: 0, body: {kind: 'plan', items: ['找到登录超时的原因', '改等待时间并加上重试', '跑登录相关的测试', '写更新说明'].map((t, k) => ({text: t, state: states[k]}))}});
  const talk = (id: string, seq: number, words: string, at: number) => [
    {...asked, id: `${id}_q`, seq, parts: [{kind: 'text', text: words}], created_at: at}, {...said, id: `${id}_a`, seq: seq + 1, parts: [] as object[], created_at: at + 1000}];
  const run = (id: string, at: number, more: object) => ({...base, id: `r_${id}`, created_at: at, replies: [{message_id: `${id}_a`, from_pos: 0}], ...more});
  const now = Date.now(), done = talk('one', 1, '登录总是超时，修一下', now - 30 * MIN), later = talk('two', 2, '', now - 10 * MIN)[1], doing = talk('three', 4, '其他用到登录的页面也看一下', now - 160_000);
  done[1].parts = [{kind: 'text', text}]; later.parts = [{kind: 'text', text: '打包好了，安装包 3.2 MB，已通过启动检查。'}]; later.id = 'two_a';
  const chat = {...DIRECT_BOT_CHAT, last_seq: 6, messages: [...done, later, ...doing],
    runs: [run('one', now - 30 * MIN, {ended_at: now - 30 * MIN + 192_000}), run('two', now - 10 * MIN, {ended_at: now - 10 * MIN + 4000}), run('three', now - 160_000, {state: 'running', ended_at: undefined})],
    parts: [plan('r_one', ['done', 'done', 'done', 'done']), step('r_one', 1, '查找 loginTimeout', 'search'), step('r_one', 2, '', 'read', {paths: ['src/login.ts']}),
      step('r_one', 3, '', 'read', {paths: ['shots/登录页.png'], more: false, pictures: [{held: 's_1', mime: 'image/png', width: 640, height: 400}]}), step('r_one', 4, '', 'edit', {paths: ['src/login.ts', 'src/retry.ts', 'src/api.ts']}),
      {run_id: 'r_one', pos: 5, body: {kind: 'notice', code: 'compacted', text: '上下文已压缩', status: 'done', before: 235_000, after: 43_000}}, step('r_one', 6, LONG.slice(0, 200), 'execute', {took: 42_000, about: '运行登录相关的测试'}), step('r_one', 7, 'cd /e/work/login && npm run lint', 'execute', {status: 'failed'}),
      step('r_one', 8, '', 'read', {paths: ['.agents/skills/web-review/SKILL.md'], source: {kind: 'skill', name: 'web-review', source: 'machine'}}), ...[9, 10, 11].map(n => step('r_one', n, '', 'read', {paths: [`src/page${n}.ts`]})), {run_id: 'r_one', pos: 12, body: {kind: 'text', text}},
      step('r_two', 0, '打包安装程序', 'background', {took: 380_000, more: false}), {run_id: 'r_two', pos: 1, body: {kind: 'text', text: '打包好了，安装包 3.2 MB，已通过启动检查。'}},
      plan('r_three', ['done', 'done', 'doing', 'open']), step('r_three', 1, '', 'read', {paths: ['src/login.ts']}), step('r_three', 2, '检查其他用到登录的页面', 'think', {status: 'running', took: undefined, at: now - 65_000}),
      step('r_three', 3, '', 'read', {paths: ['src/signup.ts'], id: 's3', parent: 's2'}), step('r_three', 4, 'npm test login', 'execute', {status: 'running', took: undefined})]};
  const guards = await setup(page, info, [chat as unknown as News]);
  await page.route('**/api/runs/r_one/steps/6', route => route.fulfill({json: {kind: 'step', title: LONG.slice(0, 200), tool: 'execute', status: 'done', paths: [], took: 42_000, about: '运行登录相关的测试', command: LONG, output: '```console\n' + Array.from({length: 60}, (_, n) => `✔ 登录 ${n + 1}`).join('\n') + '\n```', cut: ['output']}}));
  await page.route('**/api/runs/r_one/steps/4', route => route.fulfill({json: {kind: 'step', title: '', tool: 'edit', status: 'done', paths: ['src/login.ts', 'src/retry.ts', 'src/api.ts'], diffs: [{path: 'src/login.ts', old: 'const WAIT = 2;\nconst A = 1;\n', new: 'const WAIT = 10;\nconst LIMIT = 3;\nconst A = 1;\n'}, {path: 'src/retry.ts', old: '', new: 'const TRIES = 2;\n'}]}}));
  await page.route('**/api/runs/r_one/steps/3/pictures/0', route => route.fulfill({contentType: 'image/svg+xml', body: SCENE}));
  await page.goto('/chat/c_direct_bot');
  const cards = page.locator('.job'), [first, second, third] = [0, 1, 2].map(n => cards.nth(n));
  await expect(cards).toHaveCount(3);

  // At work it is open: what it does, the plan, the helpers. The steps are one tap away.
  await expect(third.getByText('正在运行 npm test login')).toBeVisible();
  await expect(third.getByText('计划，2/4')).toBeVisible();
  await expect(third.getByText(/^1 分 \d+ 秒$/)).toBeVisible();
  await checkPage(page, info, 'task-live', guards);
  await third.getByRole('button', {name: /^检查其他用到登录的页面/}).click();
  await expect(page.getByRole('dialog').getByText('查看 signup.ts')).toBeVisible();
  await page.keyboard.press('Escape');
  await third.getByRole('button', {name: /^步骤，2/}).click();
  await expect(third.getByText('查看 login.ts')).toBeVisible();

  // Done it is one line, above what was said, and the changes below that.
  await expect(second.getByText('后台任务已结束')).toBeVisible();
  await expect(second.getByText('打包安装程序，6 分 20 秒')).toBeVisible();
  await expect(first.getByText('10 步，改了 3 个文件，压缩 1 次，3 分 12 秒')).toBeVisible();
  await expect(first.locator('.jobpart')).toHaveCount(0);
  expect(await first.locator('.jobhead .sub').evaluate(e => e.scrollWidth <= e.clientWidth), 'all of it can be read').toBe(true);
  // Measured at one moment: the chat may still be scrolling.
  expect(await first.evaluate(card => card.parentElement!.querySelector('.bub')!.getBoundingClientRect().top - card.getBoundingClientRect().bottom)).toBeGreaterThanOrEqual(0);
  await first.getByRole('button', {name: /^已完成/}).click();
  await expect(first.getByText('计划，4 项全部完成')).toBeVisible();
  await expect(first.getByText('上下文已压缩')).toBeVisible();
  await expect(first.getByText('235K → 43K')).toBeVisible();
  await expect(first.getByText('npm run lint', {exact: true})).toBeVisible();
  await expect(first.getByText('未成功')).toBeVisible();
  await expect.poll(() => first.getByRole('img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(0);
  await first.getByText('已完成', {exact: true}).scrollIntoViewIfNeeded();
  await checkPage(page, info, 'task-open', guards);
  // A command is read in a window of its own: what it is for, all of it, and what came of it.
  await first.getByRole('button', {name: /^运行登录相关的测试/}).click();
  const step6 = page.getByRole('dialog', {name: '运行命令'}), ran = step6.getByRole('region', {name: '命令'}), gave = step6.getByRole('region', {name: '输出'});
  await expect(step6.getByText('用时 42 秒')).toBeVisible();
  await expect(ran.getByText('12 行')).toBeVisible();
  await expect(ran).not.toContainText('第 9 项');
  await expect(gave).toContainText('✔ 登录 12');
  await expect(gave).not.toContainText('```');
  await expect(gave).not.toContainText('仅保留');
  await checkPage(page, info, 'step', guards);
  await ran.getByRole('button', {name: '展开全部'}).click();
  await expect(ran).toContainText('第 9 项');
  await gave.getByRole('button', {name: '展开全部'}).click();
  await expect(gave.getByText(/^输出过长，仅保留前 \d+ 字$/)).toBeVisible();
  await checkPage(page, info, 'step-open', guards);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await first.getByRole('button', {name: /^其余 3 步/}).click();
  await expect(first.getByText('查看 page11.ts')).toBeVisible();
  // What it changed is in the card as well: how much of each file, and one tap further the lines.
  await expect(first.getByText('改动，3 个文件')).toBeVisible();
  await expect(first.getByText('+1', {exact: true})).toBeVisible();
  await expect(first.getByText('运行详情')).toHaveCount(0);
  await expect(page.getByText('查看改动')).toHaveCount(0);
  // A skill that is in no pack yet: what it is, and then into one.
  let kept: unknown;
  await page.route('**/api/runs/r_one/skills/web-review', route => { if (route.request().method() === 'POST') { kept = route.request().postDataJSON(); return route.fulfill({json: {ids: ['ab_new'], pack_id: 'pk_dev'}}); }
    return route.fulfill({json: {id: 'h1', name: 'web-review', about: '检查网页', license: 'MIT', source: 'GitHub，some/web-review@0123456', scripts: 2, names: ['SKILL.md', 'scripts/a.py', 'scripts/b.py'], text: '# web-review\n\n逐页检查。', wrong: null}}); });
  await first.getByRole('button', {name: '添加到能力包'}).click();
  const keep = page.getByRole('dialog', {name: '添加到能力包'});
  await expect(keep.locator('.row', {hasText: '包含脚本'})).toContainText('2 个');
  await expect(keep.locator('.row', {hasText: '前端开发'}).locator('.ck.y')).toBeVisible();
  await checkPage(page, info, 'skill-keep', guards);
  await keep.getByRole('button', {name: '添加', exact: true}).click();
  await expect(keep).toHaveCount(0);
  expect(kept).toEqual({id: 'h1', unlicensed: false, pack_id: 'pk_dev'});
  await page.waitForTimeout(300);
  await first.getByRole('button', {name: /^retry\.ts/}).click();
  await expect(page).toHaveURL(/\/changes\/.*run=r_one/);
  await expect(page.getByText('const TRIES = 2;')).toBeVisible();
  await checkPage(page, info, 'task-change', guards);
  if (!phone) {
    await page.goBack();
    await page.setViewportSize({width: 1000, height: 760});
    await checkPage(page, info, 'task-1000', guards);
  }
});

test('somebody says something in between: what was done before is over, the plan goes on below', async ({page}, info) => {
  const [asked, said] = DIRECT_BOT_CHAT.messages, now = Date.now(), at = (n: number) => now - 60_000 + n * 1000;
  const step = (pos: number, status: string) => ({run_id: 'r_x', pos, body: {kind: 'step', title: '', tool: 'read', status, paths: [`src/part${pos}.ts`]}});
  const chat = {...DIRECT_BOT_CHAT, last_seq: 4,
    messages: [{...asked, id: 'x1', seq: 1, created_at: at(0)}, {...said, id: 'x2', seq: 2, parts: [{kind: 'text', text: '先看登录。'}], created_at: at(1)},
      {...asked, id: 'x3', seq: 3, parts: [{kind: 'text', text: '注册页也看'}], created_at: at(2)}, {...said, id: 'x4', seq: 4, parts: [], created_at: at(3)}],
    runs: [{...DIRECT_BOT_CHAT.runs[0], id: 'r_x', state: 'running', ended_at: undefined, created_at: at(0), replies: [{message_id: 'x2', from_pos: 0}, {message_id: 'x4', from_pos: 3}]}],
    parts: [{run_id: 'r_x', pos: 0, body: {kind: 'plan', items: [{text: '看登录页', state: 'done'}, {text: '看注册页', state: 'doing'}]}}, step(1, 'done'), {run_id: 'r_x', pos: 2, body: {kind: 'text', text: '先看登录。'}}, step(3, 'running')]};
  const guards = await setup(page, info, [chat as unknown as News]);
  await page.goto('/chat/c_direct_bot');
  const [first, second] = [0, 1].map(n => page.locator('.job').nth(n));
  await expect(first.getByText('已执行')).toBeVisible();
  await expect(first.locator('.sub')).toHaveText('1 步');
  await expect(first.getByText('计划')).toHaveCount(0);
  await expect(second.getByText('正在查看 part3.ts')).toBeVisible();
  await expect(second.getByText('计划，1/2')).toBeVisible();
  await checkPage(page, info, 'task-split', guards);
});

test('feedback: from a message or by itself, and what became of it', async ({page}, info) => {
  const guards = await setup(page, info), phone = info.project.name.startsWith('mobile');
  await page.goto('/chat/c_direct_bot');
  await page.locator('.m.talks .bub').first().click({button: 'right'});
  await page.getByRole('menuitem', {name: '反馈问题'}).click();
  await expect(page).toHaveURL(/\/me\/feedback\/new\?message=/);
  await expect(page.getByRole('button', {name: '提交'})).toBeDisabled();
  await page.getByLabel('反馈内容').fill('测试其实没有通过，Bot 却说通过了');
  const picking = page.waitForEvent('filechooser');
  await page.getByRole('button', {name: '添加图片'}).click();
  await (await picking).setFiles({name: 'shot.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')});
  await expect(page.getByAltText('shot.png')).toBeVisible();
  await expect(page.getByRole('switch', {name: '附带这条消息和运行过程'})).toBeChecked();
  await checkPage(page, info, 'feedback-write', guards);
  const sent = page.waitForRequest(r => r.url().endsWith('/api/feedback') && r.method() === 'POST'), picture = page.waitForRequest(r => r.url().endsWith('/api/feedback/fb_new/pictures'));
  await page.getByRole('button', {name: '提交'}).click();
  expect((await sent).postDataJSON()).toMatchObject({kind: 'problem', text: '测试其实没有通过，Bot 却说通过了', message_id: expect.any(String)});
  expect((await picture).headers()['content-type']).toBe('image/png');
  await expect(page).toHaveURL(/\/chat\/c_direct_bot/);
  await page.goto('/me/feedback');
  await expect(page.getByText('处理中', {exact: true})).toBeVisible();
  await checkPage(page, info, 'feedback-list', guards);
  await page.getByRole('button', {name: '希望支持夜间免打扰'}).click();
  await expect(page.getByRole('dialog').getByText('已加入计划，下个版本支持。')).toBeVisible();
  if (!phone) await expect(page.locator('.side').getByText('管理员')).toHaveCount(0);
});

test('administrators have pages of their own', async ({page}, info) => {
  const guards = await setup(page, info), phone = info.project.name.startsWith('mobile'), back = async () => { if (phone) await page.getByRole('button', {name: '关闭'}).click(); };
  await page.goto('/admin');
  await expect(page.getByText('同时运行')).toBeVisible();
  await expect(page.locator('main').getByText('5 台在线，共 7 台')).toBeVisible();
  await checkPage(page, info, 'admin-overview', guards);
  await page.getByRole('link', {name: '用户'}).click();
  await page.getByRole('cell', {name: '周行远'}).click();
  await expect(page.getByText('林知夏邀请')).toBeVisible();
  await expect(page.getByRole('button', {name: '重设密码'})).toBeVisible();
  await checkPage(page, info, 'admin-users', guards);
  await page.getByRole('button', {name: '查看聊天'}).click();
  await page.getByRole('button', {name: '小管家'}).click();
  await expect(page.getByText('把这个月的账单整理成表格')).toBeVisible();
  await page.getByRole('button', {name: '运行过程'}).click();
  await expect(page.getByText('老周的电脑')).toBeVisible();
  await page.getByRole('button', {name: /npm test login/}).click();
  await expect(page.getByRole('dialog').getByText('login.spec.ts: 1 failed')).toBeVisible();   // from the pages for administrators
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await checkPage(page, info, 'admin-run-in-chat', guards);
  await back();
  await checkPage(page, info, 'admin-chats', guards);
  if (!phone) { const wide = page.viewportSize()!; await page.setViewportSize({width: 1000, height: 760}); await checkPage(page, info, 'admin-1000', guards); await page.setViewportSize(wide); }
  await page.getByRole('link', {name: '运行'}).click();
  await expect(page.getByRole('cell', {name: '小管家'})).toBeVisible();
  await checkPage(page, info, 'admin-runs', guards);
  await page.getByRole('link', {name: /^反馈/}).click();
  await page.getByRole('cell', {name: /测试其实没有通过/}).click();
  await expect(page.getByText('测试全部通过，已经可以发布。')).toBeVisible();
  await page.getByLabel('回复用户').fill('已修复');
  await checkPage(page, info, 'admin-feedback', guards);
  const answered = page.waitForRequest(r => r.method() === 'PATCH');
  await page.getByRole('button', {name: '标记为已处理'}).click();
  expect((await answered).postDataJSON()).toEqual({done: true, reply: '已修复'});
  await page.getByRole('link', {name: '设置'}).click();
  await expect(page.getByRole('switch', {name: '开放邀请'})).toBeVisible();
  await expect(page.getByRole('button', {name: '跳动'})).toHaveAttribute('aria-pressed', 'true');
  await checkPage(page, info, 'admin-settings', guards);
  const moved = page.waitForRequest(r => r.url().endsWith('/api/settings/motion'));
  await page.getByRole('button', {name: '翻滚'}).click();
  expect((await moved).postDataJSON()).toEqual({motion: 'roll'});
  await expect(page.getByRole('button', {name: '翻滚'})).toHaveAttribute('aria-pressed', 'true');
});

test('others never see the pages of administrators', async ({page}, info) => {
  await setup(page, info, [{...USER_NEWS, me: {...USER_NEWS.me, role: 'user'}} as News]);
  await page.goto('/admin/users');
  await expect(page).toHaveURL(/localhost:\d+\/$|127\.0\.0\.1:\d+\/$/);
  await expect(page.getByText('繁星后台')).toHaveCount(0);
});

test('an answer stands alone, what was said on the way to it is with the steps', async ({page}, info) => {
  const now = Date.now(), MIN = 60_000, [asked, said] = DIRECT_BOT_CHAT.messages, answer = '超时是因为等待时间只有 2 秒。已改成 10 秒，失败时再试一次，登录相关的 12 个测试全部通过。', long = `两个接口共用一个等待时间。${'网络稍慢时，第二个请求还没返回就被取消了。'.repeat(10)}`;
  const talk = (id: string, seq: number, q: string, a: string, at: number) => [{...asked, id: `${id}_q`, seq, created_at: at, parts: [{kind: 'text', text: q}]}, {...said, id: `${id}_a`, seq: seq + 1, created_at: at + 1000, parts: a ? [{kind: 'text', text: a}] : []}];
  const run = (id: string, at: number, more = {}) => ({...DIRECT_BOT_CHAT.runs[0], id: `r_${id}`, state: 'done', created_at: at, ended_at: at + 192_000, replies: [{message_id: `${id}_a`, from_pos: 0}], ...more});
  const step = (r: string, pos: number, title: string, tool: string, more = {}) => ({run_id: r, pos, body: {kind: 'step', title, tool, status: 'done', paths: [], ...more}}), text = (r: string, pos: number, t: string) => ({run_id: r, pos, body: {kind: 'text', text: t}});
  const steps = [2, 3, 5, 6, 7, 8, 9, 10, 11].map(n => step('r_one', n, '', 'read', {paths: [`src/page${n}.ts`]}));
  const chat = {...DIRECT_BOT_CHAT, last_seq: 6, messages: [...talk('one', 1, '登录总是超时，修一下', answer, now - 30 * MIN), ...talk('two', 3, '为什么会这样？', `${long}\n\n已经改好。`, now - 20 * MIN), ...talk('three', 5, '注册页也看一下', '', now - 40_000)],
    runs: [run('one', now - 30 * MIN), run('two', now - 20 * MIN), run('three', now - 40_000, {state: 'running', ended_at: undefined})],
    parts: [text('r_one', 0, '先看登录的代码在哪里。'), step('r_one', 1, 'loginTimeout', 'search'), ...steps.slice(0, 2), text('r_one', 4, '\n\n找到了，在 `src/login.ts`，先改这一处。'), ...steps.slice(2), text('r_one', 12, '\n\n有一个测试没过，补上再跑。'), step('r_one', 13, 'npm test login', 'execute', {took: 42_000}), text('r_one', 14, `\n\n${answer}`),
      text('r_two', 0, long), step('r_two', 1, 'npm test', 'execute'), text('r_two', 2, '\n\n已经改好。'),
      text('r_three', 0, '先看注册页。'), step('r_three', 1, '', 'read', {paths: ['src/signup.ts']}), text('r_three', 2, '\n\n注册页用的是同一个等待时间，不用再改，跑一遍测试确认。'), step('r_three', 3, 'npm test signup', 'execute', {status: 'running'})]};
  const guards = await setup(page, info, [chat as unknown as News]);
  await page.goto('/chat/c_direct_bot');
  const [first, second, third] = [0, 1, 2].map(n => page.locator('.m.talks').nth(n));
  // At work: what it said last is in the card, and nothing looks like an answer yet.
  await expect(third.locator('.job')).toContainText('注册页用的是同一个等待时间');
  await expect(third.locator('.job')).not.toContainText('先看注册页');
  await expect(third.locator('.bub')).toHaveCount(0);
  // What is long was meant to be read.
  await expect(second.locator('.bub')).toContainText('两个接口共用一个等待时间');
  await expect(second.locator('.bub')).toContainText('已经改好');
  await checkPage(page, info, 'remarks-live', guards);
  await expect(first.locator('.bub')).toHaveText(answer);
  await expect(first.locator('.jobpart')).toHaveCount(0);
  await first.getByRole('button', {name: /^已完成/}).click();
  const card = first.locator('.job'), order = await card.innerText();
  expect(order.indexOf('先看登录')).toBeLessThan(order.indexOf('loginTimeout'));
  expect(order.indexOf('找到了')).toBeGreaterThan(order.indexOf('page3.ts'));
  expect(order.indexOf('找到了')).toBeLessThan(order.indexOf('page5.ts'));
  // That of the steps not listed comes with them.
  await expect(card.getByText('有一个测试没过')).toHaveCount(0);
  await first.getByText('已完成', {exact: true}).scrollIntoViewIfNeeded();
  await checkPage(page, info, 'remarks-open', guards);
  await card.getByRole('button', {name: /^其余 \d+ 步/}).click();
  await expect(card.getByText('有一个测试没过')).toBeVisible();
  await expect(first.locator('.bub')).toHaveText(answer);
});

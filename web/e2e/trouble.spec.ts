import path from 'node:path';
import {expect, test, type Page, type TestInfo} from '@playwright/test';
import {installMocks} from './mock';
import {DIRECT_BOB_CHAT, DIRECT_BOT_CHAT} from './mocks/chats';
import {GLOBAL_LINES, json, sse} from './mocks/helpers';
import {USER_NEWS} from './mocks/user';

// What goes wrong around a page: an update of the server, a lost line, a refusal, a slow answer.

const dark = (info: TestInfo) => info.project.name.includes('dark');
const shot = (page: Page, info: TestInfo, name: string) => page.screenshot({path: path.resolve(import.meta.dirname, 'shots', `${info.project.name}-${name}.png`)});
const loads = (page: Page) => { const seen = {count: 0}; page.on('load', () => seen.count++); return seen; };

/** The news of the server, changed for one test. */
async function news(page: Page, change: (user: typeof USER_NEWS, bot: typeof DIRECT_BOT_CHAT) => void) {
  const user = structuredClone(USER_NEWS), bot = structuredClone(DIRECT_BOT_CHAT);
  change(user, bot);
  await page.route('**/api/stream', route => {
    const again = Boolean((route.request().postDataJSON() as {user?: number}).user);
    return route.fulfill({contentType: 'text/event-stream', body: sse(again ? [{type: 'ready', lines: GLOBAL_LINES}] : [user, bot, DIRECT_BOB_CHAT, {type: 'ready', lines: GLOBAL_LINES}])});
  });
}

test('a page that cannot be loaded says so, and the rest goes on', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await page.goto('/me');
  await expect(page.locator('a[href="/me/machines"]')).toBeVisible();
  const seen = loads(page);
  await page.route('**/assets/*.js', route => route.fulfill({status: 404}));
  await page.locator('a[href="/me/machines"]').click();
  await expect(page.getByText('页面加载失败')).toBeVisible();
  await shot(page, info, 'broken-page');
  await page.getByRole('button', {name: '返回'}).click();
  await expect(page.getByText('页面加载失败')).toBeHidden();
  await expect(page.locator('a[href="/me/machines"]')).toBeVisible();
  expect(seen.count).toBe(0);
});

test('after an update of the server the page is loaded anew once by itself', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await page.goto('/me');
  await expect(page.locator('a[href="/me/machines"]')).toBeVisible();
  const seen = loads(page);
  let old = true;
  await page.route('**/assets/*.js', route => (old ? route.fulfill({status: 404}) : route.continue()));
  // Asked by the page: another build. Asked by the reload: the real one.
  await page.route(url => url.pathname === '/', route => { old = false; return route.fulfill({contentType: 'text/html', body: '<div id="root"></div><script type="module" src="/assets/index-new.js"></script>'}); });
  await page.locator('a[href="/me/machines"]').click();
  await expect(page.getByText('书房工作站').first().or(page.locator('.page')).first()).toBeVisible();
  await expect.poll(() => seen.count).toBe(1);
  await expect(page.getByText('页面加载失败')).toBeHidden();
});

for (const app of [false, true]) {
  test(`a version that is too old does not reload in a circle: ${app ? 'app' : 'web'}`, async ({page}, info) => {
    if (app) await page.addInitScript(() => Object.assign(window, {Capacitor: {isNativePlatform: () => true, getPlatform: () => 'android'}}));
    if (app) await page.addInitScript(() => localStorage.setItem('fan.native.token', 'test'));
    await installMocks(page, dark(info) ? 'dark' : 'light');
    let asked = 0;
    await page.route('**/api/stream', route => { asked++; return route.fulfill({status: 426, json: {}}); });
    await page.route('**/api/version', route => json(route, {version: '9', oldest: {}, download: {ios: null, android: 'https://example.com/fan.apk'}}));
    const seen = loads(page);
    await page.goto('/');
    await expect(page.getByText(app ? '请更新繁星' : '繁星已更新')).toBeVisible();
    await expect(page.getByRole('button', {name: app ? '下载新版本' : '重新加载'})).toBeVisible();
    await page.waitForTimeout(1500);
    expect([seen.count, asked]).toEqual(app ? [1, 1] : [2, 2]);
    await shot(page, info, `outdated-${app ? 'app' : 'web'}`);
  });
}

test('the Android app writes a file into the folder for downloads', async ({page}, info) => {
  await page.addInitScript(() => {
    const kept = {name: '', pieces: [] as string[], ended: false, opened: ''};
    localStorage.setItem('fan.native.token', 'test');
    Object.assign(window, {kept, Capacitor: {isNativePlatform: () => true, getPlatform: () => 'android', Plugins: {SaveFile: {
      begin: async (f: {name: string}) => { kept.name = f.name; return {id: '1'}; },
      write: async (f: {data: string}) => { kept.pieces.push(f.data); },
      end: async () => { kept.ended = true; return {uri: 'content://1'}; },
      drop: async () => {},
      open: async (f: {uri: string}) => { kept.opened = f.uri; },
    }}}});
  });
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await news(page, (_, bot) => { bot.messages[1]!.parts = [{kind: 'text', text: '打包好了：[logs.zip](out/logs.zip)'}]; bot.parts[0]!.body = {kind: 'text', text: '打包好了：[logs.zip](out/logs.zip)'}; });
  const bytes = Buffer.alloc(2_000_000, 'fan-'), wanted: string[] = [];
  await page.route('**/api/chats/*/bots/*/file?*', route => { wanted.push(new URL(route.request().url()).searchParams.get('path')!); return route.fulfill({contentType: 'application/zip', body: bytes}); });
  await page.goto('/chat/c_direct_bot');
  await page.locator('main').getByRole('link', {name: 'logs.zip'}).click();
  await expect(page.getByText('已保存到手机的“下载”文件夹').first()).toBeVisible();
  const kept = await page.evaluate(() => (window as unknown as {kept: {name: string; pieces: string[]; ended: boolean}}).kept);
  expect(kept.name).toBe('logs.zip');
  expect(kept.ended && kept.pieces.length === 3 && Buffer.concat(kept.pieces.map(p => Buffer.from(p, 'base64'))).equals(bytes)).toBe(true);
  expect(wanted).toEqual(['out/logs.zip']);
  await page.getByRole('button', {name: '打开'}).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as {kept: {opened: string}}).kept.opened)).toBe('content://1');
});

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
/** A Bot sent several large pictures, and the line is slow. */
for (const app of [false, true]) {
  test(`a picture opens at once and can be kept: ${app ? 'app' : 'web'}`, async ({page}, info) => {
    if (app) await page.addInitScript(() => {
      const kept = {name: '', pieces: [] as string[], ended: false};
      localStorage.setItem('fan.native.token', 'test');
      Object.assign(window, {kept, Capacitor: {isNativePlatform: () => true, getPlatform: () => 'android', Plugins: {SaveFile: {
        begin: async (f: {name: string}) => { kept.name = f.name; return {id: '1'}; },
        write: async (f: {data: string}) => { kept.pieces.push(f.data); },
        end: async () => { kept.ended = true; return {uri: 'content://1'}; },
        drop: async () => {}, open: async () => {},
      }}}});
    });
    await installMocks(page, dark(info) ? 'dark' : 'light');
    const parts = [1, 2, 3].map(n => ({kind: 'file' as const, id: `f_big${n}`, name: `效果图${n}.png`, mime: 'image/png', size: 900_000, width: 1600, height: 1200, held: true}));
    await news(page, (_, bot) => { bot.messages[1]!.parts = parts; bot.parts[0]!.body = {kind: 'text', text: ''}; });
    const asked: string[] = [], drawn = (w: number, colour: string) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${w * .75}"><path fill="${colour}" d="M0 0h${w}v${w}H0z"/></svg>`;
    let arrive = () => {}, away = false;
    const slow = new Promise<void>(done => { arrive = done; });
    await page.route('**/api/files/f_big*', async route => {
      const url = new URL(route.request().url()), id = url.pathname.split('/').at(-1)!, full = url.searchParams.get('full') === 'true';
      if (!full) return route.fulfill({contentType: 'image/svg+xml', body: drawn(400, '#888')});
      asked.push(id);
      if (away) return json(route, {code: 'machine_offline', message: '电脑离线，暂时无法下载'}, 409);
      await slow;
      return route.fulfill({contentType: 'application/octet-stream', headers: {'content-disposition': 'attachment'}, body: PNG});
    });
    await page.goto('/chat/c_direct_bot');
    await page.getByRole('button', {name: '查看图片 效果图2.png'}).click();
    const viewer = page.locator('.yarl__portal_open'), picture = viewer.locator('.yarl__slide_current img');
    await expect(picture).toBeVisible();
    await expect.poll(() => picture.evaluate((el: HTMLImageElement) => el.naturalWidth)).toBe(400);
    await expect(viewer.getByText('正在加载原图')).toBeVisible();
    expect(asked).toEqual(['f_big2']);   // the ones beside it wait
    await page.waitForTimeout(600);
    await shot(page, info, `picture-arriving-${app ? 'app' : 'web'}`);
    arrive();
    await expect(viewer.getByText('正在加载原图')).toHaveCount(0);
    await expect.poll(() => picture.evaluate((el: HTMLImageElement) => el.naturalWidth)).toBe(1);
    await expect.poll(() => asked.toSorted()).toEqual(['f_big1', 'f_big2', 'f_big3']);

    // Kept as it is, without being fetched again.
    const button = viewer.getByRole('button', {name: 'Download'});
    if (app) {
      await button.click();
      await expect(page.getByText('已保存到手机的“下载”文件夹').first()).toBeVisible();
      await page.getByText('已保存到手机的“下载”文件夹').first().click({trial: true});   // above the picture
      await shot(page, info, 'picture-kept');
      const kept = await page.evaluate(() => (window as unknown as {kept: {name: string; pieces: string[]; ended: boolean}}).kept);
      expect([kept.name, kept.ended, Buffer.from(kept.pieces.join(''), 'base64').equals(PNG)]).toEqual(['效果图2.png', true, true]);
    } else {
      const [got] = await Promise.all([page.waitForEvent('download'), button.click()]);
      expect(got.suggestedFilename()).toBe('效果图2.png');
    }
    expect(asked).toHaveLength(3);

    // The computer has gone away: the small one stays, and says why.
    await page.keyboard.press('Escape');
    await expect(viewer).toHaveCount(0);
    away = true;
    await page.reload();
    await page.getByRole('button', {name: '查看图片 效果图1.png'}).click();
    await expect(viewer.getByText('电脑离线，无法加载原图')).toBeVisible();
    await page.waitForTimeout(600);
    await shot(page, info, `picture-away-${app ? 'app' : 'web'}`);
    away = false;
    await viewer.getByRole('button', {name: '重试'}).click();
    await expect.poll(() => picture.evaluate((el: HTMLImageElement) => el.naturalWidth)).toBe(1);
  });
}

test('stopping while the computer is away is confirmed', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await news(page, (user, bot) => {
    user.machines.forEach(m => { m.online = false; });
    Object.assign(bot.runs[0]!, {state: 'running', stop_requested: true, ended_at: null});
  });
  await page.goto('/chat/c_direct_bot');
  await expect(page.getByText(/已请求停止，.*恢复连接后生效/)).toBeVisible();
  await shot(page, info, 'stop-away');
});

test('a refused message gives its words and its files back', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await page.route('**/api/files?*', route => json(route, {id: 'f_1', name: '报价.txt', mime: 'text/plain', size: 6}));
  await page.route('**/api/chats/c_direct_bob/messages', route => json(route, {code: 'forbidden', message: '对方已不是好友'}, 403));
  await page.goto('/chat/c_direct_bob');
  const box = page.getByRole('textbox', {name: '发消息'});
  await box.fill('请看附件');
  await box.evaluate(el => {
    const data = new DataTransfer();
    data.items.add(new File(['报价'], '报价.txt', {type: 'text/plain'}));
    el.dispatchEvent(new ClipboardEvent('paste', {clipboardData: data, bubbles: true, cancelable: true}));
  });
  await expect(page.getByText('报价.txt')).toBeVisible();
  await page.getByRole('button', {name: '发送'}).click();
  await expect(page.getByText('对方已不是好友').first()).toBeVisible();
  await expect(box).toHaveValue('请看附件');
  await expect(page.getByText('报价.txt')).toHaveCount(1);
});

test('a switch moves at once, and back when it could not be saved', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await page.goto('/me/notifications');
  const one = page.getByRole('switch').nth(1);
  await expect(one).toBeChecked();
  let answer = () => {};
  await page.route('**/api/me', async route => {
    if (route.request().method() !== 'PATCH') return route.fallback();
    await new Promise<void>(done => { answer = done; });
    return json(route, {code: 'broken', message: '没有保存'}, 500);
  });
  await one.click();
  await expect(one).not.toBeChecked({timeout: 500});
  await expect.poll(() => { answer(); return one.isChecked(); }).toBe(true);
  await expect(page.getByText('没有保存').first()).toBeVisible();
});

for (const then of ['question', 'step'] as const) {
  test(`a short sentence stays to be seen when a ${then} comes after it`, async ({page}, info) => {
    await installMocks(page, dark(info) ? 'dark' : 'light');
    await news(page, (_, bot) => {
      const reply = {...bot.messages.at(-1)!, id: 'm_short', seq: 9, sender_kind: 'bot' as const, sender_id: 'b_dev', parts: [{kind: 'text' as const, text: '找到三家。'}], created_at: Date.now()};
      bot.messages.push(reply);
      bot.last_seq = 9;
      bot.runs = [{id: 'r_short', bot_id: 'b_dev', session_id: 's_direct_dev', state: then === 'question' ? 'waiting' : 'running', requested_by: 'u_me', decider_id: 'u_me', stop_requested: false, yields: false, created_at: Date.now(), permission: 'ask', replies: [{message_id: 'm_short', from_pos: 0}]}];
      bot.parts = [{run_id: 'r_short', pos: 0, body: {kind: 'text', text: '找到三家。'}}, {run_id: 'r_short', pos: 1, body: then === 'question'
        ? {kind: 'ask', about: 'question', title: '想住哪一家？', detail: '', tool: '', paths: [], diffs: [], closed: false, fields: null, options: [{id: 'a', name: '听潮小院', kind: 'choice'}]}
        : {kind: 'step', title: '查天气', tool: 'search', status: 'running', paths: []}}];
    });
    await page.goto('/chat/c_direct_bot');
    await expect(page.locator(then === 'question' ? '.bub' : '.job').getByText('找到三家。')).toBeVisible();   // about the work it is in the card
    await expect(page.getByText(then === 'question' ? '想住哪一家？' : '正在查天气').first()).toBeVisible();
  });
}

const ANSWER = ['两天够玩，**老人和孩子分开安排**会轻松一些，晚上再一起吃饭。下面按天气列了两种走法。', '**两种做法**', '| 做法 | 要注意的 |\n|---|---|\n| `outside`：先去植物园 | 下雨就走不了，要带伞和薄外套 |\n| `inside`：先去博物馆，不怕下雨（推荐） | 周一闭馆，门票要提前两天约好 |',
  '推荐第二种。行程表改成：', '```yaml\nday:\n  type: indoor\n  first: museum-by-the-river\n```', '要提醒的写成一个小脚本：', '```sh\n#!/bin/sh\n# $1=日期  $2=地点  $3=人数，这一行故意写得很长，用来看看太长的一行怎么换行\ncase "$2" in\n  a) echo ticket ;;\n  *) exit 1 ;;\nesac\n```', '- 先约门票\n- 再订晚饭', '约好再出门。'].join('\n\n');
test('an answer is one message with framed tables and code, small talk is several', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await news(page, (_, bot) => {
    const say = (id: string, seq: number, text: string) => bot.messages.push({...bot.messages.at(-1)!, id, seq, sender_kind: 'bot' as const, sender_id: 'b_dev', parts: [{kind: 'text' as const, text}], created_at: Date.now()});
    say('m_talk', 9, '植物园吧，路平\n\n爬山就算了');
    say('m_answer', 10, ANSWER);
    bot.last_seq = 10;
  });
  await page.goto('/chat/c_direct_bot');
  const answer = page.locator('.bub', {hasText: '两天够玩'});
  for (const part of ['两种做法', '下雨就走不了', 'type: indoor', '约好再出门']) await expect(answer.getByText(part)).toBeVisible();
  await expect(page.locator('.bub', {hasText: '爬山就算了'})).not.toContainText('植物园');
  await expect(answer.locator('[data-streamdown="table-wrapper"] button')).toHaveCount(0);
  const line = answer.locator('pre').last(), wide = () => line.evaluate(e => { const box = e.closest('[data-streamdown="code-block-body"]')!; return box.scrollWidth - box.clientWidth; });
  await expect(line).toBeVisible();
  await page.screenshot({path: `e2e/shots/${info.project.name}-answer.png`});
  if (info.project.name.startsWith('mobile')) expect(await wide()).toBeGreaterThan(0);
  await answer.getByRole('button', {name: '自动换行'}).last().click();
  await expect.poll(wide).toBeLessThanOrEqual(0);
  await answer.locator('table').scrollIntoViewIfNeeded();
  await page.screenshot({path: `e2e/shots/${info.project.name}-answer-top.png`});
});

test('what is slow says so, and what did not come can be asked for again', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  const main = page.locator('.body'), box = page.getByRole('dialog');
  const places: Array<{at: string; asked: string; there: () => Promise<void>; where?: () => typeof main}> = [
    {at: '/me/feedback', asked: '**/api/feedback', there: () => expect(main.getByText('测试其实没有通过').first()).toBeVisible()},
    {at: '/chat/c_group/c/pl_todo', asked: '**/api/placements/pl_todo/items*', there: () => expect(main.locator('iframe, .row').first()).toBeVisible()},
  ];
  for (const {at, asked, there} of places) {
    let how: 'slow' | 'broken' | 'well' = 'slow', answer = () => {};
    await page.route(asked, async route => {
      if (how === 'slow') await new Promise<void>(done => { answer = done; });
      return how === 'broken' ? json(route, {code: 'broken', message: '服务器暂时无法读取'}, 500) : route.fallback();
    });
    await page.goto(at);
    await expect(main.getByText('正在加载…')).toBeVisible();
    await page.waitForTimeout(600);
    await shot(page, info, `slow-${asked.includes('todo') ? 'plugin' : 'page'}`);
    how = 'broken';
    answer();
    await expect(main.getByText('服务器暂时无法读取')).toBeVisible();
    await shot(page, info, `broken-${asked.includes('todo') ? 'plugin' : 'page'}`);
    how = 'well';
    await main.getByRole('button', {name: '重试'}).click();
    await there();
    await expect(main.getByText('服务器暂时无法读取')).toHaveCount(0);
  }
  // The search, too: it is no answer that nothing was found.
  await page.route('**/api/search', route => json(route, {code: 'broken', message: '服务器暂时无法读取'}, 500));
  await page.goto('/');
  await page.getByRole('button', {name: '搜索'}).first().click();
  await box.getByRole('textbox').or(box.getByRole('searchbox')).first().fill('额度');
  await expect(box.getByText('服务器暂时无法读取')).toBeVisible();
  await expect(box.getByText('无搜索结果')).toHaveCount(0);
  await page.waitForTimeout(400);
  await shot(page, info, 'broken-search');
});

test('what takes longer than one expects says that it goes on', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  let answer = () => {};
  await page.route('**/api/me', async route => {
    if (route.request().method() !== 'PATCH') return route.fallback();
    await new Promise<void>(done => { answer = done; });
    return route.fallback();
  });
  await page.goto('/me/notifications');
  await page.getByRole('switch').nth(1).click();
  await expect(page.getByText('正在处理…').first()).toBeVisible();
  await expect.poll(() => { answer(); return page.getByText('正在处理…').count(); }).toBe(0);
});

test('a viewer that cannot be loaded says so each time', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await news(page, (_, bot) => { bot.messages[1]!.parts = [{kind: 'file', id: 'f_one', name: '效果图.png', mime: 'image/png', size: 900, width: 1600, height: 1200, held: true}]; bot.parts[0]!.body = {kind: 'text', text: ''}; });
  await page.route('**/api/files/f_one*', route => route.fulfill({contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"><path fill="#888" d="M0 0h400v300H0z"/></svg>'}));
  await page.route(/\/assets\/Viewer-.*\.js/, route => route.fulfill({status: 404, body: ''}));
  await page.goto('/chat/c_direct_bot');
  for (let k = 0; k < 2; k++) {
    await page.getByRole('button', {name: '查看图片 效果图.png'}).click();
    await expect(page.getByText('图片无法打开').first()).toBeVisible();
    if (!k) { await page.waitForTimeout(400); await shot(page, info, 'no-viewer'); await expect(page.getByText('图片无法打开')).toHaveCount(0, {timeout: 15_000}); }
  }
});

test('copying works in a popup where the browser has no clipboard', async ({page}, info) => {
  await installMocks(page, dark(info) ? 'dark' : 'light');
  await page.route('**/api/invites', r => (r.request().method() === 'POST' ? r.fulfill({json: {code: 'abc123'}}) : r.fulfill({json: {open: true, items: []}})));
  await page.addInitScript(() => {
    Object.defineProperty(window, 'isSecureContext', {get: () => false});
    const copied: string[] = [];
    Object.assign(window, {copied});
    document.addEventListener('copy', () => { const el = document.activeElement; copied.push(el instanceof HTMLTextAreaElement ? el.value.slice(el.selectionStart, el.selectionEnd) : String(getSelection())); }, true);
  });
  await page.goto('/contacts/add');
  await page.getByRole('button', {name: '新建邀请链接'}).click();
  await page.getByRole('dialog').getByRole('button', {name: '复制', exact: true}).click();
  await expect(page.getByText('已复制').first()).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as {copied: string[]}).copied.at(-1))).toContain('/join/abc123');
});

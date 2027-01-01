import {expect, test} from '@playwright/test';
import type {ChatNews, News, Run} from '../src/protocol';
import {installMocks} from './mock';
import {DIRECT_BOB_CHAT, DIRECT_BOT_CHAT, FIRST_TOPIC, GROUP_CHAT, TOPIC_PREFS, TOPICS} from './mocks/chats';
import {MIN, NOW} from './mocks/helpers';
import {USER_NEWS} from './mocks/user';

const look = (name: string) => (name.includes('dark') ? 'dark' : 'light');
const pref = (chat_id: string, read_seq: number, more: object = {}) => ({chat_id, read_seq, mention_seq: 0, hidden_before_seq: 0, muted: false, pinned: false, gone: false, sort: null, ...more});
/** A private chat with a Bot of mine of its own. */
const withBot = (n: number, name: string, state: Run['state'], parts: ChatNews['parts'], said = '账单整理好了，共 46 笔'): ChatNews => {
  const bot = {...DIRECT_BOT_CHAT.bots[0], id: `b_x${n}`, name, shape: n, color: n}, ended = state === 'running' || state === 'waiting' ? null : NOW - n * MIN;
  return {...DIRECT_BOT_CHAT, id: `c_x${n}`, bots: [bot], members: [DIRECT_BOT_CHAT.members[0], {...DIRECT_BOT_CHAT.members[1], id: bot.id}], slots: [], placements: [], uses: [],
    messages: [DIRECT_BOT_CHAT.messages[0], {...DIRECT_BOT_CHAT.messages[1], id: `m_x${n}`, sender_id: bot.id, parts: [{kind: 'text', text: said}], created_at: NOW - n * MIN}],
    runs: [{...DIRECT_BOT_CHAT.runs[0], id: `r_x${n}`, bot_id: bot.id, state, ended_at: ended, created_at: NOW - 3 * MIN, replies: [{message_id: `m_x${n}`, from_pos: 0}]}], parts: parts.map((p, pos) => ({...p, run_id: `r_x${n}`, pos}))};
};
const step = (status: 'running' | 'done') => ({run_id: '', pos: 0, body: {kind: 'step' as const, title: 'session.rs', tool: 'edit' as const, status, paths: ['E:\\fan\\session.rs']}});
const LIST = [
  withBot(1, '开发助手', 'running', [step('running')]), withBot(2, '小管家', 'done', [step('done')]), withBot(3, '论文助手', 'failed', [step('done')]), withBot(4, '翻译', 'done', [], '好的，译文在上面'),
  {...DIRECT_BOB_CHAT, last_seq: 12},
];
const TOPICAL: News[] = [{...USER_NEWS, reset: false, prefs: TOPIC_PREFS} as News, FIRST_TOPIC, ...TOPICS];

test('the list tells how every Bot gets on, and what is new stands on the face', async ({page}, info) => {
  const prefs = [pref('c_x1', 2, {pinned: true, sort: 1}), pref('c_x2', 1), pref('c_x3', 2), pref('c_x4', 1, {muted: true}), pref('c_direct_bob', 0)];
  await installMocks(page, look(info.project.name), [...TOPICAL.slice(1), {...USER_NEWS, reset: false, prefs: [...TOPIC_PREFS, ...prefs]} as News, ...LIST]);
  await page.clock.setFixedTime(NOW);
  await page.goto('/');
  const row = (name: string) => page.locator('.chatrow .row').filter({has: page.getByRole('link', {name, exact: true})});
  await expect(row('开发助手')).toContainText('正在修改 session.rs');
  await expect(row('开发助手')).toContainText('分钟');
  await expect(row('开发助手').getByLabel('工作中')).toBeVisible();
  await expect(row('开发助手').getByLabel('已置顶')).toBeVisible();
  await expect(row('小管家')).toContainText('已完成　账单整理好了');
  await expect(row('小管家').locator('.listface > .badge')).toHaveText('1');
  await expect(row('论文助手').locator('.bad')).toHaveText('暂时无法回复');
  // Muted: only a dot. Small talk is not work, so nothing is told of its end.
  await expect(row('翻译').getByLabel('未读')).toBeVisible();
  await expect(row('翻译').locator('.badge')).toHaveCount(0);
  await expect(row('翻译')).not.toContainText('已完成');
  await expect(row('老周').locator('.badge')).toHaveText('12');
  await expect(row('星河')).toContainText('待确认');
  await page.screenshot({path: `e2e/shots/marks-${info.project.name}.png`});
  await page.getByRole('button', {name: '展开话题'}).click();
  await expect(page.locator('.kids .row').first()).toContainText('升级测试库待确认');
  await page.screenshot({path: `e2e/shots/marks-open-${info.project.name}.png`});
  // The arrow has a place of its own, with nothing beside it that belongs to something else.
  const face = (await row('星河').locator('.listface').boundingBox())!, arrow = (await row('星河').getByRole('button', {name: '收起话题'}).boundingBox())!;
  expect(arrow.x).toBeGreaterThan(face.x + face.width + 40);
  // Seen, it is over.
  await row('小管家').getByRole('link').click();
  await expect(page.locator('.msgs')).toContainText('账单整理好了');
  if (!info.project.name.startsWith('mobile')) await expect(row('小管家')).not.toContainText('已完成');
});

test('forwarding: one row for each Bot, a topic of it on demand, or several chats at once', async ({page}, info) => {
  await installMocks(page, look(info.project.name), TOPICAL);
  await page.goto('/chat/c_group');
  const pick = page.getByRole('dialog', {name: '转发给'}), to = page.getByRole('alertdialog', {name: '发送给'}), row = (name: string) => pick.getByRole('button', {name, exact: true});
  const open = async () => { await page.locator('.msgs .bub').first().click({button: 'right'}); await page.getByRole('menuitem', {name: '转发'}).click(); await expect(row('星河')).toBeVisible(); };
  const asked = (end: string) => page.waitForRequest(r => r.method() === 'POST' && r.url().endsWith(end));
  await open();
  await expect(row('修复登录超时')).toHaveCount(0);
  await expect(pick).toContainText('4 个成员');
  await page.waitForTimeout(400);
  await page.screenshot({path: `e2e/shots/forward-${info.project.name}.png`});
  // The Bot itself is a new topic.
  await row('星河').click();
  await expect(to).toContainText('新话题');
  if (info.project.name.startsWith('mobile')) await expect(to).toBeFocused();   // no keyboard before one wants to write
  await to.getByLabel('添加留言').fill('看看这个');
  await page.waitForTimeout(300);
  await page.screenshot({path: `e2e/shots/forward-ask-${info.project.name}.png`});
  const [begun, sent] = [asked('/chats/c_direct_bot/topics'), asked('/messages/forward')];
  await to.getByRole('button', {name: '发送'}).click();
  await begun;
  expect((await sent).postDataJSON()).toMatchObject({chats: ['c0_2'], note: '看看这个'});
  await expect(pick).toHaveCount(0);
  await expect(page).toHaveURL(/c_group$/);
  // One of its topics.
  await open();
  await pick.getByRole('button', {name: '展开话题'}).click();
  await expect(row('全部话题')).toBeVisible();
  await page.waitForTimeout(300);
  await page.screenshot({path: `e2e/shots/forward-topics-${info.project.name}.png`});
  await row('修复登录超时').click();
  await expect(to).toContainText('修复登录超时');
  await to.getByRole('button', {name: '取消'}).click();
  await expect(to).toHaveCount(0);
  // A search finds topics too.
  await pick.getByPlaceholder('搜索').fill('发布');
  await expect(row('写发布说明')).toBeVisible();
  await expect(row('老周')).toHaveCount(0);
  await pick.getByPlaceholder('搜索').fill('');
  // Several.
  await row('多选').click();
  await row('老周').click();
  await row('修复登录超时').click();
  await expect(pick.getByRole('button', {name: '发送 2'})).toBeVisible();
  await page.screenshot({path: `e2e/shots/forward-many-${info.project.name}.png`});
  const all = asked('/messages/forward');
  await pick.getByRole('button', {name: '发送 2'}).click();
  expect((await all).postDataJSON()).toMatchObject({chats: ['c_direct_bob', 'c0_1']});
});

test('names and commands have a ground of their own, in messages and where one writes', async ({page}, info) => {
  const phone = info.project.name.startsWith('mobile'), [mine, bots] = [GROUP_CHAT.messages[0], DIRECT_BOT_CHAT.messages[1]], bot = GROUP_CHAT.bots[0].id;
  const said = (seq: number, from: object, text: string, mentions?: string[]) => ({...from, id: `m_c${seq}`, seq, parts: [{kind: 'text' as const, text, ...(mentions ? {mentions} : {})}], created_at: NOW - (20 - seq) * MIN});
  const me = {...mine, sender_kind: 'user' as const, sender_id: 'u_me'}, bob = {...me, sender_id: 'u_bob'};
  await installMocks(page, look(info.project.name), [{...GROUP_CHAT, runs: [], parts: [], last_seq: 6, messages: [
    said(1, me, '@星河 /review 只看登录部分', [bot]), said(2, {...bots, sender_id: bot}, '修好了，@文档审校 看一下 `@文档审校` 的改动。@林知夏 可以合并了'), said(3, bob, '@林知夏 周六几点出发？', ['u_me']),
    said(4, me, '@星河 /unslop 准备发 1.4', [bot]), said(5, me, '@星河 /tmp 是什么目录', [bot]), said(6, bob, '@星河 /review 我来说不算命令', [bot])]} as News]);
  await page.goto('/chat/c_group');
  const bubble = (text: string) => page.locator('.msgs .bub').filter({hasText: text});
  await expect(bubble('只看登录部分').locator('.chip')).toHaveText(['@星河', '/review']);
  await expect(bubble('只看登录部分').locator('.lucide-square-slash')).toBeVisible();
  await expect(bubble('准备发 1.4').locator('.lucide-sparkles')).toBeVisible();
  await expect(bubble('修好了').locator('.chip')).toHaveText(['@文档审校', '@林知夏']);
  await expect(bubble('修好了').locator('.chip.me')).toHaveText('@林知夏');
  await expect(bubble('周六几点').locator('.chip.me')).toHaveText('@林知夏');
  for (const text of ['是什么目录', '不算命令']) await expect(bubble(text).locator('.chip')).toHaveText(['@星河']);
  const box = page.getByRole('textbox', {name: '发消息'}), marks = page.locator('.ghost mark');
  await box.click();
  await page.keyboard.type('@星');
  await page.getByRole('option', {name: '星河'}).click();
  await page.keyboard.type('/rev');
  await page.getByRole('option', {name: /review/}).click();
  await page.keyboard.type('只看登录');
  await expect(marks).toHaveText(['@星河', '/review']);
  await page.screenshot({path: `e2e/shots/chips-${info.project.name}.png`});
  // The ground lies exactly behind the words, also when there are several lines of them.
  const wide = await page.evaluate(() => { const a = document.querySelector('.ghost')!, b = document.querySelector<HTMLTextAreaElement>('.comp textarea')!; return [a.clientWidth - b.clientWidth, a.scrollHeight - b.scrollHeight, getComputedStyle(a).font === getComputedStyle(b).font, getComputedStyle(a).letterSpacing === getComputedStyle(b).letterSpacing]; });
  expect(wide).toEqual([0, 0, true, true]);
  // A name or a command goes as a whole; the space behind it by itself.
  await box.fill('@星河 /review 看');
  await box.evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(11, 11));
  await page.keyboard.press('Backspace');
  await expect(box).toHaveValue('@星河  看');
  await box.evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(3, 3));
  await page.keyboard.press('Backspace');
  await expect(box).toHaveValue('  看');
  await box.fill('');
  await bubble('修好了').getByRole('button', {name: '@文档审校'}).click();
  await expect(page).toHaveURL(/\/chat\/c_group\/bot\/b_api$/);
  expect(phone || page.viewportSize()!.width > 900).toBe(true);
});

test('1000 wide: the list keeps what matters', async ({page}, info) => {
  test.skip(info.project.name !== 'desktop-light');
  await page.setViewportSize({width: 1000, height: 760});
  await installMocks(page, 'dark', [FIRST_TOPIC, ...TOPICS, {...USER_NEWS, reset: false, prefs: [...TOPIC_PREFS, ...LIST.map(c => pref(c.id, c.last_seq))]} as News, ...LIST]);
  await page.clock.setFixedTime(NOW);
  await page.goto('/chat/c0_1');
  const kid = page.locator('.kids .row.on');
  await expect(page.locator('.chatrow .row').first()).toBeVisible();
  await expect(kid).toContainText('修复登录超时');
  await expect(page.locator('.chatrow').getByText('3 分钟')).toBeVisible();
  await page.screenshot({path: 'e2e/shots/marks-1000-dark.png'});
});

test('a new topic is in the list once there is something in it', async ({page}, info) => {
  const phone = info.project.name.startsWith('mobile'), fresh = {...TOPICS[0], id: 'c0_new', title: null, last_seq: 0, messages: [], runs: [], parts: [], dues: []} as unknown as News;
  await installMocks(page, look(info.project.name), [...TOPICAL.slice(1), {...USER_NEWS, reset: false, prefs: [...TOPIC_PREFS, pref('c0_new', 0)]} as News, fresh]);
  await page.goto('/chat/c0_new');
  const list = page.locator('.kids'), box = page.locator('textarea').first(), row = page.locator('.chatrow .row').filter({has: page.getByRole('link', {name: '星河', exact: true})}).first();
  const back = async () => { if (phone) await page.goto('/'); };
  await expect(page.getByRole('button', {name: '新话题的资料'})).toBeVisible();
  if (!phone) await expect(row).toHaveClass(/\bon\b/);   // one is still with this Bot
  await page.screenshot({path: `e2e/shots/topic-new-${info.project.name}.png`});
  await back();
  await page.getByRole('button', {name: '展开话题'}).click();
  await expect(list).toBeVisible();
  await expect(list.getByRole('link', {name: '新话题'})).toHaveCount(0);
  if (phone) await page.goto('/chat/c0_new');
  await box.fill('整理');
  await back();
  await expect(list.getByRole('link', {name: '新话题'})).toBeVisible();
  if (phone) await page.goto('/chat/c0_new');
  await box.fill('');
  await back();
  await expect(list).toBeVisible();
  await expect(list.getByRole('link', {name: '新话题'})).toHaveCount(0);
});

test('two taps on a Bot begin a topic, one opens the chat', async ({page}, info) => {
  const phone = info.project.name.startsWith('mobile'), begun: string[] = [];
  page.on('request', r => { if (r.method() === 'POST' && r.url().endsWith('/topics')) begun.push(new URL(r.url()).pathname); });
  await installMocks(page, look(info.project.name), TOPICAL);
  await page.goto('/');
  const row = (name: string) => page.locator('.chatrow').getByRole('link', {name, exact: true});
  // The second one lies on whatever the first has opened.
  const tap = async (name: string, times: number, apart = 120) => {
    const box = (await row(name).boundingBox())!, [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
    for (let k = 0; k < times; k++) {
      if (k) await page.waitForTimeout(apart);
      if (phone) await page.touchscreen.tap(x + 3 * k, y + 2 * k); else await page.mouse.click(x + 3 * k, y + 2 * k);
    }
  };
  const home = async () => { await page.waitForTimeout(450); if (phone) { await page.goBack(); await expect(row('星河')).toBeVisible(); } };
  await tap('星河', 1);
  await expect(page).toHaveURL(/chat\/c0_/);
  const main = new URL(page.url()).pathname;
  await home();
  await tap('星河', 2, 700);   // too slow for one
  await expect(page).toHaveURL(new RegExp(`${main}$`));
  expect(begun).toEqual([]);
  await page.waitForTimeout(450);
  if (phone) { await page.goto('/'); await expect(row('星河')).toBeVisible(); }
  await tap('星河', 2);
  await expect(page).toHaveURL(/c0_2$/);
  expect(begun).toEqual([`/api${main}`.replace('/chat/', '/chats/') + '/topics']);
  await home();   // to the list at once
  await tap('产品开发群', 2);
  await page.waitForTimeout(600);
  expect(begun).toHaveLength(1);
  await home();
  // The same from the menu, for a Bot only.
  await row('星河').click({button: 'right'});
  await expect(page.getByRole('menuitem').first()).toHaveText('新话题');
  await page.waitForTimeout(300);
  await page.screenshot({path: `e2e/shots/topic-menu-${info.project.name}.png`});
  await page.getByRole('menuitem', {name: '新话题'}).click();
  await expect.poll(() => begun.length).toBe(2);
  await home();
  await row('产品开发群').click({button: 'right'});
  await expect(page.getByRole('menuitem', {name: '置顶'})).toBeVisible();
  await expect(page.getByRole('menuitem', {name: '新话题'})).toHaveCount(0);
});

test('several passed on are one card that opens', async ({page}, info) => {
  const phone = info.project.name.startsWith('mobile'), bob = {name: '周行远'}, bot = {name: '星河', bot: {shape: 1, color: 4}}, day = 24 * 60 * MIN;
  const text = (words: string) => ({kind: 'text' as const, text: words}), picture = {kind: 'file' as const, id: 'f_img_1', name: '截图.png', mime: 'image/png', size: 18_000, width: 400, height: 300};
  const doc = {kind: 'file' as const, id: 'f_doc_1', name: '接口文档-api.md', mime: 'text/markdown', size: 18_400, width: null, height: null};
  const record = {kind: 'record' as const, title: '周行远和星河的聊天记录', items: [
    {from: bob, at: NOW - day, parts: [text('登录页在手机上折成两行')]}, {from: bot, at: NOW - day + 3 * MIN, parts: [text('原因是**标题固定了宽度**，已经改成自动换行，窄屏时按两行显示，不再截断。\n\n- 登录页\n- 注册页')]},
    {from: bob, at: NOW - 40 * MIN, parts: [picture]}, {from: bot, at: NOW - 38 * MIN, parts: [text('这一处也改好了，等你确认'), doc]}, {from: bob, at: NOW - 30 * MIN, parts: [text('可以，合并吧')]}]};
  const [first] = GROUP_CHAT.messages, said = (seq: number, sender_id: string, parts: ChatNews['messages'][0]['parts'], more = {}) => ({...first, id: `m_r${seq}`, seq, sender_kind: 'user' as const, sender_id, parts, created_at: NOW - (20 - seq) * MIN, ...more});
  await installMocks(page, look(info.project.name), [{...GROUP_CHAT, runs: [], parts: [], last_seq: 4, messages: [
    said(1, 'u_bob', [text('登录页的事后来怎么定的？')]), said(2, 'u_me', [record]), said(3, 'u_me', [text('已经定了，看这个')]),
    said(4, 'u_bob', [text('明白了')], {quote: {id: 'm_r2', seq: 2, sender_kind: 'user', sender_id: 'u_me', recalled: false, part: {...record, items: []}}})]} as News]);
  await page.goto('/chat/c_group');
  const card = page.getByRole('button', {name: record.title, exact: true}), pick = page.getByRole('dialog', {name: '转发给'}), asked = () => page.waitForRequest(r => r.url().endsWith('/messages/forward'));
  await expect(card).toContainText('星河：原因是标题固定了宽度');
  await expect(card).toContainText('周行远：[图片]');
  await expect(card).toContainText('5 条');
  await expect(card).not.toContainText('可以，合并吧');
  await expect(page.locator('.msgs .quote')).toContainText(record.title);
  await page.waitForTimeout(300);
  await page.screenshot({path: `e2e/shots/record-${info.project.name}.png`});
  await card.click();
  const all = page.getByRole('dialog', {name: '聊天记录'});
  await expect(all).toContainText('可以，合并吧');
  await expect(all.locator('.say strong, .say [data-streamdown="strong"]')).toHaveText('标题固定了宽度');
  await expect(all.getByRole('button', {name: '查看图片 截图.png'})).toBeVisible();
  await page.waitForTimeout(500);
  await page.screenshot({path: `e2e/shots/record-open-${info.project.name}.png`});
  if (!phone) {
    await page.setViewportSize({width: 1000, height: 760});
    await page.waitForTimeout(300);
    await page.screenshot({path: `e2e/shots/record-open-1000-${info.project.name}.png`});
  }
  await all.getByRole('button', {name: '查看图片 截图.png'}).click();
  const viewer = page.locator('.yarl__portal_open');
  await expect(viewer.locator('.yarl__slide_current img')).toBeVisible();
  await page.waitForTimeout(400);
  await viewer.locator('.yarl__slide_current img').click({trial: true});   // above the popup it was opened from
  await page.screenshot({path: `e2e/shots/record-picture-${info.project.name}.png`});
  const back = () => (phone ? page.goBack() : page.keyboard.press('Escape'));
  await back();
  await expect(viewer).toHaveCount(0);
  await expect(all).toBeVisible();
  // One of them goes on alone.
  await all.getByText('这一处也改好了').click({button: 'right'});
  await expect(page.getByRole('menuitem', {name: '复制'})).toBeVisible();
  await page.getByRole('menuitem', {name: '转发'}).click();
  await pick.getByRole('button', {name: '老周', exact: true}).click();
  const to = page.getByRole('alertdialog', {name: '发送给'}), one = asked();
  await expect(to).toContainText('这一处也改好了，等你确认');
  await to.getByRole('button', {name: '发送'}).click();
  expect((await one).postDataJSON()).toMatchObject({messages: ['m_r2'], item: 3, chats: ['c_direct_bob']});
  await expect(pick).toHaveCount(0);
  await back();
  await expect(all).toHaveCount(0);
  // Several chosen in the chat say what becomes of them.
  await page.locator('.msgs .bub').first().click({button: 'right'});
  await page.getByRole('menuitem', {name: '多选'}).click();
  await page.getByRole('button', {name: '选中这条'}).nth(2).click();
  await page.getByRole('button', {name: '转发', exact: true}).click();
  await pick.getByRole('button', {name: '老周', exact: true}).click();
  await expect(to).toContainText('2 条消息，合并为聊天记录');
});

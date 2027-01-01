import {expect, test, type Page} from '@playwright/test';
import type {News} from '../src/protocol';
import {DIRECT_BOT_CHAT, FIRST_TOPIC, GROUP_CHAT, TOPIC_PREFS, TOPICS} from './mocks/chats';
import {installMocks} from './mock';
import {USER_NEWS} from './mocks/user';

const look = (name: string) => (name.includes('dark') ? 'dark' : 'light');
const TOPICAL = [{...USER_NEWS, reset: false, prefs: TOPIC_PREFS} as News, FIRST_TOPIC, ...TOPICS];

test('a Bot of mine can be changed from its chat, whatever topic is open', async ({page}, info) => {
  await installMocks(page, look(info.project.name), TOPICAL);
  await page.goto('/chat/c0_2/info');
  for (const name of ['更换头像', '修改名称', '修改人设']) await expect(page.getByRole('button', {name})).toBeVisible();
  await expect(page.getByRole('button', {name: '当前话题'})).toBeVisible();
  await page.screenshot({path: `e2e/shots/card-${info.project.name}.png`});
  const saved = page.waitForRequest(r => r.method() === 'PATCH' && r.url().includes('/api/bots/'));
  await page.getByRole('button', {name: '修改名称'}).click();
  await page.getByRole('dialog', {name: '名称'}).getByRole('textbox').fill('新名字');
  await page.getByRole('button', {name: '保存'}).click();
  expect((await saved).postDataJSON()).toEqual({name: '新名字'});
  await expect(page.getByRole('dialog', {name: '名称'})).toHaveCount(0);
  // In a group the page of the member changes the same Bot: it has one face and one name everywhere.
  await page.goto(`/chat/c_group/bot/${DIRECT_BOT_CHAT.bots[0].id}`);
  for (const name of ['更换头像', '修改名称']) await expect(page.getByRole('button', {name})).toBeVisible();
  await expect(page.getByRole('button', {name: '修改群内昵称'})).toHaveCount(0);
  await page.screenshot({path: `e2e/shots/member-${info.project.name}.png`});
});

test('my own face leads to where I change it', async ({page}, info) => {
  await installMocks(page, look(info.project.name));
  await page.goto('/person/u_me');
  await expect(page).toHaveURL(/\/me\/profile$/);
  for (const name of ['更换头像', '修改名称']) await expect(page.getByRole('button', {name})).toBeVisible();
});

test('a field without a bar until it is full, and one round button back to the newest', async ({page}, info) => {
  const messages = Array.from({length: 60}, (_, n) => ({...DIRECT_BOT_CHAT.messages[n % 2], id: `m_long_${n}`, seq: n + 1, parts: [{kind: 'text' as const, text: `第 ${n + 1} 条，周末的安排再说一下，路上大概要多久`}]}));
  await installMocks(page, look(info.project.name), [{...DIRECT_BOT_CHAT, runs: [], parts: [], messages, last_seq: 60} as News]);
  await page.goto('/chat/c_direct_bot');
  const talk = page.locator('.talk'), field = page.getByPlaceholder('发消息'), back = page.getByRole('button', {name: '回到最新'});
  await expect(talk.locator('.bub, .say').last()).toBeVisible();
  const bar = () => field.evaluate(el => getComputedStyle(el).overflowY);
  expect(await bar()).toBe('hidden');
  await field.fill('一行\n两行\n三行');
  expect(await bar()).toBe('hidden');
  await field.fill('很多行\n'.repeat(20));
  expect(await bar()).toBe('auto');
  await field.fill('');
  await expect(back).toHaveCount(0);
  await talk.evaluate(el => { el.scrollTop = el.scrollHeight / 3; });
  await expect(back).toBeVisible();
  const at = (await back.boundingBox())!;
  expect([at.width, at.height]).toEqual([40, 40]);
  await page.screenshot({path: `e2e/shots/tolast-${info.project.name}.png`});
  await back.click();
  await expect(back).toHaveCount(0);
});

/** Plays where the fingers are, one moment after the other. */
async function hand(page: Page, browserName: string) {
  const cdp = browserName === 'chromium' ? await page.context().newCDPSession(page) : null;
  /** Real touches where the browser can be sent some, else the events a finger causes. */
  const fingers = async (now: Array<[number, number]>, was: Array<[number, number]>) => {
    if (cdp) {
      const all = (list: Array<[number, number]>) => list.map(([px, py], id) => ({x: px, y: py, id}));
      // An end names the fingers that are lifted, the others all that are down.
      return cdp.send('Input.dispatchTouchEvent', now.length < was.length ? {type: 'touchEnd', touchPoints: all(was).slice(now.length)} : {type: now.length > was.length ? 'touchStart' : 'touchMove', touchPoints: all(now)});
    }
    await page.evaluate(([after, before]) => {
      const type = after.length > before.length ? 'pointerdown' : after.length < before.length ? 'pointerup' : 'pointermove';
      const list = type === 'pointerdown' ? after.slice(before.length) : type === 'pointerup' ? before.slice(after.length) : after;
      list.forEach(([px, py], k) => {
        const id = type === 'pointerdown' ? before.length + k : type === 'pointerup' ? after.length + k : k;
        document.elementFromPoint(px, py)?.dispatchEvent(new PointerEvent(type, {bubbles: true, cancelable: true, pointerId: id + 10, pointerType: 'touch', isPrimary: id === 0, clientX: px, clientY: py, buttons: type === 'pointerup' ? 0 : 1}));
      });
    }, [now, was] as const);
  };
  return async (steps: Array<Array<[number, number]>>) => { for (let k = 0; k < steps.length; k++) await fingers(steps[k]!, steps[k - 1] ?? []); };
}

test('a picture stays open while two fingers enlarge it, also from the black beside it', async ({page, browserName}, info) => {
  test.skip(info.project.name === 'desktop-light', 'fingers only');
  await installMocks(page, look(info.project.name));
  const wide = '<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900"><path fill="#3f6b45" d="M0 0h1600v900H0z"/></svg>';
  await page.route('**/api/files/f_pic*', route => route.fulfill({contentType: 'image/svg+xml', body: wide}));
  const parts = DIRECT_BOT_CHAT.messages[1].parts, had = parts.length;
  parts.push({kind: 'file', id: 'f_pic', name: '截图.png', mime: 'image/png', size: 70, width: 1600, height: 900});
  try {
    await page.goto('/chat/c_direct_bot');
    await page.getByRole('button', {name: '查看图片 截图.png'}).click();
    const viewer = page.locator('.yarl__portal_open'), picture = viewer.locator('.yarl__slide_current img');
    await expect(picture).toBeVisible();
    const {width, height} = page.viewportSize()!, x = width / 2, flat = (await picture.boundingBox())!.width;
    const play = await hand(page, browserName);
    const stays = async () => { await page.waitForTimeout(600); await expect(viewer).toBeVisible(); };

    // One finger on the black above, one on the black below; the lower one is lifted first.
    const [up, low] = [height * .25, height * .75];
    await play([[[x, up]], [[x, up], [x, low]], [[x, up - 40], [x, low + 40]], [[x, up - 90], [x, low + 90]], [[x, up - 90]], []]);
    await stays();
    expect((await picture.boundingBox())!.width).toBeGreaterThan(flat * 1.2);
    // Made small again: the finger that is left moves down, and is still part of the same gesture.
    await play([[[x, up - 60]], [[x, up - 60], [x, low + 60]], [[x, up + 60], [x, low - 60]], [[x, height / 2 - 20], [x, height / 2 + 20]], [[x, height / 2 - 20]], [[x, height / 2 + 60]], [[x, height / 2 + 160]], []]);
    await stays();
    // The first finger slips down before the second one arrives.
    await play([[[x, up]], [[x, up + 40]], [[x, up + 90]], [[x, up + 90], [x, low]], [[x, up + 90], [x, low - 20]], [[x, up + 90]], []]);
    await stays();
    // Only touching the black.
    await play([[[x, up]], []]);
    await stays();
    // One finger pulling down closes it, once the picture has its own size again.
    expect((await picture.boundingBox())!.width).toBeCloseTo(flat, 0);
    await play([[[x, up]], [[x, up + 40]], [[x, up + 100]], [[x, up + 180]], []]);
    await expect(viewer).toHaveCount(0);
  } finally { parts.length = had; }
});

test('swiping goes on from the picture that is shown', async ({page, browserName}, info) => {
  test.skip(info.project.name === 'desktop-light', 'fingers only');
  await installMocks(page, look(info.project.name));
  await page.route('**/api/files/f_n*', route => route.fulfill({contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="900" height="900"><path fill="#3f6b45" d="M0 0h900v900H0z"/></svg>'}));
  const parts = DIRECT_BOT_CHAT.messages[1].parts, had = parts.length;
  for (const n of [1, 2, 3, 4]) parts.push({kind: 'file', id: `f_n${n}`, name: `图${n}.png`, mime: 'image/png', size: 70, width: 900, height: 900});
  try {
    await page.goto('/chat/c_direct_bot');
    await page.getByRole('button', {name: '查看图片 图1.png'}).click();
    const shown = page.locator('.yarl__portal_open .yarl__slide_current img'), play = await hand(page, browserName);
    const {width, height} = page.viewportSize()!, y = height / 2;
    const swipe = async (way: 1 | -1) => { const from = width / 2 - way * 120; await play([...[0, 20, 60, 120, 180, 230].map(d => [[from + way * d, y]] as Array<[number, number]>), []]); await page.waitForTimeout(700); };
    await expect(shown).toHaveAttribute('alt', '图1.png');
    for (const [way, name] of [[-1, '图2.png'], [-1, '图3.png'], [-1, '图4.png'], [1, '图3.png'], [1, '图2.png']] as const) { await swipe(way); await expect(shown).toHaveAttribute('alt', name); }
    // Only touching it changes nothing.
    await play([[[width / 2, y]], []]);
    await page.waitForTimeout(700);
    await expect(shown).toHaveAttribute('alt', '图2.png');
  } finally { parts.length = had; }
});

test('the first models at hand, the others one step further', async ({page}, info) => {
  const names = ['Default (recommended)', 'Opus 5.6', 'Sonnet 5.6', 'Fable 5.2', 'Haiku 5.5', 'Opus 5.5', 'Sonnet 5.5', 'Fable 5.1', 'Haiku 4.5', 'Sonnet 5', 'Opus 5', 'Fable 5', 'Opus 4.8', 'Opus 4.7', 'Opus 4.6'];
  const models = names.map((name, k) => ({id: k ? `m_${k}` : 'default', name})), efforts = ['default', 'low', 'medium', 'high', 'xhigh', 'max'].map(id => ({id, name: id}));
  const bots = DIRECT_BOT_CHAT.bots.map(b => ({...b, model: null, effort: null, harness: {...b.harness, models, efforts, model: 'm_2', effort: 'medium'}}));
  const chat = (model: string | null) => ({...DIRECT_BOT_CHAT, bots, slots: DIRECT_BOT_CHAT.slots.map(s => ({...s, model, effort: null}))}) as unknown as News;
  const changed = () => page.waitForRequest(r => r.method() === 'PATCH' && r.url().endsWith('/bots/b_dev'));
  const open = async (model: string | null) => {
    await installMocks(page, look(info.project.name), [chat(model)]);
    await page.goto('/chat/c_direct_bot');
    await page.getByRole('button', {name: '额度和上下文'}).click();
    await page.locator('.menu').getByRole('button', {name: /^当前模型/}).click();
    return page.getByRole('dialog', {name: '当前模型'});
  };
  const box = await open(null);
  await expect(box.locator('.row .t')).toHaveText([...names.slice(1, 5), '更多模型']);
  await expect(box.locator('.seg button')).toHaveText(['低', '中', '高', '极高', '最高']);
  await expect(box.locator('.seg')).toBeInViewport({ratio: 1});
  await page.waitForTimeout(500);
  await page.screenshot({path: `e2e/shots/models-${info.project.name}.png`});
  // What the Bot uses anyway is not kept for the topic.
  for (const [name, model] of [['Opus 5.6', 'm_1'], ['Sonnet 5.6', null]] as const) {
    const sent = changed();
    await box.getByRole('button', {name}).click();
    expect((await sent).postDataJSON()).toEqual({model});
  }
  await box.getByRole('button', {name: '更多模型'}).click();
  const more = page.getByRole('dialog', {name: '更多模型'}), sent = changed();
  await expect(more.locator('.row .t')).toHaveText(names.slice(5));
  await page.screenshot({path: `e2e/shots/models-more-${info.project.name}.png`});
  await more.getByRole('button', {name: 'Opus 4.8'}).click();
  expect((await sent).postDataJSON()).toEqual({model: 'm_12'});
  await expect(box.locator('.seg')).toBeVisible();
  // One of the others in use is named beside the way to them.
  const again = await open('m_12');
  await expect(again.locator('.row').last()).toContainText('Opus 4.8');
  await page.waitForTimeout(500);
  await page.screenshot({path: `e2e/shots/models-older-${info.project.name}.png`});
});

test('the face of a Bot moves until it says something, with a line beside it', async ({page}, info) => {
  const now = Date.now(), last = DIRECT_BOT_CHAT.messages.at(-1)!, bot = DIRECT_BOT_CHAT.bots[0].id, words = {current: ''};
  const chat = () => ({...DIRECT_BOT_CHAT, last_seq: last.seq + 2, asks: [],
    messages: [...DIRECT_BOT_CHAT.messages, {...last, id: 'w1', seq: last.seq + 1, sender_kind: 'user', sender_id: 'u_me', created_at: now - 9000, parts: [{kind: 'text', text: '再按类别分一下'}]}, {...last, id: 'w2', seq: last.seq + 2, sender_kind: 'bot', sender_id: bot, created_at: now - 8000, parts: []}],
    runs: [{...DIRECT_BOT_CHAT.runs[0], id: 'r_w', bot_id: bot, state: 'running', stop_requested: false, created_at: now - 8000, ended_at: undefined, replies: [{message_id: 'w2', from_pos: 0}]}],
    parts: words.current ? [{run_id: 'r_w', pos: 0, body: {kind: 'text', text: words.current}}] : []} as unknown as News);
  await installMocks(page, look(info.project.name), [chat()]);
  await page.goto('/chat/c_direct_bot');
  const face = page.locator('.m.talks').last().locator('.bot'), said = page.locator('.m.talks').last().locator('.bub');
  await expect(face).toHaveAttribute('data-move', 'hop');
  await expect(said).toHaveText(/^(正在思考|查一下资料|马上回来)$/);
  expect(await face.evaluate(el => getComputedStyle(el).animationName)).toBe('hop');
  await page.screenshot({path: `e2e/shots/waiting-${info.project.name}.png`});
  await page.emulateMedia({reducedMotion: 'reduce'});
  expect(await face.evaluate(el => getComputedStyle(el).animationName)).toBe('none');
  words.current = '## 按类别\n\n- 吃饭 18 笔\n- 交通 12 笔\n';
  await page.goto('about:blank');   // or the page that is open asks the server while nobody answers for it
  await page.unrouteAll({behavior: 'ignoreErrors'});
  await installMocks(page, look(info.project.name), [chat()]);
  await page.goBack();
  await expect(page.getByText('吃饭 18 笔')).toBeVisible();
  await expect(face).not.toHaveAttribute('data-move');
});

test('whatever I may rename has the same pen beside its name, and nothing else has one', async ({page}, info) => {
  await installMocks(page, look(info.project.name));
  await page.route('**/api/**', r => (r.request().method() === 'PATCH' ? r.fulfill({json: {}}) : r.fallback()));
  const pen = page.getByRole('button', {name: '修改名称'}), remark = page.getByRole('button', {name: '修改备注'}), field = page.getByRole('dialog').getByRole('textbox');
  const change = async (at: string, button: typeof pen, shot: string, sent: object) => {
    await page.goto(at);
    await expect(button).toBeVisible();
    await page.waitForTimeout(300);
    await page.screenshot({path: `e2e/shots/pen-${shot}-${info.project.name}.png`});
    await button.click();
    await field.fill('新名字');
    const saved = page.waitForRequest(r => r.method() === 'PATCH');
    await page.getByRole('button', {name: '保存'}).click();
    expect((await saved).postDataJSON()).toMatchObject(sent);
    await expect(page.getByRole('dialog')).toHaveCount(0);
  };
  await change('/chat/c_group/info', pen, 'group', {title: '新名字'});
  await change('/person/u_bob', remark, 'friend', {remark: '新名字'});
  await change('/chat/c_direct_bob/info', remark, 'chat', {remark: '新名字'});
  await expect(page.getByRole('link', {name: '名片'})).toHaveCount(0);
  await expect(page.getByText('共同群聊')).toBeVisible();
  await change('/me/machines/m_studio', pen, 'computer', {name: '新名字'});
  await change('/me/apis/api_oa', pen, 'api', {draft: {name: '新名字', base_url: 'https://api.openai.com/v1'}});
  await change('/me/abilities/pack/pk_dev', pen, 'pack', {name: '新名字'});
  // Old group settings URL redirects to group info where settings live directly.
  await page.goto('/chat/c_group/settings');
  await expect(page).toHaveURL(/\/chat\/c_group\/info$/);
  await expect(page.getByText('接力上限').first()).toBeVisible();
  await expect(page.getByText('群名称')).toHaveCount(0);
});

test('a group of somebody else and a Bot of somebody else have no pen', async ({page}, info) => {
  const theirs = {...GROUP_CHAT, owner_id: 'u_bob', bots: GROUP_CHAT.bots.map(b => ({...b, id: b.id === 'b_dev' ? 'b_theirs' : b.id, owner_id: 'u_bob'})), members: GROUP_CHAT.members.map(m => (m.id === 'b_dev' ? {...m, id: 'b_theirs'} : m)), slots: [], runs: [], rounds: [], messages: []} as News;
  await installMocks(page, look(info.project.name), [USER_NEWS, theirs]);
  const pens = page.getByRole('button', {name: /^(修改名称|修改群内昵称|修改备注|更换头像)$/});
  for (const [at, seen] of [['/chat/c_group/info', '产品开发群'], ['/bot/b_theirs', '主人'], ['/chat/c_group/bot/b_theirs', '群内身份']] as const) {
    await page.goto(at);
    await expect(page.getByText(seen).last()).toBeVisible();
    await expect(pens).toHaveCount(0);
  }
  await expect(page.getByText('备注')).toHaveCount(0);
});

test('the face of a new Bot shows that it can be changed', async ({page}, info) => {
  await installMocks(page, look(info.project.name));
  await page.goto('/contacts');
  await page.getByRole('button', {name: '添加', exact: true}).first().click();
  await page.getByRole('menuitem', {name: '新建 Bot'}).click();
  await expect(page.getByRole('dialog').getByRole('button', {name: '更换头像'})).toBeVisible();
  await page.waitForTimeout(400);
  await page.screenshot({path: `e2e/shots/pen-new-${info.project.name}.png`});
});

const OPTIONS = [{id: 'y', name: '允许', kind: 'allow_once'}, {id: 'a', name: '始终允许', kind: 'allow_always'}, {id: 'n', name: '拒绝', kind: 'reject_once'}];
/** A long chat whose last answer waits for me. */
function asking(detail: string) {
  const messages = Array.from({length: 40}, (_, n) => ({...DIRECT_BOT_CHAT.messages[n % 2], id: `m_ask_${n}`, seq: n + 1, parts: [{kind: 'text' as const, text: `第 ${n + 1} 条，周末的安排再说一下`}]}));
  return {...DIRECT_BOT_CHAT, messages, last_seq: 40,
    runs: [{...DIRECT_BOT_CHAT.runs[0], id: 'r_ask', state: 'waiting', stop_requested: false, ended_at: undefined, decider_id: 'u_me', replies: [{message_id: 'm_ask_39', from_pos: 0}]}],
    parts: [{run_id: 'r_ask', pos: 0, ver: 1, body: {kind: 'ask', about: 'permission', title: '运行命令', detail, tool: 'execute', paths: [], diffs: [], closed: false, fields: null, options: OPTIONS}}]} as unknown as News;
}

test('the two halves of 允许 keep their shape while the menu is open', async ({page}, info) => {
  await installMocks(page, look(info.project.name), [USER_NEWS as News, asking('npm run build')]);
  await page.goto('/chat/c_direct_bot');
  const more = page.getByRole('button', {name: '其他允许方式'});
  await expect(more).toBeVisible();
  const shape = () => page.locator('.split .btn').evaluateAll(all => all.map(el => { const s = getComputedStyle(el), r = el.getBoundingClientRect(); return `${s.borderRadius} ${Math.round(r.width)} ${Math.round(r.height)}`; }));
  const before = await shape();
  await more.click();
  await expect(page.getByRole('menuitem', {name: '允许，本次聊天不再询问'})).toBeVisible();
  expect(await shape()).toEqual(before);
  await page.screenshot({path: `e2e/shots/ask-menu-${info.project.name}.png`});
});

for (const [what, detail] of [['short', 'npm run build'], ['long', 'echo 一行\n'.repeat(60)]]) {
  test(`the chat moves under a finger on a ${what} question`, async ({page, context, browserName}, info) => {
    test.skip(browserName === 'webkit', 'no way to send it a real finger');
    await installMocks(page, look(info.project.name), [USER_NEWS as News, asking(detail)]);
    await page.goto('/chat/c_direct_bot');
    const box = page.locator('.askd'), talk = page.locator('.talk'), top = () => talk.evaluate(el => el.scrollTop);
    await expect(box).toBeVisible();
    await expect.poll(async () => { const a = await top(); await page.waitForTimeout(150); return a > 0 && a === await top(); }).toBe(true);
    const at = (await box.boundingBox())!, from = await top(), x = at.x + at.width / 2, y = at.y + at.height / 2;
    if (info.project.use.hasTouch) {
      // Touch by touch: a whole gesture made by the browser moves nothing here, not even on an ordinary message.
      const finger = await context.newCDPSession(page), touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', by?: number) => finger.send('Input.dispatchTouchEvent', {type, touchPoints: by === undefined ? [] : [{x, y: y + by}]});
      await touch('touchStart', 0);
      for (let by = 12; by <= 240; by += 12) { await touch('touchMove', by); await page.waitForTimeout(16); }
      await touch('touchEnd');
    } else { await page.mouse.move(x, y); await page.mouse.wheel(0, -250); }
    await expect.poll(async () => from - await top()).toBeGreaterThan(100);
  });
}

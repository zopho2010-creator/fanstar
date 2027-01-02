import {expect, test, type Page} from '@playwright/test';
import type {ChatNews, News} from '../src/protocol';
import {CONTENTS, DIRECT_BOB_CHAT, DIRECT_BOT_CHAT, FIRST_TOPIC, GROUP_CHAT, TOPIC_PREFS, TOPICS} from './mocks/chats';
import {installMocks} from './mock';
import {USER_NEWS} from './mocks/user';

// The pictures of README.md and docs/guide.md, taken from the real pages with invented people. Only on request:
//   FAN_PICTURES=1 npx playwright test readme --project desktop-light
test.skip(!process.env.FAN_PICTURES, 'writes docs/images');
test.use({deviceScaleFactor: 2});

const NOW = new Date(2026, 9, 15, 20, 36).getTime(), MIN = 60_000;
const text = (t: string, mentions?: string[]) => [{kind: 'text', text: t, ...(mentions ? {mentions} : {})}];
const from = (who: string, n: number, parts: object[], ago: number, more: object = {}) => ({id: `g${n}`, seq: n, sender_kind: who.startsWith('b_') ? 'bot' : 'user', sender_id: who, parts, created_at: NOW - ago * MIN, recalled: false, ...more});
const run = (id: string, bot: string, answer: string, ago: number, took: number, more: object = {}) => ({...DIRECT_BOT_CHAT.runs[0], id, bot_id: bot, created_at: NOW - ago * MIN, ended_at: NOW - ago * MIN + took * 1000, replies: [{message_id: answer, from_pos: 0}], ...more});
const step = (r: string, pos: number, title: string, tool: string, more: object = {}) => ({run_id: r, pos, body: {kind: 'step', id: `s${pos}`, title, tool, status: 'done', paths: [], more: true, took: 900, ...more}});
const says = (r: string, pos: number, t: string) => ({run_id: r, pos, body: {kind: 'text', text: t}});

const [dev, api] = GROUP_CHAT.bots, helper = {...api, name: '小禾', duty: '清单和提醒', persona: '清单和提醒'};
const WEATHER = '周六多云，18 到 26 度，傍晚可能有小雨，天幕要带上。\n\n记账做好了，谁付了钱就记一笔，会算出谁该给谁。', LIST = '列好了，一共 6 样，重的都归老周的车。';
const CAMP: ChatNews = {
  ...GROUP_CHAT, placements: GROUP_CHAT.placements.map(p => (p.id === 'pl_money' ? {...p, sub: '3 笔'} : p)), title: '周末露营', last_seq: 8,
  members: [...GROUP_CHAT.members.slice(0, 2), {kind: 'user', id: 'u_carol', nickname: null, left: false}, ...GROUP_CHAT.members.slice(2)],
  people: [...GROUP_CHAT.people, {id: 'u_carol', name: '陈语', username: 'carol', avatar: null}], bots: [dev, helper],
  messages: [
    from('u_bob', 1, text('周六露营，营地订好了，320 我先付了'), 21),
    from('u_carol', 2, [{kind: 'file', id: 'f_img_1', name: '营地.jpg', mime: 'image/jpeg', size: 240_000, width: 640, height: 240}], 19, {reactions: [{emoji: '👍', users: ['u_me', 'u_bob']}]}),
    from('u_me', 3, text('@星河 看下周六天气，再做个记账的，算出谁该给谁', ['b_dev']), 17),
    from('b_dev', 4, text(WEATHER), 14),
    from('u_carol', 5, text('@小禾 要带的东西列到待办里，分一下', ['b_api']), 6),
    from('b_api', 6, text(LIST), 5),
  ],
  runs: [run('r_1', 'b_dev', 'g4', 17, 168), run('r_2', 'b_api', 'g6', 6, 9)],
  parts: [step('r_1', 0, '周六 天气 青山湖', 'search'), step('r_1', 1, '做插件“记账”', 'other'), says('r_1', 2, WEATHER), says('r_2', 0, LIST)],
  changes: [{id: 'e_1', placement_id: 'pl_todo', run_id: 'r_2', by_kind: 'bot', by_id: 'b_api', added: 6, changed: 0, removed: 0, undone: false, created_at: NOW - 5 * MIN}], uses: [],
  drafts: [{id: 'd_1', run_id: 'r_1', user_id: 'u_me', component_id: 'c_money', hash: 'h_money', name: '记账', icon: 'wallet', color: 152, created_at: NOW - 14 * MIN}],
} as unknown as ChatNews;

const VOTE = '做好了，放了三套配色，每人一票，结果实时更新。', NOTED = '记进待办了：拼车，陈语提的，上线后再做。';
/** Friends who make a program together: one brings a Bot of their own, and an idea for later is kept. */
const TEAM: ChatNews = {
  ...CAMP, title: '露营小程序', bots: [dev, {...dev, id: 'b_api', owner_id: 'u_bob', name: '小画', shape: 4, color: 3, duty: '前端', persona: '前端'}],
  placements: [...GROUP_CHAT.placements.slice(0, 2), {...GROUP_CHAT.placements[3], id: 'pl_vote', component_id: 'c_vote', hash: 'h_vote', name: '配色投票', icon: 'vote', color: 288, sub: '暖橙领先', sort: 3}, {...GROUP_CHAT.placements[3], name: '距离上线', icon: 'calendar', color: 26, sub: '下周日', sort: 4}],
  messages: [
    from('u_bob', 1, text('小画是我的前端 Bot，拉进来了，改页面直接叫它'), 24),
    from('u_me', 2, text('@小画 做个登录页配色的投票，大家一起选', ['b_api']), 22),
    from('b_api', 3, text(VOTE), 19),
    from('u_carol', 4, text('突然想到，以后可以加个拼车，顺路的一起走'), 8),
    from('u_bob', 5, text('这个好！不过得等上线以后了'), 7, {reactions: [{emoji: '👍', users: ['u_me', 'u_carol']}]}),
    from('u_me', 6, text('@星河 刚才的想法先记下来', ['b_dev']), 6),
    from('b_dev', 7, text(NOTED), 5),
  ], last_seq: 7,
  runs: [run('r_1', 'b_api', 'g3', 22, 141), run('r_2', 'b_dev', 'g7', 6, 6)],
  parts: [step('r_1', 0, '查看登录页', 'read'), step('r_1', 1, '做插件“配色投票”', 'other'), says('r_1', 2, VOTE), says('r_2', 0, NOTED)],
  changes: [{id: 'e_1', placement_id: 'pl_todo', run_id: 'r_2', by_kind: 'bot', by_id: 'b_dev', added: 1, changed: 0, removed: 0, undone: false, created_at: NOW - 5 * MIN}],
  drafts: [{id: 'd_1', run_id: 'r_1', user_id: 'u_me', component_id: 'c_vote', hash: 'h_vote', name: '配色投票', icon: 'vote', color: 288, created_at: NOW - 19 * MIN}],
} as unknown as ChatNews;

const TODO = [['带天幕和地钉', 'u_bob'], ['借两把折叠椅', 'u_carol'], ['买炭和引火块', 'u_bob'], ['腌好鸡翅', 'u_me'], ['充满露营灯', 'u_me'], ['周五晚上再看一次天气', 'b_dev']];
const items = (collection: string, rows: object[]) => rows.map((body, n) => ({collection, id: `${collection}${n}`, body, by_kind: 'user', by_id: 'u_me', created_at: NOW + n, updated_at: NOW + n, deleted: false}));
const HELD: Record<string, object> = {
  pl_todo: {...CONTENTS.pl_todo, items: items('tasks', TODO.map(([title, who]) => ({title, who, state: 'open'})))},
  pl_money: {...CONTENTS.pl_money, items: items('rows', [{money: 320}, {money: 86.5}, {money: 142}])},
};
const number = (unit: string) => ({...CONTENTS.pl_money.manifest, collections: {rows: {name: '数', about: '', title: 'what', fields: {money: {type: 'number', unit, pos: 0}}}}});
const HELD_TEAM: Record<string, object> = {
  pl_todo: {...CONTENTS.pl_todo, items: items('tasks', [['定下登录页配色', 'u_bob'], ['接上天气接口', 'b_dev'], ['上线后：拼车', 'u_carol']].map(([title, who]) => ({title, who, state: 'open'})))},
  pl_vote: {manifest: number('票'), items: items('rows', [{money: 3}])},
  pl_money: {manifest: number('天'), items: items('rows', [{money: 10}])},
};
const CAMPSITE = '<svg xmlns="http://www.w3.org/2000/svg" width="640" height="240" preserveAspectRatio="xMidYMid slice" viewBox="0 0 640 300"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#27406b"/><stop offset=".55" stop-color="#c77f6b"/><stop offset="1" stop-color="#f3c58b"/></linearGradient></defs><rect width="640" height="300" fill="url(#s)"/><circle cx="470" cy="150" r="24" fill="#ffe9c4"/><path fill="#5a5570" d="M0 190l90-62 80 48 110-86 120 92 90-50 150 74v100H0z"/><path fill="#2f3d46" d="M0 226q160-44 330-10t310-14v98H0z"/><path fill="#f2a65a" d="M214 262l74-92 78 92z"/><path fill="#d9823b" d="M288 170l78 92h34l-92-92z"/><path fill="#5b3420" d="M268 262l20-52 22 52z"/><path fill="#1d2a30" d="M0 262q320-22 640 0v38H0zM60 246l24-76 24 76zM92 250l20-60 20 60zM540 250l26-84 26 84zM580 252l20-58 20 58z"/></svg>';

const FIXED = '超时是因为只等了 2 秒。已经改成 10 秒，失败时自动再试一次，登录相关的 12 个测试全部通过。';
const asked = DIRECT_BOT_CHAT.messages[0], said = DIRECT_BOT_CHAT.messages[1];
const WORK = {
  ...DIRECT_BOT_CHAT, last_seq: 2, uses: [],
  messages: [{...asked, id: 'w1', parts: text('登录总是超时，修一下'), created_at: NOW - 6 * MIN}, {...said, id: 'w2', parts: text(FIXED), created_at: NOW - 3 * MIN}],
  runs: [run('r_w', 'b_dev', 'w2', 6, 192)],
  parts: [{run_id: 'r_w', pos: 0, body: {kind: 'plan', items: ['找到超时的原因', '改等待时间并加上重试', '运行登录相关的测试'].map(t => ({text: t, state: 'done'}))}},
    step('r_w', 1, '查找 loginTimeout', 'search'), step('r_w', 2, '', 'read', {paths: ['src/login.ts']}), step('r_w', 3, '', 'edit', {paths: ['src/login.ts', 'src/retry.ts']}), step('r_w', 4, 'npm test login', 'execute', {took: 42_000}), says('r_w', 5, FIXED)],
} as unknown as ChatNews;
const ASK = {
  ...DIRECT_BOT_CHAT, last_seq: 2, uses: [],
  messages: [{...asked, id: 'q1', parts: text('把新版本发布到测试服务器'), created_at: NOW - 4 * MIN}, {...said, id: 'q2', parts: [], created_at: NOW - 4 * MIN + 1000}],
  runs: [run('r_q', 'b_dev', 'q2', 4, 0, {state: 'waiting', ended_at: undefined})],
  parts: [{run_id: 'r_q', pos: 0, body: {kind: 'plan', items: [{text: '运行全部测试', state: 'done'}, {text: '打包', state: 'done'}, {text: '上传到测试服务器', state: 'doing'}, {text: '检查能不能打开', state: 'open'}]}},
    step('r_q', 1, 'npm test', 'execute', {took: 61_000}), step('r_q', 2, 'npm run build', 'execute', {took: 18_000}),
    {run_id: 'r_q', pos: 3, body: {kind: 'ask', about: 'permission', title: '运行命令', detail: 'scp -r dist/ test-server:/srv/app', tool: 'execute', paths: [], diffs: [], closed: false, fields: null, options: [{id: 'y', name: '允许', kind: 'allow_once'}, {id: 'a', name: '始终允许', kind: 'allow_always'}, {id: 'n', name: '拒绝', kind: 'reject_once'}]}}],
} as unknown as ChatNews;

async function open(page: Page, look: 'light' | 'dark', path: string, direct: ChatNews, group = CAMP, held = HELD) {
  await page.clock.setFixedTime(NOW);
  await page.emulateMedia({colorScheme: look});
  const user = {...USER_NEWS, requests: [], memory: {rev: 2, pending: 0, bots: {}}, prefs: USER_NEWS.prefs.map(p => ({...p, read_seq: 99})),
    bots: USER_NEWS.bots.flatMap(b => (b.id !== 'b_api' ? [b] : group === CAMP ? [{...b, name: '小禾'}] : []))};
  const bob = {...DIRECT_BOB_CHAT, messages: [{...DIRECT_BOB_CHAT.messages[0], parts: text('车位也约好了，八点楼下见'), created_at: NOW - 50 * MIN}]};
  await installMocks(page, look, [user, group, direct, bob] as News[]);
  await page.route(/\/api\/placements\/(pl_todo|pl_money|pl_vote)\/items/, r => { const id = /pl_[a-z]+/.exec(r.request().url())![0]; return r.fulfill({json: {...held[id], rev: 1, hash: id.replace('pl_', 'h_')}}); });
  await page.route(/\/api\/files\/f_img_1/, r => r.fulfill({contentType: 'image/svg+xml', body: CAMPSITE}));
  await page.route('**/api/runs/r_w/steps/3', r => r.fulfill({json: {kind: 'step', title: '', tool: 'edit', status: 'done', paths: ['src/login.ts', 'src/retry.ts'], diffs: [{path: 'src/login.ts', old: 'const WAIT = 2;\n', new: 'const WAIT = 10;\n'}, {path: 'src/retry.ts', old: '', new: 'const TRIES = 2;\nexport const again = 1;\n'}]}}));
  await page.goto(path);
}
const shot = async (page: Page, name: string) => { await page.waitForTimeout(700); await page.screenshot({path: `../docs/images/${name}.png`}); };

for (const look of ['light', 'dark'] as const) {
  test(`on a computer, ${look}`, async ({page}) => {
    await page.setViewportSize({width: 1280, height: 950});
    await open(page, look, '/chat/c_group', WORK, TEAM, HELD_TEAM);
    await expect(page.locator('.insp').getByText('上线后：拼车')).toBeVisible();
    await shot(page, `group-${look}`);
    await page.goto('/chat/c_direct_bot');
    await page.locator('.job').getByRole('button', {name: /^已完成/}).click();
    await expect(page.locator('.job').getByText('+1', {exact: true}).first()).toBeVisible();
    // Only the chat itself: from the question to the answer.
    await page.waitForTimeout(700);
    const room = (await page.locator('.talks-in').boundingBox())!, top = (await page.getByText('登录总是超时，修一下').boundingBox())!, end = (await page.getByText(FIXED).last().boundingBox())!;
    await page.screenshot({path: `../docs/images/task-${look}.png`, clip: {x: room.x, y: top.y - 14, width: room.width, height: end.y + end.height + 14 - top.y + 24}});
  });
}

/** Two computers with their programs, each with what is left of it. */
const PC = USER_NEWS.machines[0], [CODEX, CLAUDE] = PC.harnesses, fine = {state: 'ready' as const, note: '', updating: false, update_note: '', programs: [], remembered: 0, history: false};
const left = (...rest: Array<[string, number]>) => [{...CODEX.accounts![0], quotas: rest.map(([group, n], i) => ({group, models: [], minutes: 300, left: n, resets_at: NOW + (i ? 70 : 2) * 60 * MIN}))}];
const HOME = {...PC, name: '家里的台式机', version: '1.0.0', update_available: false, awake: 'always' as const, harnesses: [
  {...CLAUDE, ...fine, version: '2.1.358', accounts: left(['5 小时', 82], ['每周', 64])},
  {...CODEX, ...fine, version: '0.180.0', accounts: left(['5 小时', 91], ['每周', 47])},
  {...CODEX, ...fine, id: 'antigravity', name: 'Antigravity', version: '1.6.6', accounts: left(['Gemini', 73])},
]};
const LAPTOP = {...HOME, id: 'm_laptop', name: '公司笔记本', platform: 'linux', screen: false, harnesses: HOME.harnesses.slice(0, 1)};
for (const look of ['light', 'dark'] as const) test(`computers, ${look}`, async ({page}) => {
  await page.setViewportSize({width: 1280, height: 640});
  await page.clock.setFixedTime(NOW);
  await page.emulateMedia({colorScheme: look});
  const bots = USER_NEWS.bots.map(b => (b.id === 'b_api' ? {...b, name: '小禾', machine_id: 'm_studio', harness: 'claude'} : b));
  await installMocks(page, look, [{...USER_NEWS, requests: [], prefs: USER_NEWS.prefs.map(p => ({...p, read_seq: 99})), machines: [HOME, LAPTOP], bots}] as News[]);
  await page.goto('/me/machines/m_studio');
  await expect(page.getByText('Antigravity')).toBeVisible();
  await shot(page, `computers-${look}`);
});

/** One program signed in twice: the first account is nearly used up, the other one has plenty left. */
const lasts = (hours: number, week: number) => [[300, hours, 2 * 60], [10080, week, 70 * 60]].map(([minutes, n, reset]) => ({group: 'Claude', models: [], minutes, left: n, resets_at: NOW + reset * MIN}));
const TWICE = {...HOME, harnesses: [{...HOME.harnesses[0], updates: false, login: true, many: true, accounts: [
  {...CODEX.accounts![0], quotas: lasts(6, 38), id: '', name: 'me@example.com', quota_at: NOW - 2 * MIN},
  {...CODEX.accounts![0], quotas: lasts(88, 71), id: 'work', name: 'work@example.com', quota_at: NOW - 2 * MIN},
]}, ...HOME.harnesses.slice(1)]};
/** Several topics with one Bot, each in a branch of its own. */
const SECS = Math.floor(NOW / 1000), H = 3600, topicOf = (chat_id: string, title: string) => ({chat_id, bot_id: 'b_dev', title, made: false});
const twig = (name: string, ago: number, files: number, from: string, of: object, more: object = {}) => ({name, head: `h-${name}`, at: SECS - ago * H, files, ahead: 1, unsaved: 0, merged: false, from, into: null, of, ...more});
const TREE = {git: true, folder: 'D:\\code\\camp', repo: 'r', main: {on: 'main', commit: 'c1', at: SECS - H, unsaved: 0}, own: 'night-mode', open: [], merged: [],
  commits: [{id: 'c1', at: SECS - H, title: '增加天气提醒'}, {id: 'c2', at: SECS - 28 * H, title: '登录页改版'}],
  branches: [twig('night-mode', .2, 5, 'c1', topicOf('c_direct_bot', '夜间模式')), twig('login-timeout', .1, 2, 'c2', topicOf('c0_1', '修复登录超时')), twig('api-docs', 26, 0, 'c2', topicOf('c0_2', '整理接口文档'), {merged: true, into: 'c1'})]};
for (const look of ['light', 'dark'] as const) test(`accounts and topics, ${look}`, async ({page}) => {
  await page.setViewportSize({width: 1280, height: 985});
  await page.clock.setFixedTime(NOW);
  await page.emulateMedia({colorScheme: look});
  const me = {...USER_NEWS, requests: [], memory: {rev: 2, pending: 0, bots: {}}, machines: [TWICE, LAPTOP], prefs: [...USER_NEWS.prefs, ...TOPIC_PREFS].map(p => ({...p, read_seq: 99}))}, [asking, answer] = DIRECT_BOT_CHAT.messages;
  const recent = TOPICS.slice(0, 3).map((t, n) => ({...t, messages: t.messages.map(m => ({...m, created_at: NOW - (n + 1) * 4 * MIN}))}));
  const night = {...FIRST_TOPIC, title: '夜间模式', uses: [], parts: [], slots: DIRECT_BOT_CHAT.slots.map(s => ({...s, directory: TREE.folder})), last_seq: 2, messages: [{...asking, parts: text('加一个夜间模式，跟着系统切换'), created_at: NOW - 16 * MIN}, {...answer, parts: text('做好了，改了 5 个文件，还没有合并。先打开看看，没问题再合并。'), created_at: NOW - 12 * MIN}],
    runs: [run('r_n', 'b_dev', answer.id, 16, 240)]};
  await installMocks(page, look, [me, night, ...recent] as unknown as News[]);
  await page.route(/\/api\/chats\/[^/]+\/bots\/[^/]+\/tree/, r => r.fulfill({json: TREE}));
  await page.goto(`/me/machines/m_studio/h/${CLAUDE.id}`);
  await expect(page.getByText('work@example.com')).toBeVisible();
  await shot(page, `accounts-${look}`);
  await page.setViewportSize({width: 1280, height: 800});
  await page.goto('/chat/c_direct_bot');
  await page.getByRole('button', {name: '展开话题'}).click();
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await page.getByRole('button', {name: /^目录/}).click();
  await expect(page.getByRole('dialog').getByText('其他话题，2 个文件未合并')).toBeVisible();
  await shot(page, `topics-${look}`);
});

/** The Bot writes the message, and it is sent once I agree. */
for (const look of ['light', 'dark'] as const) test(`a message to be agreed to, ${look}`, async ({page}) => {
  await page.setViewportSize({width: 1000, height: 900});
  await page.clock.setFixedTime(NOW);
  await page.emulateMedia({colorScheme: look});
  const ready = '写好了，你看一下，没问题就发送。', plan = '周六 9 点在东门集合，10 点前到营地。\n老周开车，带天幕和炭；陈语带两把折叠椅。\n傍晚可能有小雨，记得带外套。';
  const talk = {...DIRECT_BOT_CHAT, uses: [], messages: [from('u_me', 1, text('把刚才定的周六安排整理一下，发到露营群'), 3), from('b_dev', 2, text(ready), 2)], last_seq: 2, runs: [run('r_1', 'b_dev', 'g2', 3, 12)], parts: [says('r_1', 0, ready)],
    offers: [{id: 't_1', run_id: 'r_1', bot_id: 'b_dev', state: 'open', kind: 'message', what: {chat: 'c_group', user: null, name: '周末露营', text: plan, messages: []}}]};
  await installMocks(page, look, [{...USER_NEWS, requests: [], prefs: USER_NEWS.prefs.map(p => ({...p, read_seq: 99}))}, CAMP, talk] as unknown as News[]);
  await page.goto('/chat/c_direct_bot');
  const card = page.getByRole('region', {name: '发送到“周末露营”'});
  await expect(card).toContainText('记得带外套');
  await page.waitForTimeout(700);
  const room = (await page.locator('.talks-in').boundingBox())!, top = (await page.getByText('把刚才定的周六安排整理一下').last().boundingBox())!, end = (await card.boundingBox())!;
  await page.screenshot({path: `../docs/images/confirm-${look}.png`, clip: {x: room.x, y: top.y - 14, width: room.width, height: end.y + end.height + 14 - top.y + 14}});
});

test.describe('on a phone', () => {
  test.use({viewport: {width: 390, height: 780}, hasTouch: true, isMobile: true});
  test('chat, approval and plugins', async ({page}) => {
    await open(page, 'light', '/chat/c_group', ASK);
    await expect(page.getByText('列好了，一共 6 样')).toBeVisible();
    await shot(page, 'phone-group');
    await page.goto('/chat/c_direct_bot');
    await expect(page.getByRole('button', {name: '允许', exact: true})).toBeVisible();
    await shot(page, 'phone-approve');
    await page.goto('/chat/c_group/desk');
    await shot(page, 'phone-plugins');
  });
  test('several messages passed on as one', async ({page}) => {
    const bob = {name: '老周'}, bot = {name: '小禾', bot: {shape: 1, color: 4}}, day = 24 * 60 * MIN, title = '老周和小禾的聊天记录';
    const record = {kind: 'record', title, items: [
      {from: bob, at: NOW - day, parts: text('周六营地几点能进？')}, {from: bot, at: NOW - day + MIN, parts: text('下午两点以后。车可以停在营位旁边，不用另外交停车费。')},
      {from: bob, at: NOW - day + 3 * MIN, parts: text('能自己生火吗')}, {from: bot, at: NOW - day + 4 * MIN, parts: text('可以用炉子，不能直接在草地上生火：\n\n- 炭和引火块要自己带\n- 晚上十点以后要熄火')}]};
    await open(page, 'light', '/chat/c_group', ASK, {...CAMP, runs: [], parts: [], changes: [], drafts: [], last_seq: 4, messages: [from('u_carol', 1, text('营地有什么要注意的吗？'), 9), from('u_bob', 2, [record], 7), from('u_bob', 3, text('我昨天问过小禾，都在这里'), 7), from('u_carol', 4, text('好，那我带炭'), 5)]} as unknown as ChatNews);
    const card = page.getByRole('button', {name: title, exact: true});
    await expect(card).toBeVisible();
    await shot(page, 'phone-record');
    await card.click();
    await expect(page.getByRole('dialog', {name: '聊天记录'})).toContainText('晚上十点以后要熄火');
    await shot(page, 'phone-record-open');
  });
});

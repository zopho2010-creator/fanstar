import {expect, test, type Page, type Route} from '@playwright/test';
import type {ChatNews, News, UserNews} from '../src/protocol';
import {installMocks} from './mock';
import {DIRECT_BOB_CHAT, DIRECT_BOT_CHAT} from './mocks/chats';
import {GLOBAL_LINES, json, sse} from './mocks/helpers';
import {USER_NEWS} from './mocks/user';

// The way of a new user to a first Bot. The server is the mock.

const look = (name: string) => (name.includes('dark') ? 'dark' : 'light');
const NEW: UserNews = {...USER_NEWS, bots: [], machines: [], apis: [], shared: [], prefs: USER_NEWS.prefs.filter(p => p.chat_id === 'c_direct_bob'), me: {...USER_NEWS.me, preferences: {}}};
const STUDIO = USER_NEWS.machines[0], [CODEX, CLAUDE] = STUDIO.harnesses;
const PC = {...STUDIO, id: 'm_home', name: 'HOME', harnesses: [{...CLAUDE, history: true, remembered: 36}, {...CODEX, hidden: false}, {...CODEX, id: 'third', name: 'Antigravity', state: 'signed_out' as const, note: '', history: false}]};
const shot = async (page: Page, name: string, project: string) => { await page.waitForTimeout(350); expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(1); await page.screenshot({path: `e2e/shots/start-${name}-${project}.png`}); };
/** What the page sends, newest last; the answers are those of the server. */
async function open(page: Page, project: string, more: News[] = []) {
  const sent: Array<[string, unknown]> = [], answer: Record<string, object> = {'/me': {}, '/apis/test': {models: [], open: false}, '/apis': {id: 'api_oa'}, '/bots': {id: 'b_dev', chat_id: 'c_first'}};
  await installMocks(page, look(project), [NEW, ...more]);
  for (const [path, body] of Object.entries(answer)) await page.route(`**/api${path}`, (route: Route) => { if (route.request().method() === 'GET') return route.fallback(); sent.push([path, route.request().postDataJSON()]); return json(route, body); });
  return sent;
}

test('a new user sees what there is to do, although a friend is there already', async ({page}, info) => {
  const sent = await open(page, info.project.name);
  await page.goto('/');
  const guide = page.getByRole('region', {name: '开始使用'});
  await expect(guide.getByRole('button', {name: '新建第一个 Bot'})).toBeVisible();
  await expect(guide.locator('.row').first()).toContainText('添加电脑');
  await expect(guide.getByRole('button', {name: '导入以前的会话和记忆'})).toHaveCount(0);   // no computer yet
  await expect(page.getByRole('link', {name: '老周', exact: true})).toBeVisible();
  // The app for this very device: nothing on a computer.
  const app = info.project.name.includes('iphone') ? '添加到主屏幕' : info.project.name.includes('android') ? '下载安卓 APP' : null;
  if (app) await expect(guide.getByRole('button', {name: app})).toBeVisible();
  await shot(page, 'list', info.project.name);
  await guide.getByRole('button', {name: '关闭'}).click();
  expect(sent).toEqual([['/me', {preferences: {guide: 'closed'}}]]);
});

test('every step leads somewhere, whatever was pressed before', async ({page}, info) => {
  await open(page, info.project.name);
  // A browser that never answers.
  await page.addInitScript(() => { if ('Notification' in window) Notification.requestPermission = () => new Promise(() => {}); });
  await page.goto('/');
  const rows = page.getByRole('region', {name: '开始使用'}).locator('.row'), where: Record<string, string> = {'新建第一个 Bot': '/start', '添加电脑': '/me/machines/new', '开启通知': '/me/notifications', '添加到主屏幕': '/download', '下载安卓 APP': '/download', '下载 Windows 客户端': '/download'};
  await expect(rows.first()).toBeVisible();
  const names = (await rows.locator('.t').allInnerTexts()).reverse();
  expect(names.length).toBeGreaterThan(2);
  for (const name of names) {
    await rows.filter({hasText: name}).click();
    await expect(page).toHaveURL(new RegExp(`${where[name]}$`));
    if (name === '开启通知' && await page.getByRole('switch', {name: '本设备通知'}).isEnabled()) { await page.getByRole('switch', {name: '本设备通知'}).click(); await expect(page.getByText('等待浏览器授权')).toBeVisible(); await shot(page, 'push', info.project.name); }
    await page.goBack();
    await expect(rows.first()).toBeVisible();
  }
});

test('put away it stays away, and is found again under “我”', async ({page}, info) => {
  const sent = await open(page, info.project.name, [{...NEW, me: {...NEW.me!, preferences: {guide: 'closed'}}}]);
  await page.goto('/');
  await expect(page.getByRole('link', {name: '老周', exact: true})).toBeVisible();
  await expect(page.getByRole('region', {name: '开始使用'})).toHaveCount(0);
  await page.goto('/me');
  await page.getByRole('button', {name: '开始使用'}).click();
  await expect(page).toHaveURL(/\/$/);
  expect(sent).toEqual([['/me', {preferences: {guide: 'open'}}]]);
});

test('who has Bots already is not bothered', async ({page}, info) => {
  await installMocks(page, look(info.project.name));
  await page.goto('/');
  await expect(page.locator('.chatrow').first()).toBeVisible();
  await page.waitForTimeout(300);
  await expect(page.getByRole('region', {name: '开始使用'})).toHaveCount(0);
});

test('a first Bot with a model API', async ({page}, info) => {
  const sent = await open(page, info.project.name);
  await page.goto('/');
  await page.getByRole('button', {name: '新建第一个 Bot'}).click();
  await expect(page.getByRole('button', {name: /好友的电脑/})).toBeDisabled();
  await shot(page, 'ways', info.project.name);
  await page.getByRole('button', {name: /模型 API/}).click();
  await expect(page.getByRole('link', {name: '获取密钥'})).toHaveAttribute('href', /deepseek/);
  await page.getByRole('button', {name: 'Kimi'}).click();
  await expect(page.getByRole('link', {name: '获取密钥'})).toHaveAttribute('href', /moonshot/);
  await expect(page.getByRole('button', {name: '测试并继续'})).toBeDisabled();
  await page.getByLabel('密钥').fill('sk-test');
  await shot(page, 'api', info.project.name);
  await page.getByRole('button', {name: '测试并继续'}).click();
  await expect(page).toHaveURL(/\/start\/name\?api=api_oa$/);
  expect(sent.map(x => x[0])).toEqual(['/apis/test', '/apis']);
  expect(sent[1][1]).toMatchObject({name: 'Kimi', base_url: 'https://api.moonshot.cn/v1', key: 'sk-test'});
});

test('a first Bot on a computer: program, names, and what was there before', async ({page}, info) => {
  const sent = await open(page, info.project.name, [{...NEW, machines: [PC]}]);
  await page.goto('/');
  await page.getByRole('button', {name: '新建第一个 Bot'}).click();
  await expect(page).toHaveURL(/\/start\/program\/m_home$/);
  await expect(page.getByText('有以前的会话和记忆')).toBeVisible();
  await expect(page.locator('.row', {hasText: 'Antigravity'}).getByRole('button', {name: '登录'})).toBeVisible();
  await expect(page.locator('.row', {hasText: 'Claude Code'}).locator('.ck')).toHaveClass(/y/);
  await shot(page, 'program', info.project.name);
  await page.getByRole('button', {name: '继续', exact: true}).click();
  await expect(page.getByLabel('Bot 对你的称呼')).toHaveValue('林知夏');
  await expect(page.getByRole('button', {name: '创建'})).toBeDisabled();
  await page.getByLabel('名称', {exact: true}).fill('小管家');
  await page.getByLabel('Bot 对你的称呼').fill('小夏');
  await shot(page, 'name', info.project.name);
  await page.getByRole('button', {name: '创建'}).click();
  await expect(page).toHaveURL(/\/start\/past\/b_dev\?chat=c_first$/);
  expect(sent.slice(0, 2)).toEqual([['/me', {preferences: {guide: 'open'}}], ['/me', {call_name: '小夏'}]]);
  expect(sent[2]).toMatchObject(['/bots', {name: '小管家', machine_id: 'm_home', harness: CLAUDE.id}]);
});

test('what a program had before is brought to the new Bot, or left for later', async ({page}, info) => {
  const machines = [{...STUDIO, harnesses: [{...CODEX, history: true, remembered: 36}, CLAUDE]}], bots = USER_NEWS.bots!.map(b => (b.id === 'b_dev' ? {...b, machine_id: 'm_studio', harness: 'codex'} : b)).filter(b => b.id === 'b_dev');
  const sent = await open(page, info.project.name, [{...NEW, machines, bots, me: {...NEW.me!, preferences: {guide: 'open'}}}]);
  await page.goto('/');
  await page.getByRole('button', {name: '导入以前的会话和记忆'}).click();
  await expect(page).toHaveURL(/\/start\/past\/b_dev$/);
  await page.getByRole('button', {name: '整理接口文档', exact: true}).click();
  await expect(page.getByRole('link', {name: '导入记忆'})).toBeVisible();
  await expect(page.getByText('导入到')).toHaveCount(0);
  await expect(page.getByRole('button', {name: '跳过'})).toBeVisible();
  await shot(page, 'past', info.project.name);
  const brought = page.waitForRequest(r => r.url().endsWith('/sessions/import'));
  await page.getByRole('button', {name: '导入 1 段'}).click();
  expect((await brought).url()).toContain('/bots/b_dev/');
  await expect(page).toHaveURL(/\/chat\/c_direct_bot$/);
  await expect.poll(() => sent.at(-1)).toEqual(['/me', {preferences: {guide_past: true}}]);
});

test('adding a computer: three steps, and the page goes on by itself', async ({page}, info) => {
  await open(page, info.project.name);
  await page.goto('/start');
  await page.getByRole('button', {name: /我的电脑/}).click();
  await expect(page).toHaveURL(/\/me\/machines\/new$/);
  // The system of the computer the page is open on is chosen at first, and tests run on Linux too.
  await page.getByRole('button', {name: 'Windows', exact: true}).click();
  await expect(page.locator('.way3 li')).toHaveCount(3);
  await expect(page.getByText('等待电脑连接')).toBeVisible();
  await shot(page, 'computer', info.project.name);
  await page.getByRole('button', {name: '安装方法'}).click();
  await expect(page.getByRole('link', {name: /的安装说明$/})).toHaveCount(4);
  await shot(page, 'programs', info.project.name);
  await page.getByRole('button', {name: '关闭'}).click();
  // For Windows there is the command as well; a Mac cannot be added yet.
  await page.getByRole('button', {name: '改用命令安装'}).click();
  await expect(page.getByText(/^irm http.*\/install \| iex$/)).toBeVisible();
  await expect(page.getByLabel('配对码')).toBeVisible();
  await page.getByRole('button', {name: '改用客户端安装'}).click();
  await page.getByRole('button', {name: 'Mac'}).click();
  await expect(page.getByText('暂不支持连接 Mac')).toBeVisible();
  await shot(page, 'computer-mac', info.project.name);
  await page.getByRole('button', {name: 'Linux'}).click();
  await expect(page.locator('.way3 li')).toHaveCount(3);
  await expect(page.getByLabel('配对码')).toBeVisible();
  await shot(page, 'computer-linux', info.project.name);
  // The next answer of the server has it.
  await page.route('**/api/stream', route => route.fulfill({contentType: 'text/event-stream; charset=utf-8', body: sse([{...NEW, reset: false, rev: 2, machines: [PC]}, {type: 'ready', lines: GLOBAL_LINES}])}));
  await expect(page).toHaveURL(/\/start\/program\/m_home$/, {timeout: 20_000});
  await expect(page.getByText('HOME 已连接')).toBeVisible();
});

test('one that was just added and has not come online yet waits, and is not to be added again', async ({page}, info) => {
  await installMocks(page, look(info.project.name), [{...NEW, machines: [{...PC, online: false, version: null, platform: 'linux', harnesses: []}]} as News]);
  await page.goto('/me/machines/m_home');
  await expect(page.getByText('离线，Linux')).toBeVisible();
  await expect(page.getByText('等待连接')).toBeVisible();
  await expect(page.getByText('等待重新添加')).toHaveCount(0);
});

test('the first chat has something to say in it, until something was said', async ({page}, info) => {
  const fresh: ChatNews = {...DIRECT_BOT_CHAT, last_seq: 0, messages: [], runs: [], parts: [], uses: [], older: false} as ChatNews;
  const guided = {...USER_NEWS, me: {...USER_NEWS.me!, preferences: {guide: 'open'}}} as News;
  await installMocks(page, look(info.project.name), [guided, fresh]);
  await page.goto('/chat/c_direct_bot');
  await page.getByRole('button', {name: '帮我做一个记账插件'}).click();
  await expect(page.locator('textarea')).toHaveValue('帮我做一个记账插件');
  await shot(page, 'hello', info.project.name);
  await installMocks(page, look(info.project.name), [guided, DIRECT_BOB_CHAT]);
  await page.goto('/chat/c_direct_bob');
  await expect(page.getByRole('button', {name: '帮我做一个记账插件'})).toHaveCount(0);
});

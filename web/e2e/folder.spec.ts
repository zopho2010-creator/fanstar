import {expect, test, type Page, type TestInfo} from '@playwright/test';
import {installMocks} from './mock';

// The folder of a topic, the branches around it, and another folder for this topic alone.

const themeOf = (info: TestInfo) => (/dark/.test(info.project.name) ? 'dark' : 'light');
// Both themes; a computer also at 1000.
const shot = async (page: Page, info: TestInfo, name: string) => {
  const size = page.viewportSize()!, desk = info.project.name.startsWith('desktop');
  for (const width of desk ? [1280, 1000] : [size.width]) for (const theme of ['light', 'dark']) {
    await page.setViewportSize({width, height: size.height}); await page.evaluate(t => { document.documentElement.dataset.theme = t; }, theme); await page.waitForTimeout(350);
    await page.screenshot({path: `../test-results/folder-${name}-${width}-${theme}.png`, animations: 'disabled'});
  }
  await page.setViewportSize(size); await page.evaluate(t => { document.documentElement.dataset.theme = t; }, themeOf(info));
};
const now = Math.floor(Date.now() / 1000), H = 3600;
const of = (chat_id: string, title: string, made = false) => ({chat_id, bot_id: 'b_dev', title, made});
const twig = (name: string, ago: number, files: number, from: string, more: object = {}) => ({name, head: `h-${name}`, at: now - ago * H, files, ahead: 1, unsaved: 0, merged: false, from, into: null, ...more});
const commits = [{id: 'c1', at: now - 2 * H, title: '增加导出按钮'}, {id: 'c2', at: now - 30 * H, title: '增加登录重试'}];
const base = {git: true, folder: 'E:\\projects\\fan', repo: 'r', main: {on: 'main', commit: 'c1', at: now - 2 * H, unsaved: 0}, own: null, commits, open: [], merged: [{name: 'feat/old', at: now - 90 * H}, {name: 'fan/old', at: now - 99 * H, of: of('c0_5', '写发布说明')}]};
const MADE = {...base, branches: [twig('feat/night-mode', .1, 5, 'c1', {of: of('CHAT', '三千元手机选购', true)}), twig('fan/b', 20, 1, 'c2', {of: of('c0_2', '整理接口文档')}), twig('fan/c', 25, 0, 'c2', {of: of('c0_1', '修复登录超时'), merged: true, into: 'c1'}), twig('by-hand', 28, 2, 'c2')]};
const PLAIN = {git: false, folder: 'E:\\projects\\fan', entries: [{name: 'web', folder: true, git: true}, {name: 'notes', folder: true, git: false}, {name: '待整理.md', folder: false, git: false}], more: 0};

async function open(page: Page, info: TestInfo, answer: (chat: string, inside: string | null) => object, status = 200) {
  await installMocks(page, themeOf(info));
  await page.route(/\/api\/chats\/[^/]+\/bots\/[^/]+\/tree/, route => { const url = new URL(route.request().url()), chat = url.pathname.split('/').at(-4)!; return route.fulfill({status, json: JSON.parse(JSON.stringify(answer(chat, url.searchParams.get('inside'))).replaceAll('CHAT', chat))}); });
  await page.goto('/chat/c_direct_bot');
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await expect(page.getByRole('button', {name: /^目录/})).toBeVisible();
}

test('the branches of the repository, and what one of them changed', async ({page}, info) => {
  const errors: string[] = []; page.on('pageerror', e => errors.push(e.message));
  await open(page, info, () => MADE);
  await shot(page, info, '1');
  await page.getByRole('button', {name: /^目录/}).click();
  const box = page.getByRole('dialog');
  await expect(box.getByText('本话题新建，5 个文件未合并')).toBeVisible();
  await expect(box.locator('.row.on')).toHaveText(/feat\/night-mode/);
  await expect(box.getByText('其他话题，1 个文件未合并')).toBeVisible();
  await shot(page, info, '2');
  // Every row is as high as the lines beside it think.
  const heights = await box.locator('.relative > .row').evaluateAll(rows => rows.map(r => r.getBoundingClientRect().height));
  expect(new Set(heights)).toEqual(new Set([56]));
  await box.getByRole('button', {name: '已合并的分支'}).click();
  await expect(page.getByRole('dialog').getByText('写发布说明')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', {name: '返回'}).click();

  const sent: object[] = [];
  await page.route('**/bots/*/changes?*', route => route.fulfill({json: {git: true, on: 'feat/night-mode', total: 1, files: [{path: 'src/a.ts', added: 2, removed: 1}], branch: {name: 'feat/night-mode', head: 'h1', ahead: 1, files: 1, unsaved: false, of: of('c', '', true)}}}));
  await page.route('**/bots/*/diff?*', route => route.fulfill({json: {path: 'src/a.ts', old: 'a\n', new: 'b\n'}}));
  await page.route('**/bots/*/merge', route => { sent.push(route.request().postDataJSON() as object); return route.fulfill({status: 409, json: {code: 'branch_unsaved', message: ''}}); });
  await page.getByRole('dialog').getByRole('button', {name: 'feat/night-mode'}).click();
  await expect(page).toHaveURL(/changes\/[^/]+\?branch=feat%2Fnight-mode/);
  await expect(page.getByRole('button', {name: '放弃'})).toBeVisible();
  await shot(page, info, '3');
  await page.getByRole('button', {name: '合并'}).click();
  await expect(page.getByRole('alertdialog')).toContainText('请先让 Bot 提交');
  expect(sent).toEqual([{head: 'h1', branch: 'feat/night-mode'}]);
  expect(errors).toEqual([]);
});

test('a folder without Git is listed, and another one is chosen for this topic', async ({page}, info) => {
  const saved: object[] = [];
  await open(page, info, () => PLAIN);
  await page.route('**/api/chats/c_direct_bot/bots/*', route => { if (route.request().method() !== 'PATCH') return route.fallback(); saved.push(route.request().postDataJSON() as object); return route.fulfill({json: {}}); });
  await page.route('**/api/machines/*/ask', route => route.fulfill({json: {path: null, parent: null, folders: []}}));
  await page.getByRole('button', {name: /^目录/}).click();
  await expect(page.getByRole('dialog').getByText('待整理.md')).toBeVisible();
  await shot(page, info, '4');
  await page.getByRole('button', {name: '更换目录'}).click();
  await page.getByRole('button', {name: 'docs', exact: true}).click();
  await expect(page.getByRole('alertdialog')).toContainText('将开始新的上下文');
  await shot(page, info, '5');
  await page.getByRole('alertdialog').getByRole('button', {name: '更换'}).click();
  await expect.poll(() => saved).toEqual([{directory: 'E:\\projects\\docs'}]);
});

test('what lies in the folder is opened: a repository, a folder in a folder, a file', async ({page}, info) => {
  const file = (name: string) => ({name, folder: false, git: false}), folder = (name: string) => ({name, folder: true, git: false});
  const REPO = {...base, folder: 'E:\\projects\\fan\\web', branches: [twig('feat/night-mode', .1, 5, 'c1'), twig('fan/c', 25, 0, 'c2', {of: of('c0_1', '修复登录超时'), merged: true, into: 'c1'})]};
  const inside: Record<string, object> = {web: REPO, notes: {...PLAIN, folder: 'E:\\projects\\fan\\notes', entries: [folder('2026'), file('预算.md')]}, 'notes/2026': {...PLAIN, folder: 'E:\\projects\\fan\\notes\\2026', entries: [file('会议记录.md')]}};
  await open(page, info, (_, at) => (at ? inside[at] : PLAIN));
  const asked: string[] = [], box = page.getByRole('dialog');
  await page.route('**/bots/*/file?*', route => { asked.push(new URL(route.request().url()).searchParams.get('path')!); return route.fulfill({contentType: 'text/markdown', body: '# 会议记录\n\n下周一上线。'}); });
  await page.route('**/bots/*/changes?*', route => { asked.push(new URL(route.request().url()).search); return route.fulfill({json: {git: true, on: 'main', total: 1, files: [{path: 'src/a.ts', added: 2, removed: 1}], branch: {name: 'feat/night-mode', head: 'h1', ahead: 1, files: 1, unsaved: false}}}); });
  await page.route('**/bots/*/diff?*', route => { asked.push(new URL(route.request().url()).search); return route.fulfill({json: {path: 'src/a.ts', old: 'a\n', new: 'b\n'}}); });
  await page.getByRole('button', {name: /^目录/}).click();
  await box.getByRole('button', {name: 'notes'}).click();
  await expect(box.getByText('预算.md')).toBeVisible();
  await expect(box.getByRole('button', {name: '更换目录'})).toHaveCount(0);
  await shot(page, info, '7');
  await box.getByRole('button', {name: '2026'}).click();
  await box.getByRole('button', {name: '会议记录.md'}).click();
  await expect(page.getByText('下周一上线。')).toBeVisible();
  expect(asked).toEqual(['notes/2026/会议记录.md']);
  await shot(page, info, '8');
  await page.getByRole('button', {name: '取消'}).last().click();
  // One step back at a time.
  await box.getByRole('button', {name: '返回'}).click();
  await expect(box.getByText('预算.md')).toBeVisible();
  await box.getByRole('button', {name: '返回'}).click();
  await box.getByRole('button', {name: /^web/}).click();
  await expect(box.getByText('本话题不在这个仓库里工作，这里只能查看。')).toBeVisible();
  await expect(box.getByText('本话题在这里')).toHaveCount(0);
  await expect(box.locator('.row.on')).toHaveCount(0);
  await shot(page, info, '9');
  await box.getByRole('button', {name: 'feat/night-mode'}).click();
  await expect(page.getByText('web，1 个文件，未合并')).toBeVisible();
  await expect(page.getByRole('button', {name: '合并'})).toHaveCount(0);
  await shot(page, info, '10');
  if (!info.project.name.startsWith('desktop')) await page.getByRole('button', {name: /a\.ts/}).click();
  await expect.poll(() => asked.slice(1).every(a => a.includes('branch=feat%2Fnight-mode') && a.includes('inside=web')) && asked.length).toBeGreaterThan(2);
});

test('many branches stay readable, and a computer that is away is said', async ({page}, info) => {
  const many = Array.from({length: 8}, (_, k) => twig(`feat/a-rather-long-name-of-a-branch-${k}`, 3 + k, k, k % 2 ? 'c2' : 'c1', {from: 'c2'}));
  await open(page, info, () => ({...base, main: {...base.main, unsaved: 3}, branches: many, open: [{name: 'x', at: now}]}));
  await page.getByRole('button', {name: /^目录/}).click();
  await expect(page.getByRole('dialog').getByText('main，本话题在这里，3 个文件未提交')).toBeVisible();
  await shot(page, info, '6');
  await page.getByRole('button', {name: '关闭'}).click();
  await page.route('**/api/chats/*/bots/*/tree', route => route.fulfill({status: 409, json: {code: 'machine_offline', message: '电脑离线'}}));
  await page.getByRole('button', {name: '额度和上下文'}).click();
  await page.getByRole('button', {name: /^目录/}).click();
  await expect(page.getByRole('dialog').getByText('电脑离线')).toBeVisible();
});

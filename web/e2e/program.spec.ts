import {expect, test, type Page, type TestInfo} from '@playwright/test';
import type {News} from '../src/protocol';
import {installMocks} from './mock';
import {USER_NEWS} from './mocks/user';

// Programs the owner adds to a computer.

const themeOf = (info: TestInfo) => (/dark/.test(info.project.name) ? 'dark' : 'light');
const shot = (page: Page, info: TestInfo, name: string) => page.screenshot({path: `../test-results/program-${name}-${info.project.name}-${page.viewportSize()!.width}.png`, animations: 'disabled'});
const seen = {id: 'trial', name: 'my-agent', version: '2.4.0', state: 'ready', note: '', models: [1, 2, 3].map(n => ({id: `m${n}`, name: `m${n}`})), model: 'm1', efforts: [], effort: null, permissions: ['ask', 'edits', 'full'], steer: false, ranges: false, custom: true};
/** What the computer answers; every request is kept. */
async function computer(page: Page, info: TestInfo, more: News[] = []) {
  const asked: {op: string; args: {line?: string; name?: string; id?: string}}[] = [], own = [{id: 'my-agent', name: '我的助手', line: 'D:\\tools\\my-agent.exe acp'}];
  await installMocks(page, themeOf(info), more);
  await page.route('**/api/machines/m_studio/ask', route => {
    const body = route.request().postDataJSON(); asked.push(body);
    const answer = (json: unknown, status = 200) => route.fulfill({status, json});
    if (body.op === 'acp.find') return answer({found: [{name: 'Gemini CLI', line: 'gemini --acp'}, {name: 'OpenCode', line: 'opencode acp'}], own});
    if (body.op === 'acp.try') return body.args.line === 'my-agent' ? answer({...seen, state: 'failed', note: '程序没有按 ACP 协议应答，请检查启动参数'}) : body.args.line === 'nothing' ? answer({code: 'not_found', message: '电脑上找不到这个程序'}, 409) : answer(seen);
    if (body.op === 'acp.set') { if (body.args.id) Object.assign(own[0], body.args); return answer({id: 'x'}); }
    return answer({});
  });
  return asked;
}

test('a program is found and added, or told by its command and checked first', async ({page}, info) => {
  const errors: string[] = []; page.on('pageerror', e => errors.push(e.message));
  const asked = await computer(page, info);
  await page.goto('/me/machines/m_studio');
  await expect(page.getByRole('button', {name: '添加程序'})).toBeVisible();
  await shot(page, info, '1');
  await page.getByRole('button', {name: '添加程序'}).click();
  const box = page.getByRole('dialog');
  await expect(box.getByText('gemini --acp')).toBeVisible();
  await expect(box.getByRole('button', {name: '检查'})).toBeDisabled();
  await page.waitForTimeout(350);
  await shot(page, info, '2');
  await box.getByRole('button', {name: '添加 OpenCode'}).click();
  await expect(box.locator('.row', {hasText: 'OpenCode'})).toContainText('已添加');
  expect(asked.at(-1)).toEqual({op: 'acp.set', args: {line: 'opencode acp'}});

  await box.getByLabel('启动命令').fill('nothing');
  await box.getByRole('button', {name: '检查'}).click();
  await expect(box.getByRole('alert')).toHaveText('电脑上找不到这个程序');
  expect(await box.getByRole('alert').evaluate(e => getComputedStyle(e).color === getComputedStyle(e.parentElement!).color)).toBe(false);   // it stands out
  await box.getByLabel('启动命令').fill('my-agent');
  await box.getByRole('button', {name: '检查'}).click();
  await expect(box.getByRole('alert')).toContainText('请检查启动参数');
  await shot(page, info, '3-wrong');
  await box.getByLabel('启动命令').fill('my-agent acp');
  await box.getByLabel('名称').fill('我的助手');
  await box.getByRole('button', {name: '检查'}).click();
  await expect(box.getByText('逐步确认、自动编辑、完全访问')).toBeVisible();
  await shot(page, info, '3');
  // Another command has to be checked again.
  await box.getByLabel('启动命令').fill('my-agent acp --x');
  await expect(box.getByRole('button', {name: '检查'})).toBeVisible();
  await box.getByRole('button', {name: '检查'}).click();
  await box.getByRole('button', {name: '添加', exact: true}).click();
  await expect(box).toHaveCount(0);
  expect(asked.at(-1)).toEqual({op: 'acp.set', args: {line: 'my-agent acp --x', name: '我的助手'}});
  expect(errors).toEqual([]);
});

test('one that was added is changed and removed', async ({page}, info) => {
  const news = structuredClone(USER_NEWS) as Extract<News, {type: 'user'}>;
  news.machines[0].harnesses.push({...seen, id: 'my-agent', name: '我的助手'} as never);
  const asked = await computer(page, info, [news]);
  await page.goto('/me/machines/m_studio/h/my-agent');
  await expect(page.getByText('D:\\tools\\my-agent.exe acp')).toBeVisible();
  await expect(page.getByText('账户', {exact: true})).toHaveCount(0);
  await shot(page, info, '4');
  await page.getByRole('button', {name: '启动命令'}).click();
  const box = page.getByRole('dialog');
  await box.getByLabel('启动命令').fill('my-agent');
  await box.getByRole('button', {name: '保存'}).click();
  await expect(page.getByText('请检查启动参数').first()).toBeVisible();
  await expect(box).toBeVisible();   // nothing is saved that does not work
  expect(asked.some(a => a.op === 'acp.set')).toBe(false);
  await box.getByLabel('启动命令').fill('my-agent acp');
  await box.getByRole('button', {name: '保存'}).click();
  await expect(box).toHaveCount(0);
  await expect(page.getByText('my-agent acp', {exact: true})).toBeVisible();
  expect(asked.find(a => a.op === 'acp.set')?.args).toEqual({id: 'my-agent', line: 'my-agent acp', name: '我的助手'});
  await page.getByRole('button', {name: '移除程序'}).click();
  await shot(page, info, '5');
  await page.getByRole('button', {name: '移除', exact: true}).click();
  await expect(page).toHaveURL(/\/me\/machines\/m_studio$/);
  expect(asked.some(a => a.op === 'acp.remove' && a.args.id === 'my-agent')).toBe(true);
});

test('the popup fits a narrow computer window', async ({page}, info) => {
  test.skip(info.project.name !== 'desktop-light', 'only computers');
  await computer(page, info);
  for (const width of [1000, 1200]) {
    await page.setViewportSize({width, height: 760});
    await page.goto('/me/machines/m_studio');
    await page.getByRole('button', {name: '添加程序'}).click();
    await expect(page.getByRole('dialog').getByText('gemini --acp')).toBeVisible();
    await page.waitForTimeout(350);
    await shot(page, info, '2');
  }
});

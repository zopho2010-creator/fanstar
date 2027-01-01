import path from 'node:path';
import {expect, test} from '@playwright/test';
import {World} from './world';

// A program is added on the page and works, with the real server and the real computer program.

test.describe.configure({timeout: 120_000});
const root = path.resolve(import.meta.dirname, '../../..'), line = `${path.join(root, 'target/debug', process.platform === 'win32' ? 'fan-mock.exe' : 'fan-mock')} acp`;

test('a program is added, changed and removed on the page', async ({browser}) => {
  const world = await World.start();
  try {
    const page = await world.enter(browser, 'boss');
    await page.goto(`${world.at.url}/me/machines`);
    await page.getByRole('button', {name: '添加程序'}).click();
    const box = page.getByRole('dialog');
    await box.getByLabel('启动命令').fill('no-such-program acp');
    await box.getByRole('button', {name: '检查'}).click();
    await expect(box.getByRole('alert')).toHaveText('电脑上找不到这个程序');
    await box.getByLabel('启动命令').fill(line);
    await box.getByLabel('名称').fill('自己的');
    await box.getByRole('button', {name: '检查'}).click();
    await expect(box.getByText('检查结果')).toBeVisible({timeout: 30_000});
    await box.getByRole('button', {name: '添加', exact: true}).click();
    await expect(box).toHaveCount(0);
    const row = page.locator('.row', {hasText: '自己的'});
    await expect(row.getByRole('button', {name: '新建 Bot'})).toBeVisible({timeout: 30_000});

    await row.getByRole('link').click();
    await expect(page.getByText(line)).toBeVisible();
    await page.getByRole('button', {name: '名称'}).click();
    await box.getByLabel('名称').fill('改过名');
    await box.getByRole('button', {name: '保存'}).click();
    await expect(page.locator('header .t')).toHaveText('改过名', {timeout: 30_000});
    await page.getByRole('button', {name: '移除程序'}).click();
    await page.getByRole('button', {name: '移除', exact: true}).click();
    await expect(page.getByRole('button', {name: '添加程序'})).toBeVisible();
    await expect(page.getByText('改过名')).toHaveCount(0);
  } finally { await world.stop(); }
});

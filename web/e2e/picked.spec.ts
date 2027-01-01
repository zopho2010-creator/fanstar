import {expect, test, type Page} from '@playwright/test';
import {installMocks} from './mock';

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
const pick = async (page: Page, files: {name: string; mimeType: string; buffer: Buffer}[]) => {
  const picking = page.waitForEvent('filechooser');
  await page.getByRole('button', {name: '添加', exact: true}).click();
  await page.getByRole('menuitem', {name: /^(图片或文件|文件)$/}).click();
  await (await picking).setFiles(files);
};

test('what is attached can be looked at before it is sent', async ({page}, info) => {
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light');
  let n = 0, let_go = () => {};
  const held = new Promise<void>(done => { let_go = done; });
  await page.route('**/api/files?*', async route => {
    const name = new URL(route.request().url()).searchParams.get('name')!, id = `f_up_${n++}`;
    if (name === '说明.md') await held;   // still on its way
    await route.fulfill({json: {kind: 'file', id, name, mime: /png$/.test(name) ? 'image/png' : 'application/octet-stream', size: 70}});
  });
  await page.goto('/chat/c_direct_bot');
  await pick(page, [{name: 'one.png', mimeType: 'image/png', buffer: PNG}, {name: '说明.md', mimeType: '', buffer: Buffer.from('# 标题一\n\n正文内容')}, {name: 'two.png', mimeType: 'image/png', buffer: PNG}, {name: '资料.zip', mimeType: 'application/zip', buffer: Buffer.from('PK')}]);
  const comp = page.locator('.comp');
  await expect(comp.getByRole('button', {name: '打开 资料.zip'})).toBeVisible();
  await page.screenshot({path: `../test-results/picked-${info.project.name}.png`});

  // Pictures: the one that was pressed, among the others.
  await comp.getByRole('button', {name: '查看图片 two.png'}).click();
  await expect(page.locator('.yarl__slide_current img')).toHaveAttribute('alt', 'two.png');
  await page.keyboard.press('Escape');
  await expect(page.locator('.yarl__slide_current')).toHaveCount(0);

  // A text can be read while it is being uploaded.
  await comp.getByRole('button', {name: '打开 说明.md'}).click();
  await expect(page.getByRole('dialog').getByRole('heading', {name: '标题一'})).toBeVisible();
  await page.screenshot({path: `../test-results/picked-text-${info.project.name}.png`});
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  let_go();

  await comp.getByRole('button', {name: '打开 资料.zip'}).click();
  await expect(page.getByText('暂不支持预览此类文件')).toBeVisible();

  // Taking one away does not open it.
  await comp.getByRole('button', {name: '移除 one.png'}).click();
  await expect(comp.getByRole('button', {name: '查看图片 one.png'})).toHaveCount(0);
  await expect(page.locator('.yarl__slide_current')).toHaveCount(0);
});

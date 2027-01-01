import {expect, test, type Page} from '@playwright/test';
import {installMocks} from './mock';
import {HOME} from './mocks/admin';

type Told = Omit<typeof HOME, 'address' | 'newer' | 'busy' | 'failed' | 'page'> & {address: string | null; newer: string | null; busy: string | null; failed: {what: string; why: string} | null; page: string | null};
/** A server at somebody's home. `now` may be changed; what was asked of it is kept. */
async function atHome(page: Page, change: Partial<Told> = {}) {
  const home = {now: {...HOME, ...change} as Told, asked: [] as Array<Record<string, unknown>>};
  await page.route('**/api/admin/server', async route => {
    if (route.request().method() === 'GET') { await route.fulfill({json: {kept: home.now}}); return; }
    home.asked.push(route.request().postDataJSON());
    await route.fulfill({json: {}});
  });
  return home;
}

test('the first steps: an administrator, the address, the phones', async ({page}, info) => {
  const shot = (name: string) => page.screenshot({path: `e2e/shots/setup-${name}-${info.project.name}.png`});
  if (info.project.name.startsWith('desktop')) await page.setViewportSize({width: 480, height: 600});   // the window of the client
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light');
  const home = await atHome(page, {address: null, tailscale: {installed: false, signed_in: false}});
  const sent: unknown[] = [];
  await page.route('**/api/setup', async route => {
    if (route.request().method() === 'POST') sent.push(route.request().postDataJSON());
    await route.fulfill({json: {open: true}});
  });
  await page.goto('/setup#the-key');
  await page.getByLabel('昵称').fill('小夏');
  await page.getByLabel('账户名').fill('afan');
  await page.getByLabel('密码，至少 6 位').fill('secret-1');
  await page.getByLabel('再次输入密码').fill('secret-2');
  await page.getByRole('button', {name: '创建'}).click();
  await expect(page.getByRole('alert')).toHaveText('两次输入的密码不一致');
  expect(sent).toEqual([]);
  await page.getByLabel('再次输入密码').fill('secret-1');
  await shot('admin');
  await page.getByRole('button', {name: '创建'}).click();
  expect(sent).toEqual([{key: 'the-key', display_name: '小夏', username: 'afan', password: 'secret-1'}]);

  // One step after the other.
  await expect(page.getByRole('heading', {name: '让手机也能连上'})).toBeVisible();
  await expect(page.getByRole('link', {name: '下载'}).or(page.getByRole('button', {name: '下载'}))).toBeVisible();
  await expect(page.getByRole('button', {name: '登录'})).toBeDisabled();
  await shot('install');
  home.now = {...home.now, tailscale: {installed: true, signed_in: false}};
  await expect(page.getByText('这台电脑已安装 Tailscale')).toBeVisible();
  await expect(page.getByRole('button', {name: '开通'})).toBeDisabled();
  await shot('sign-in');
  home.now = {...home.now, busy: 'sign_in'};
  await page.getByRole('button', {name: '登录'}).click();
  expect(home.asked).toEqual([{what: 'sign_in'}]);
  await expect(page.getByLabel('正在进行')).toBeVisible();
  home.now = {...home.now, busy: null, failed: {what: 'sign_in', why: '等待超时，请重试'}};
  await expect(page.getByText('等待超时，请重试')).toBeVisible();
  home.now = {...home.now, failed: null, tailscale: {installed: true, signed_in: true}};
  await page.getByRole('button', {name: '开通'}).click();
  expect(home.asked.at(-1)).toEqual({what: 'open'});
  home.now = {...home.now, address: HOME.address};
  await expect(page.getByRole('heading', {name: '在手机上打开'})).toBeVisible();
  await shot('phone');
  await page.getByRole('button', {name: '完成'}).click();
  await expect(page).toHaveURL(/127\.0\.0\.1:\d+\/$/);
});

test('without the key of a new server there is nothing to set up', async ({page}) => {
  await installMocks(page, 'light');
  await page.route('**/api/setup', route => route.fulfill({json: {open: true}}));
  await page.goto('/setup');
  await expect(page).toHaveURL(/127\.0\.0\.1:\d+\/$/);
});

test('the server at home has a page of its own', async ({page}, info) => {
  const shot = (name: string) => page.screenshot({path: `e2e/shots/server-${name}-${info.project.name}.png`});
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light');
  const home = await atHome(page), last = () => home.asked.at(-1);
  await page.goto('/admin/server');
  await expect(page.getByText('运行中，HOME-PC')).toBeVisible();
  await expect(page.getByText('1.0.0，已是最新')).toBeVisible();
  await shot('page');
  await page.getByRole('switch', {name: '防止电脑睡眠'}).click();
  await expect.poll(last).toEqual({what: 'awake', on: false});
  await page.getByRole('button', {name: '添加手机'}).click();
  await expect(page.getByRole('dialog')).toContainText(HOME.address);
  await page.waitForTimeout(300);
  await shot('phone');
  await page.keyboard.press('Escape');
  await page.getByRole('button', {name: '备份位置'}).click();
  await page.getByLabel('文件夹').fill('E:\\备份');
  await page.waitForTimeout(300);
  await shot('folder');
  await page.getByRole('button', {name: '保存'}).click();
  await expect.poll(last).toEqual({what: 'folder', folder: 'E:\\备份'});
  await page.getByRole('button', {name: '从备份恢复'}).click();
  const popup = page.getByRole('dialog', {name: '从备份恢复'});
  await expect(popup.getByText('48.0 MB')).toBeVisible();
  await page.waitForTimeout(300);
  await shot('backups');
  await popup.locator('.row').first().getByRole('button').click();
  await page.waitForTimeout(300);
  await shot('restore');
  await page.getByRole('alertdialog').getByRole('button', {name: '恢复'}).click();
  await expect.poll(last).toEqual({what: 'restore', name: 'fan-20261231T203000Z'});
  await expect(popup).toHaveCount(0);

  home.now = {...home.now, newer: '1.1.0', address: null, backup: {...HOME.backup, failed: '无法使用备份位置：设备未就绪' as never}, failed: {what: 'update', why: '新版本无法启动，已恢复原版本'}};
  await page.reload();
  await expect(page.getByText('1.1.0 可用')).toBeVisible();
  await expect(page.getByRole('button', {name: '添加手机'})).toHaveCount(0);
  await shot('trouble');
  await page.getByRole('button', {name: '版本'}).click();
  await page.getByRole('alertdialog').getByRole('button', {name: '升级'}).click();
  await expect.poll(last).toEqual({what: 'update'});
});

test('elsewhere the page of the server is not offered', async ({page}) => {
  await installMocks(page, 'light');
  await page.goto('/admin');
  await expect(page.getByRole('link', {name: '设置'})).toBeVisible();
  await expect(page.getByRole('link', {name: '服务器'})).toHaveCount(0);
});

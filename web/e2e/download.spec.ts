import {expect, test, type Page} from '@playwright/test';
import {installMocks} from './mock';
import {USER_NEWS} from './mocks/user';

const UA = {
  android: 'Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Mobile Safari/537.36',
  iphone: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1',
  windows: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36',
};
/** Nobody is signed in: the page has to open all the same. */
async function open(page: Page, look: 'light' | 'dark' = 'light', at = '/download') {
  await installMocks(page, look);
  await page.route('**/api/stream', r => r.fulfill({status: 401, json: {code: 'signed_out', message: '请先登录'}}));
  await page.goto(at);
}
const fits = async (page: Page) => expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

test.describe('on a computer', () => {
  test.use({userAgent: UA.windows, isMobile: false, hasTouch: false});
  for (const [width, look] of [[1280, 'light'], [1000, 'dark']] as const) test(`all three at ${width}`, async ({page}) => {
    await page.setViewportSize({width, height: 800});
    await open(page, look);
    await expect(page.getByRole('button', {name: '下载 Windows 版'})).toHaveAttribute('href', /\/install\/windows$/);
    await expect(page.getByText('1.0.0，3.4 MB')).toBeVisible();
    await expect(page.getByText(/^curl -fsSL http.*\/install\.sh \| sh$/)).toBeVisible();
    await expect(page.getByText('暂不支持连接 Mac')).toBeVisible();
    await fits(page);
    await page.screenshot({path: `e2e/shots/download-${width}.png`});
    await page.getByRole('link', {name: '安卓'}).click();
    await expect(page.getByRole('img', {name: '二维码'})).toBeVisible();
    await page.screenshot({path: `e2e/shots/download-${width}-android.png`});
    await page.getByRole('button', {name: '返回'}).click();
    await expect(page.getByRole('button', {name: '下载 Windows 版'})).toBeVisible();
    // With the command at hand, and the system chosen already.
    await installMocks(page, look);
    await page.goto('/me/machines/new');
    await expect(page.getByRole('button', {name: '下载 Windows 版'})).toBeVisible();
    await page.screenshot({path: `e2e/shots/add-${width}.png`});
  });
});
test.describe('on an Android phone', () => {
  test.use({userAgent: UA.android});
  test('its own first, the others one tap away', async ({page}) => {
    await page.setViewportSize({width: 390, height: 844});
    await open(page, 'light', '/');
    await page.screenshot({path: 'e2e/shots/download-login.png'});
    await page.getByRole('button', {name: '下载客户端'}).click();
    await expect(page.getByRole('button', {name: '下载安卓版'})).toHaveAttribute('href', /\/install\/android$/);
    await fits(page);
    await page.screenshot({path: 'e2e/shots/download-android.png'});
    await page.getByRole('link', {name: 'Windows'}).click();
    await expect(page.getByText('在电脑上打开这个网址，点下载')).toBeVisible();
    await page.screenshot({path: 'e2e/shots/download-other.png'});
    await page.getByRole('link', {name: 'Linux'}).click();
    await expect(page.getByText('在电脑上打开这个网址，复制命令')).toBeVisible();
    await page.screenshot({path: 'e2e/shots/download-linux.png'});
  });
});
// A server without the app: every phone puts the pages on its home screen.
for (const [width, look, userAgent] of [[390, 'light', UA.android], [390, 'dark', UA.android], [1280, 'light', UA.windows], [1000, 'dark', UA.windows]] as const) test.describe(`no app for Android, ${width} ${look}`, () => {
  const phone = width === 390;
  test.use({userAgent, isMobile: phone, hasTouch: phone});
  test('goes onto the home screen', async ({page}) => {
    await page.setViewportSize({width, height: 844});
    await installMocks(page, look, [{...USER_NEWS, bots: [], me: {...USER_NEWS.me, preferences: {}}}]);
    await page.route('**/api/version', r => r.fulfill({json: {version: '1.0.0', oldest: {web: 1, ios: 1, android: 1}, download: {ios: null, android: null}, clients: {windows: {version: '1.0.0', size: 3565158}, linux: null, android: null}}}));
    await page.goto(phone ? '/download' : '/download?for=android');
    await expect(page.getByText('点浏览器的菜单')).toBeVisible();
    await expect(page.getByText('暂未提供')).toHaveCount(0);
    await fits(page);
    await page.screenshot({path: `e2e/shots/download-home-${width}-${look}.png`});
    if (!phone) return;
    await page.goto('/');
    await expect(page.getByRole('region', {name: '开始使用'}).getByRole('button', {name: '添加到主屏幕'})).toBeVisible();
  });
});
test.describe('inside WeChat', () => {
  test.use({userAgent: `${UA.android} MicroMessenger/8.0.50`});
  test('is sent to the browser', async ({page}) => {
    await page.setViewportSize({width: 390, height: 844});
    await open(page);
    await expect(page.getByText('请在浏览器中打开')).toBeVisible();
    await expect(page.locator('a[href*="/install/"]')).toHaveCount(0);
    await page.screenshot({path: 'e2e/shots/download-wechat.png'});
  });
});
test.describe('on an iPhone', () => {
  test.use({userAgent: UA.iphone});
  test('goes onto the home screen', async ({page}) => {
    await page.setViewportSize({width: 390, height: 844});
    await open(page, 'dark');
    await expect(page.getByText('选“添加到主屏幕”')).toBeVisible();
    await fits(page);
    await page.screenshot({path: 'e2e/shots/download-iphone.png'});
  });
  test('from “我”', async ({page}) => {
    await page.setViewportSize({width: 390, height: 844});
    await installMocks(page, 'light');
    await page.goto('/me');
    await expect(page.getByRole('link', {name: '下载客户端'})).toBeVisible();
    await page.screenshot({path: 'e2e/shots/download-me.png'});
    await page.getByRole('link', {name: '下载客户端'}).click();
    await expect(page.getByRole('heading', {name: '下载繁星'})).toBeVisible();
    await page.getByLabel('返回').click();
    await expect(page.getByRole('heading', {name: '下载繁星'})).toHaveCount(0);
  });
});
// On a computer with Linux the command stands there; a server without the program says so.
test.describe('on a computer with Linux', () => {
  test.use({userAgent: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36', isMobile: false, hasTouch: false});
  test('its command is there at once', async ({page}) => {
    await page.setViewportSize({width: 1280, height: 800});
    await installMocks(page, 'dark');
    await page.goto('/me/machines/new');
    await expect(page.getByText(/^curl -fsSL http.*\/install\.sh \| sh$/)).toBeVisible();
    await page.screenshot({path: 'e2e/shots/add-linux.png'});
    await page.route('**/api/version', r => r.fulfill({json: {version: '1.0.0', oldest: {web: 1, ios: 1, android: 1}, download: {ios: null, android: null}, clients: {windows: null, linux: null, android: null}}}));
    await page.reload();
    await expect(page.getByText('服务器暂未提供 Linux 版')).toBeVisible();
    await expect(page.getByLabel('配对码')).toHaveCount(0);
  });
});

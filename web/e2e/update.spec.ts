import {expect, test, type Page} from '@playwright/test';
import {DIRECT_BOT_CHAT} from './mocks/chats';
import {installMocks} from './mock';

const look = (name: string) => (name.includes('dark') ? 'dark' : 'light');
/** The page as the Android app has it. `next`: what its server offers; `kept`: fetched before. The test says how a download goes on. */
async function app(page: Page, theme: 'light' | 'dark', {here = '1.3', next = '1.10', kept = ''} = {}) {
  await installMocks(page, theme);
  await page.route('**/api/version', r => r.fulfill({json: {version: '1.0.0', oldest: {}, download: {ios: null, android: null}, clients: {windows: null, android: {version: next, size: 13_484_939}}}}));
  await page.addInitScript(([version, waits]) => {
    const t = {asked: [] as string[], say: (_: object) => {}, end: (_: boolean) => {}, allowed: false};
    Object.assign(window, {updating: t, Capacitor: {isNativePlatform: () => true, getPlatform: () => 'android', Plugins: {
      App: {getInfo: async () => ({version, build: '4'})},
      AppUpdate: {
        addListener: (_: string, told: (now: object) => void) => { t.say = told; },
        fetched: async () => (waits ? {version: waits} : {}),
        fetch: ({url}: {url: string}) => { t.asked.push(url); return new Promise<void>((done, fail) => { t.end = ok => (ok ? done() : fail(new Error('failed'))); }); },
        cancel: async () => { t.asked.push('cancel'); t.end(false); },
        install: async () => { t.asked.push('install'); if (!t.allowed) throw Object.assign(new Error('not allowed'), {code: 'NOT_ALLOWED'}); },
      },
    }}});
  }, [here, kept] as const);
}
type Told = {updating: {asked: string[]; say: (now: object) => void; end: (ok: boolean) => void; allowed: boolean}};
const box = (page: Page) => page.getByRole('dialog');

test('the Android app offers a newer version once, fetches it and hands it to the system', async ({page}, info) => {
  test.skip(info.project.name === 'desktop-light', 'phones only');
  await app(page, look(info.project.name));
  await page.goto('/me');
  await expect(box(page).getByText('有新版本 1.10')).toBeVisible();
  await expect(box(page).getByText('当前 1.3，安装包 12.9 MB')).toBeVisible();
  await page.waitForTimeout(500);
  await page.screenshot({path: `e2e/shots/update-offer-${info.project.name}.png`});
  await box(page).getByRole('button', {name: '以后再说'}).click();
  await expect(box(page)).toHaveCount(0);
  // Said once; the entry stays and shows it.
  await page.reload();
  const entry = page.getByRole('button', {name: '版本更新'});
  await expect(page.getByText('有新版本 1.10')).toBeVisible();
  await expect(page.locator('.tabs .dot')).toBeVisible();
  await page.waitForTimeout(400);
  await expect(box(page)).toHaveCount(0);
  await page.screenshot({path: `e2e/shots/update-me-${info.project.name}.png`});

  await entry.click();
  await box(page).getByRole('button', {name: '更新'}).click();
  await page.evaluate(() => (window as unknown as Told).updating.say({done: 8_400_000}));
  await expect(box(page).getByText('8.0 MB，共 12.9 MB')).toBeVisible();
  await page.screenshot({path: `e2e/shots/update-fetch-${info.project.name}.png`});
  // It fails, and works the second time, also while the popup is closed.
  await page.evaluate(() => (window as unknown as Told).updating.end(false));
  await expect(box(page).getByText('1.10 下载失败')).toBeVisible();
  await box(page).getByRole('button', {name: '重试'}).click();
  await page.keyboard.press('Escape');
  await expect(box(page)).toHaveCount(0);
  await page.evaluate(() => (window as unknown as Told).updating.end(true));
  await entry.click();
  await expect(box(page).getByText('1.10 已下载')).toBeVisible();
  await page.waitForTimeout(400);
  await page.screenshot({path: `e2e/shots/update-ready-${info.project.name}.png`});
  await box(page).getByRole('button', {name: '安装'}).click();
  await expect(page.getByText('请先允许繁星安装应用').first()).toBeVisible();
  await page.evaluate(() => { (window as unknown as Told).updating.allowed = true; });
  await box(page).getByRole('button', {name: '安装'}).click();
  await expect(box(page)).toHaveCount(0);
  const asked = await page.evaluate(() => (window as unknown as Told).updating.asked);
  expect(asked.map(a => a.replace(/^https?:\/\/[^/]+/, ''))).toEqual(['/install/android', '/install/android', 'install', 'install']);
});

test('a download can be cancelled, what was fetched before is not fetched again, and the newest app says so', async ({page}, info) => {
  test.skip(info.project.name === 'desktop-light', 'phones only');
  await app(page, look(info.project.name));
  await page.goto('/me');
  await box(page).getByRole('button', {name: '更新'}).click();
  await box(page).getByRole('button', {name: '取消'}).click();
  await expect(box(page)).toHaveCount(0);
  await page.getByRole('button', {name: '版本更新'}).click();
  await expect(box(page).getByText('有新版本 1.10')).toBeVisible();
  const other = await page.context().newPage();
  await app(other, look(info.project.name), {kept: '1.10'});
  await other.goto('/me');
  await other.getByRole('button', {name: '版本更新'}).click();
  await expect(box(other).getByText('1.10 已下载')).toBeVisible();
  const last = await page.context().newPage();
  await app(last, look(info.project.name), {here: '1.10', next: '1.9'});
  await last.goto('/me');
  await expect(last.getByText('1.10', {exact: true})).toBeVisible();
  await expect(last.locator('.dot')).toHaveCount(0);
  await last.getByRole('button', {name: '版本更新'}).click();
  await expect(box(last).getByText('当前 1.10，已是最新版本')).toBeVisible();
});

test('a browser has nothing to update; the size of messages is chosen in 外观 and kept', async ({page}, info) => {
  await installMocks(page, look(info.project.name));
  await page.goto('/me/look');
  await expect(page.getByText('版本更新')).toHaveCount(0);
  await expect(page.getByText('等待提示语')).toHaveCount(0);
  const sample = page.locator('.body .bub').first(), size = () => sample.evaluate(e => getComputedStyle(e).fontSize);
  expect(await size()).toBe('15px');
  await page.screenshot({path: `e2e/shots/size-${info.project.name}.png`});
  await page.getByRole('button', {name: '特大'}).click();
  expect(await size()).toBe('19px');
  await page.goto(`/chat/${DIRECT_BOT_CHAT.id}`);
  const said = page.locator('.talk .bub').first();
  await expect(said).toBeVisible();
  expect(await said.evaluate(e => getComputedStyle(e).fontSize)).toBe('19px');
  await page.evaluate(() => window.fanSize('usual'));
  expect(await said.evaluate(e => getComputedStyle(e).fontSize)).toBe('15px');
});

test('an app its server no longer understands is replaced from inside', async ({page}, info) => {
  test.skip(info.project.name === 'desktop-light', 'phones only');
  await app(page, look(info.project.name));
  await page.addInitScript(() => localStorage.setItem('fan.native.token', 'test'));
  await page.route('**/api/stream', r => r.fulfill({status: 426, json: {}}));
  await page.goto('/');
  await expect(page.getByText('请更新繁星')).toBeVisible();
  await page.screenshot({path: `e2e/shots/update-forced-${info.project.name}.png`});
  await page.getByRole('button', {name: '更新', exact: true}).click();
  await expect(box(page).getByText('有新版本 1.10')).toBeVisible();
  await box(page).getByRole('button', {name: '更新'}).click();
  await page.evaluate(() => (window as unknown as Told).updating.end(true));
  await expect(box(page).getByText('1.10 已下载')).toBeVisible();
});

test('the app shares an invitation with the sharing of its system', async ({page}, info) => {
  await installMocks(page, look(info.project.name));
  await page.addInitScript(() => {
    const shared: object[] = [];
    localStorage.setItem('fan.native.token', 'test');
    Object.assign(window, {shared, Capacitor: {isNativePlatform: () => true, getPlatform: () => 'android', Plugins: {Share: {share: async (what: object) => { shared.push(what); }}}}});
    Object.defineProperty(navigator, 'share', {value: undefined});
  });
  await page.route('**/api/invites', r => (r.request().method() === 'POST' ? r.fulfill({json: {code: 'abc123'}}) : r.fulfill({json: {open: true, items: []}})));
  await page.goto('/contacts/add');
  await page.getByRole('button', {name: '新建邀请链接'}).click();
  await page.getByRole('button', {name: '分享链接'}).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as {shared: object[]}).shared)).toEqual([{text: '林知夏邀请你来繁星', url: expect.stringMatching(/\/join\/abc123$/)}]);
});

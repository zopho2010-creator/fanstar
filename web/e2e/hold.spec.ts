import {expect, test, type Page} from '@playwright/test';
import type {News} from '../src/protocol';
import {installMocks} from './mock';
import {DIRECT_BOT_CHAT} from './mocks/chats';

test.use({launchOptions: async ({browserName}, use) => { await use(browserName === 'chromium' ? {args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream']} : {}); }});

const FIELD = '发消息，或按住说话';
/** A finger where there is one, else the mouse. */
async function finger(page: Page, browser: string) {
  if (browser !== 'chromium' || !await page.evaluate(() => matchMedia('(pointer: coarse)').matches)) {
    return {down: async (x: number, y: number) => { await page.mouse.move(x, y); await page.mouse.down(); }, move: (x: number, y: number) => page.mouse.move(x, y, {steps: 5}), up: () => page.mouse.up()};
  }
  const cdp = await page.context().newCDPSession(page), send = (type: 'touchStart' | 'touchMove' | 'touchEnd', at: Array<{x: number; y: number}>) => cdp.send('Input.dispatchTouchEvent', {type, touchPoints: at});
  return {down: (x: number, y: number) => send('touchStart', [{x, y}]), move: async (x: number, y: number) => { await send('touchMove', [{x, y: y + 30}]); await send('touchMove', [{x, y}]); }, up: () => send('touchEnd', [])};
}
async function open(page: Page, project: string, browser: string, more: News[] = []) {
  await installMocks(page, project.includes('dark') ? 'dark' : 'light', [{type: 'ready', speech: true} as News, ...more]);
  if (browser !== 'chromium') await page.addInitScript(() => {   // it has no microphone for tests
    class Recorder { state = 'inactive'; mimeType = 'audio/mp4'; ondataavailable?: (e: unknown) => void; onstop?: () => void;
      static isTypeSupported = () => true;
      start() { this.state = 'recording'; }
      stop() { this.state = 'inactive'; this.ondataavailable?.({data: new Blob(['x'.repeat(2000)])}); setTimeout(() => this.onstop?.()); } }
    Object.assign(window, {MediaRecorder: Recorder});
    Object.defineProperty(navigator, 'mediaDevices', {value: {getUserMedia: async () => ({getTracks: () => [{stop: () => {}}]})}});
  });
  const said: string[] = [], sent: Array<{client_id: string; text: string; files: string[]}> = [];
  const answers = {speech: {status: 200, json: {text: '先修登录超时'} as object, wait: 0}};
  await page.route('**/api/speech', async route => { said.push(route.request().headers()['content-type']); await new Promise(done => setTimeout(done, answers.speech.wait)); await route.fulfill({status: answers.speech.status, json: answers.speech.json}); });
  await page.route('**/api/files?*', route => route.fulfill({json: {kind: 'file', id: 'f_voice', name: '语音.m4a', mime: 'audio/mp4', size: 9000, width: null, height: null, seconds: 2}}));
  await page.route('**/api/chats/c_direct_bot/messages', route => { const one = route.request().postDataJSON(); if (!sent.some(s => s.client_id === one.client_id)) sent.push(one); return route.fulfill({json: {id: 'm_said', seq: 999}}); });
  await page.goto('/chat/c_direct_bot');
  await expect(page.getByRole('button', {name: '语音', exact: true})).toBeVisible();
  return {said, sent, answers};
}
const middle = async (page: Page, what: ReturnType<Page['locator']>) => { const b = (await what.boundingBox())!; return [b.x + b.width / 2, b.y + b.height / 2] as const; };

test('held down the message box writes what is said, moved up it does nothing', async ({page, browserName}, info) => {
  test.skip(info.project.name.startsWith('desktop'), 'a mouse held down chooses words there');
  const {said, sent, answers} = await open(page, info.project.name, browserName), hand = await finger(page, browserName);
  const field = page.getByPlaceholder(FIELD), [x, y] = await middle(page, field), shot = (name: string) => page.screenshot({path: `e2e/shots/hold-${name}-${info.project.name}.png`});
  await shot('before');

  answers.speech.wait = 1200;
  await hand.down(x, y);
  await expect(page.getByText('松开发文字，上滑取消')).toBeVisible();
  await expect(page.getByText('0:01')).toBeVisible();
  await shot('on');
  await hand.up();
  await expect(page.getByText('正在转文字')).toBeVisible();
  await shot('doing');
  await expect.poll(() => sent.map(s => [s.text, s.files.length])).toEqual([['先修登录超时', 0]]);
  expect(said).toHaveLength(1);
  await expect(page.locator('.bub', {hasText: '先修登录超时'})).toBeVisible();
  await expect(field).not.toBeFocused();   // letting go is no tap

  await hand.down(x, y);
  await expect(page.getByText('0:01')).toBeVisible();
  await hand.move(x, y - 120);
  await expect(page.getByText('松开取消')).toBeVisible();
  await shot('away');
  await hand.up();
  await expect(page.getByText('松开取消')).toHaveCount(0);

  answers.speech = {status: 409, json: {code: 'nothing_said', message: '未识别到语音内容'}, wait: 0};
  await hand.down(x, y);
  await expect(page.getByText('0:01')).toBeVisible();
  await hand.up();
  await expect(page.getByText('未识别到语音内容').first()).toBeVisible();
  await expect(page.getByText('正在转文字')).toHaveCount(0);

  // It cannot be written down: what was said is not lost, it can go as a recording.
  answers.speech = {status: 409, json: {code: 'api_down', message: '模型 API 服务出错，请稍后重试'}, wait: 0};
  await hand.down(x, y);
  await expect(page.getByText('0:01')).toBeVisible();
  await hand.up();
  await expect(page.getByText('未能转成文字')).toBeVisible();
  await shot('kept');
  expect(sent).toHaveLength(1);
  await page.getByRole('button', {name: '发送语音'}).click();
  await expect.poll(() => sent.map(s => [s.text, s.files.length])).toEqual([['先修登录超时', 0], ['', 1]]);

  await expect(page.getByRole('button', {name: '发送语音'})).toHaveCount(0);
  await page.waitForTimeout(450);
  // A tap is a tap: the keyboard comes, and from then on the field is one like any other.
  if (browserName === 'chromium') await page.touchscreen.tap(x, y); else await page.mouse.click(x, y);
  await expect(page.getByLabel('发消息')).toBeFocused();
  await expect(page.locator('label.hold')).toHaveCount(0);
  await page.keyboard.type('打字');
  await expect(page.getByLabel('发消息')).toHaveValue('打字');
});

test('held down the microphone sends the recording, tapped it stays on', async ({page, browserName}, info) => {
  const {said, sent} = await open(page, info.project.name, browserName), hand = await finger(page, browserName);
  const mic = page.getByRole('button', {name: '语音', exact: true}), [x, y] = await middle(page, mic);
  await hand.down(x, y);
  await expect(page.getByText('松开发语音，上滑取消')).toBeVisible();
  await expect(page.getByText('0:01')).toBeVisible();
  await page.screenshot({path: `e2e/shots/hold-voice-${info.project.name}.png`});
  await hand.up();
  await expect.poll(() => sent.map(s => s.files.length)).toEqual([1]);
  await expect(page.getByText('正在录音')).toHaveCount(0);
  expect(said).toHaveLength(0);
  await page.waitForTimeout(450);
  await mic.click();
  await expect(page.getByText('正在录音 0:01')).toBeVisible();
  await page.getByRole('button', {name: '取消录音'}).click();
  await expect(mic).toBeVisible();
  expect(sent).toHaveLength(1);
});

test('while the Bot works the microphone is there beside stopping it', async ({page, browserName}, info) => {
  const working = {...DIRECT_BOT_CHAT, type: 'chat', runs: [{...DIRECT_BOT_CHAT.runs[0], id: 'r_w', state: 'running', stop_requested: false, ended_at: undefined}]} as unknown as News;
  const {sent} = await open(page, info.project.name, browserName, [working]), hand = await finger(page, browserName);
  const mic = page.getByRole('button', {name: '语音', exact: true}), stop = page.getByRole('button', {name: '停止', exact: true});
  await expect(stop).toBeVisible();
  const [x, y] = await middle(page, mic), [right] = await middle(page, stop);
  expect(right).toBeGreaterThan(x);
  await page.screenshot({path: `e2e/shots/hold-working-${info.project.name}.png`});
  await hand.down(x, y);
  await expect(page.getByText('0:01')).toBeVisible();
  await hand.up();
  await expect.poll(() => sent.map(s => s.files.length)).toEqual([1]);
  await page.getByLabel('发消息').fill('顺便把测试也跑一遍');
  await expect(page.getByRole('button', {name: '发送', exact: true})).toBeVisible();
  await expect(mic).toHaveCount(0);
  await expect(stop).toHaveCount(0);
});

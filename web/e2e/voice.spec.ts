import {expect, test} from '@playwright/test';
import {installMocks} from './mock';

test.use({launchOptions: {args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream']}});
test.skip(({browserName}) => browserName !== 'chromium', 'only this browser brings a microphone for tests');

test('a recording is sent, also when it ended by itself or the network failed at first', async ({page}, info) => {
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light');
  // As after a phone call: the microphone is taken away while it records.
  await page.addInitScript(() => {
    const ask = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
    navigator.mediaDevices.getUserMedia = async what => { const stream = await ask(what); Object.assign(window, {taken: () => stream.getTracks().forEach(t => t.stop())}); return stream; };
  });
  let works = true;
  const sizes: number[] = [];
  await page.route('**/api/files?*', route => {
    if (!works) return route.fulfill({status: 500, json: {code: 'failed', message: '网关出错'}});
    const body = route.request().postDataBuffer(), url = new URL(route.request().url());
    sizes.push(body?.length ?? 0);
    return route.fulfill({json: {kind: 'file', id: `f_voice_${sizes.length}`, name: url.searchParams.get('name'), mime: route.request().headers()['content-type'], size: body?.length, width: null, height: null, seconds: Number(url.searchParams.get('seconds'))}});
  });
  await page.route('**/api/chats/c_direct_bot/messages', route => route.fulfill({json: {id: 'm_voice', seq: 99}}));
  await page.goto('/chat/c_direct_bot');
  const begin = page.getByRole('button', {name: '语音', exact: true}), send = page.getByRole('button', {name: '发送语音'});

  await begin.click();
  await expect(page.getByText('正在录音 0:02')).toBeVisible();
  await send.click();
  await expect(send).toHaveCount(0);

  await begin.click();
  await expect(page.getByText('正在录音 0:02')).toBeVisible();
  await page.evaluate(() => (window as unknown as {taken: () => void}).taken());
  await send.click();
  await expect(send).toHaveCount(0);

  works = false;
  await begin.click();
  await expect(page.getByText('正在录音 0:01')).toBeVisible();
  await send.click();
  await expect(page.getByText('发送失败，请重试')).toBeVisible();
  await page.screenshot({path: `e2e/shots/voice-failed-${info.project.name}.png`});
  works = true;
  await send.click();
  await expect(send).toHaveCount(0);
  expect(sizes).toHaveLength(3);
  for (const size of sizes) expect(size).toBeGreaterThan(1000);
});

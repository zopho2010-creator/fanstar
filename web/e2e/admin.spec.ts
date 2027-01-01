import {expect, test} from '@playwright/test';
import {installMocks} from './mock';

test('an administrator sets the service that writes down speech for everybody', async ({page}, info) => {
  await installMocks(page, info.project.name.includes('dark') ? 'dark' : 'light');
  await page.goto('/admin/settings');
  const row = page.getByRole('button', {name: '转写服务'}), card = page.locator('div').filter({has: row}).last(), popup = page.getByRole('dialog', {name: '语音转文字'});
  const save = async () => { const sent = page.waitForRequest(r => r.url().endsWith('/api/settings/speech')); await popup.getByRole('button', {name: '保存'}).click(); return (await sent).postDataJSON(); };
  await expect(card).toContainText('未设置');
  await page.screenshot({path: `e2e/shots/speech-none-${info.project.name}.png`});
  await row.click();
  await popup.getByLabel('密钥').fill('sk-test');
  await page.screenshot({path: `e2e/shots/speech-edit-${info.project.name}.png`});
  // A service may take half a minute to answer: that something goes on is seen all the while.
  let answer = () => {};
  await page.route('**/api/settings/speech', async route => { await new Promise<void>(done => { answer = done; }); await route.fallback(); }, {times: 1});
  expect(await save()).toEqual({service: {base_url: 'https://api.siliconflow.cn/v1', model: 'FunAudioLLM/SenseVoiceSmall', key: 'sk-test'}});
  await expect(page.getByText('正在测试')).toBeVisible();
  await page.screenshot({path: `e2e/shots/speech-wait-${info.project.name}.png`});
  answer();
  await expect(page.getByText('正在测试')).toHaveCount(0);
  await expect(popup).toHaveCount(0);
  await expect(card).toContainText('硅基流动');
  await page.screenshot({path: `e2e/shots/speech-set-${info.project.name}.png`});
  // The key is not asked for again as long as the address stays.
  await row.click();
  await popup.getByLabel('模型').fill('TeleAI/TeleSpeechASR');
  expect(await save()).toEqual({service: {base_url: 'https://api.siliconflow.cn/v1', model: 'TeleAI/TeleSpeechASR'}});
  await expect(popup).toHaveCount(0);
  // Another address needs its own.
  await row.click();
  await popup.getByRole('button', {name: /服务商/}).click();
  await page.getByRole('button', {name: '自定义'}).click();
  await expect(popup.getByPlaceholder('密钥', {exact: true})).toBeVisible();
  await expect(popup.getByRole('button', {name: '保存'})).toBeDisabled();
  await popup.getByLabel('地址').fill('https://asr.example.com/v1');
  await popup.getByLabel('模型').fill('whisper');
  await page.screenshot({path: `e2e/shots/speech-own-${info.project.name}.png`});
  expect(await save()).toEqual({service: {base_url: 'https://asr.example.com/v1', model: 'whisper', key: ''}});
  await page.getByRole('button', {name: '关闭', exact: true}).click();
  await page.getByRole('alertdialog').getByRole('button', {name: '关闭'}).click();
  await expect(card).toContainText('未设置');
});

import {existsSync, readFileSync} from 'node:fs';
import {expect, test, type Page} from '@playwright/test';
import type {News} from '../src/protocol';
import {anExcel, aWord} from '../tests/office';
import {installMocks} from './mock';
import {GROUP_CHAT} from './mocks/chats';

const DOCX = 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', XLSX = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
const open = async (page: Page, project: string, name: string, mime: string, body: Buffer, size = body.length) => {
  const file = {kind: 'file' as const, id: 'f_office', name, mime, size, width: null, height: null}, last = GROUP_CHAT.messages.at(-1)!;
  await installMocks(page, project.includes('dark') ? 'dark' : 'light', [{...GROUP_CHAT, last_seq: 4, messages: [...GROUP_CHAT.messages, {...last, id: 'm_office', seq: 4, parts: [file]}]} as unknown as News]);
  await page.route('**/api/files/f_office*', route => route.fulfill({contentType: mime, body}));
  await page.goto('/chat/c_group');
  await page.getByRole('button', {name: `打开 ${name}`}).click();
  return page.getByRole('dialog', {name});
};
const twice = async (page: Page, x: number, y: number) => { await page.touchscreen.tap(x, y); await page.touchscreen.tap(x, y); };

test('a Word file is read in the page', async ({page}, info) => {
  const phone = info.project.name.includes('mobile'), box = await open(page, info.project.name, '京都计划.docx', DOCX, await aWord()), paper = box.getByRole('document'), sheets = paper.locator('section.docx');
  await expect(paper.getByText('京都五日旅行计划')).toBeVisible();
  await expect(sheets).toHaveCount(2);
  await expect(paper.getByRole('cell', {name: '清水寺'})).toBeVisible();
  await page.screenshot({path: `e2e/shots/${info.project.name}-word.png`});
  // A link leads to a page, in another window; one to a program leads nowhere.
  await expect(paper.getByText('车次表').locator('xpath=ancestor::a')).toHaveAttribute('target', '_blank');
  await expect(paper.getByText('不该能点').locator('xpath=ancestor::a')).not.toHaveAttribute('href');
  expect(await page.evaluate(() => [...document.styleSheets].some(s => [...s.cssRules].some(r => r.cssText.includes('docx'))))).toBe(false);   // its look stays with it
  const width = async () => (await sheets.first().boundingBox())!.width;
  if (!phone) { await expect.poll(width).toBeGreaterThan(820); return; }
  const wide = page.viewportSize()!.width, fits = () => expect.poll(async () => Math.abs(await width() - wide)).toBeLessThan(2);
  await fits();
  await twice(page, 100, 200);
  await expect.poll(width).toBeGreaterThan(wide * 2.4);
  expect(Math.abs((await sheets.first().boundingBox())!.x + 100 * 2.5 - 100)).toBeLessThan(8);
  await page.screenshot({path: `e2e/shots/${info.project.name}-word-large.png`});
  await twice(page, 200, 400);
  await fits();
  await page.goBack();
  await expect(box).toHaveCount(0);
  await expect(page).toHaveURL(/c_group$/);
});

test('an Excel file is read in the page, all its sheets', async ({page}, info) => {
  const phone = info.project.name.includes('mobile'), box = await open(page, info.project.name, '花费.xlsx', XLSX, await anExcel()), cell = (ref: string) => box.locator(`[data-cell="${ref}"]`), grid = box.locator('.xg');
  await expect(cell('A1')).toHaveText('京都旅行花费');
  await expect(cell('D3')).toHaveText('9,600.00');
  await expect(cell('E4')).toHaveText('-21.42元');
  await expect(cell('E4').locator('span')).toHaveCSS('color', 'rgb(255, 0, 0)');
  await expect(box.getByText('图表和图片未显示，部分公式尚未计算')).toBeVisible();
  await expect(box.getByRole('tab')).toHaveText(['花费', '每天行程']);
  await expect(cell('C10')).toHaveText(/^50\.083+$/);   // as many digits as there is room for
  await expect(cell('D10')).toHaveText('1.23457E+17');
  await expect(cell('C9')).toHaveText('甲乙');
  // Merged cells are one, and a long text goes on over the empty ones beside it.
  const spot = async (ref: string) => (await cell(ref).boundingBox())!;
  expect(Math.abs((await spot('A1')).width - ((await spot('E3')).x + (await spot('E3')).width - (await spot('A3')).x))).toBeLessThan(2);
  expect((await cell('A8').locator('span').boundingBox())!.width).toBeGreaterThan((await spot('A8')).width * 2);
  await page.screenshot({path: `e2e/shots/${info.project.name}-excel.png`});
  if (phone) {
    await expect(box.getByText('Excel，2 个工作表')).toBeVisible();
    const before = (await spot('B3')).width;
    await twice(page, 150, 250);
    await expect.poll(async () => (await spot('B3')).width / before).toBeGreaterThan(2.4);
    await page.screenshot({path: `e2e/shots/${info.project.name}-excel-large.png`});
    await twice(page, 150, 250);
    await expect.poll(async () => Math.round((await spot('B3')).width)).toBe(Math.round(before));
  }
  // The other sheet is long: only what is in sight is drawn, and the names stay in sight.
  await box.getByRole('tab', {name: '每天行程'}).click();
  await expect(cell('A1')).toHaveText('第 1 行');
  expect(await box.locator('.xc').count()).toBeLessThan(120);
  await grid.evaluate(el => { el.scrollTop = el.scrollHeight; el.scrollLeft = el.scrollWidth; });
  await expect(cell('AD3000')).toHaveText('3000');
  await expect(cell('A1')).toHaveCount(0);
  const at = (await grid.boundingBox())!;
  for (const [name, side] of [['AD', 'y'], ['3000', 'x']] as const) { const where = (await box.locator('.xh, .xr').getByText(name, {exact: true}).boundingBox())!; expect(Math.abs(where[side] - at[side])).toBeLessThan(2); }
  await page.screenshot({path: `e2e/shots/${info.project.name}-excel-end.png`});
});

test('a file that cannot be read says so, and a large one is downloaded', async ({page}, info) => {
  let box = await open(page, info.project.name, '旧表.xlsx', XLSX, Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 1, 2, 3, 4]));
  await expect(box.getByText('文件已加密或格式较旧，请下载后查看')).toBeVisible();
  await page.screenshot({path: `e2e/shots/${info.project.name}-office-wrong.png`});
  box = await open(page, info.project.name, '坏的.docx', DOCX, Buffer.from('not a file'));
  await expect(box.getByText('无法显示该文件，请下载后查看')).toBeVisible();
  const saved = page.waitForEvent('download');
  box = await open(page, info.project.name, '很大.xlsx', XLSX, Buffer.from('x'), 21 * 1024 * 1024);
  await saved;
  await expect(box).toHaveCount(0);
});

// Files of one's own, looked at by eye: FAN_OFFICE names their folder.
const folder = process.env.FAN_OFFICE;
if (folder && existsSync(folder)) test('files from Word and Excel themselves', async ({page}, info) => {
  for (const [name, mime] of [['花费.xlsx', XLSX], ['计划.docx', DOCX]]) {
    const box = await open(page, info.project.name, name, mime, readFileSync(`${folder}/${name}`));
    await expect(box.locator('.xc, section.docx').first()).toBeVisible();
    await page.screenshot({path: `e2e/shots/${info.project.name}-own-${name}.png`});
  }
});

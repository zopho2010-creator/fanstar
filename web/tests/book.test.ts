import assert from 'node:assert/strict';
import {test} from 'node:test';
import {columnName, openBook, place} from '../src/office/book.ts';
import {anExcel} from './office.ts';

test('the cells of an Excel file read as Excel shows them', async () => {
  const book = await openBook(await anExcel());
  assert.deepEqual(book.names, ['花费', '每天行程']);   // not the hidden one
  const sheet = await book.sheet(0), cell = (ref: string) => { const [r, c] = place(ref); return sheet.rows.get(r)?.get(c); }, look = (ref: string) => sheet.looks[cell(ref)!.look];
  assert.equal(cell('A1')!.text, '京都旅行花费');
  assert.deepEqual([look('A1').bold, look('A1').size, look('A1').across], [true, 16, 'center']);
  assert.deepEqual(sheet.merges, [{top: 0, left: 0, bottom: 0, right: 4}]);
  assert.deepEqual(['A3', 'B3', 'B4', 'D3', 'D4', 'E3', 'E4', 'A9', 'B9', 'C9'].map(r => cell(r)!.text), ['2026/5/2', '机票', '住宿 & 订金', '9,600.00', '-128.50', '1600.00元', '-21.42元', 'TRUE', '#DIV/0!', '甲\n乙']);
  assert.equal(cell('E4')!.color, 'red');
  assert.deepEqual([cell('E6')!.text, cell('E6')!.open, sheet.open], ['=SUM(E3:E4)', true, true]);   // written by a program that does not calculate
  assert.equal(cell('E3')!.plain, undefined);
  assert.equal(look('A2').fill, 'rgb(226, 239, 218)');
  assert.deepEqual(look('D6').lines, {top: '1px solid #112233'});
  assert.deepEqual(sheet.widths, [81, 105, 64, 91, 91]);
  assert.equal(sheet.heights[0], 40);
  assert.ok(sheet.heights[4] >= 2 * sheet.heights[2], 'several lines need their room');
  assert.ok(sheet.drawn);
});
test('a long sheet, with another way to write the names', async () => {
  const sheet = await (await openBook(await anExcel())).sheet(1);
  assert.deepEqual([sheet.heights.length, sheet.widths.length, sheet.rows.get(2999)?.get(29)?.text, sheet.drawn], [3000, 30, '3000', false]);
});
test('the names of columns', () => {
  assert.deepEqual([0, 25, 26, 701, 702].map(columnName), ['A', 'Z', 'AA', 'ZZ', 'AAA']);
  assert.deepEqual([place('A1'), place('AB12'), place('AAA3')], [[0, 0], [11, 27], [2, 702]]);
});
test('what is no Excel file says so', async () => {
  await assert.rejects(openBook(new Uint8Array([0xd0, 0xcf, 0x11, 0xe0, 1, 2])), /已加密或格式较旧/);
  await assert.rejects(openBook(new TextEncoder().encode('not a file')));
});

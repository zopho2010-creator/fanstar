import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import {fileLink, isPath} from '../src/chat/paths.ts';
import {formatPreviewText, isInlinePreviewable, looksBinary, MAX_TEXT_DISPLAY_CHARS, previewKind, previewLabel} from '../src/chat/previewMeta.ts';

describe('non-image file preview helpers', () => {
  it('classifies common file types accurately', () => {
    assert.equal(previewKind('report.html'), 'html');
    assert.equal(previewKind('index.htm', 'application/octet-stream'), 'html');
    assert.equal(previewKind('notes.md'), 'markdown');
    assert.equal(previewKind('src/main.rs'), 'code');
    assert.equal(previewKind('config.json', 'application/json'), 'code');
    assert.equal(previewKind('Makefile'), 'code');
    assert.equal(previewKind('output.log'), 'text');
    assert.equal(previewKind('doc.pdf', 'application/pdf'), 'pdf');
    assert.deepEqual(['a.DOCX', 'a.xlsx', 'a.xlsm', 'a.doc', 'a.xls', 'a.pptx'].map(name => previewKind(name)), ['word', 'excel', 'excel', 'download', 'download', 'download']);
    assert.equal(previewKind('shot.png', 'image/png'), 'image');
    assert.equal(previewKind('archive.zip', 'application/zip'), 'download');

    assert.equal(isInlinePreviewable('html'), true);
    assert.equal(isInlinePreviewable('markdown'), true);
    assert.equal(isInlinePreviewable('code'), true);
    assert.equal(isInlinePreviewable('text'), true);
    assert.equal(isInlinePreviewable('pdf'), false);
    assert.equal(isInlinePreviewable('download'), false);
    assert.equal(previewLabel('html'), 'HTML');
    assert.equal(previewLabel('markdown'), 'Markdown');
    assert.equal(previewLabel('code'), '代码');
    assert.equal(previewLabel('text'), '文本');
  });

  it('detects binary content by null bytes in leading slice', () => {
    assert.equal(looksBinary(new TextEncoder().encode('hello world\n你好')), false);
    assert.equal(looksBinary(new Uint8Array([0x50, 0x4b, 0x00, 0x04])), true);
  });

  it('pretty-prints valid JSON and truncates oversized text safely', () => {
    const jsonRes = formatPreviewText('{"a":1,"b":[2,3]}', 'data.json', 'application/json');
    assert.equal(jsonRes.formatted, true);
    assert.equal(jsonRes.truncated, false);
    assert.match(jsonRes.text, /\n  "a": 1,/);

    const invalid = formatPreviewText('{bad json', 'data.json', 'application/json');
    assert.equal(invalid.formatted, false);
    assert.equal(invalid.text, '{bad json');

    const huge = 'x'.repeat(MAX_TEXT_DISPLAY_CHARS + 50);
    const trunc = formatPreviewText(huge, 'big.log', 'text/plain');
    assert.equal(trunc.truncated, true);
    assert.equal(trunc.text.length, MAX_TEXT_DISPLAY_CHARS);
  });
});

it('code that is the path of a file opens it', () => {
  for (const path of ['E:\\agent\\fan\\host\\src\\start.rs', 'src/chat/files.tsx:82', '/home/a/x y.md', 'web/.env.local', './a/b.py#L10-L12', 'D:/图/封面.png', 'src/a.ts(12,5)']) assert.ok(isPath(path), path);
  for (const other of ['start.rs', 'npm run check', 'https://a.cn/x.html', 'src/**/*.ts', '1/2', 'v1.2/3.4', 'and/or', 'cd src/a.ts && ls', '~/a.txt', '--out=a/b.js|x', 'a/b: c/d.ts']) assert.ok(!isPath(other), other);
  const to = (text: string) => Object.fromEntries(new URLSearchParams(fileLink(text).slice(6)));
  assert.deepEqual(to('src/a.rs:12'), {path: 'src/a.rs', line: '12'});
  assert.deepEqual(to('D:\\图 1\\a.md#L3-L9'), {path: 'D:\\图 1\\a.md', line: '3'});
  assert.deepEqual(to('src/a.ts(7,2)'), {path: 'src/a.ts', line: '7'});
  assert.deepEqual(to('a/b.txt'), {path: 'a/b.txt'});
  assert.equal(formatPreviewText('{"a":1}', 'a.json', '', 1).text, '{"a":1}');
});

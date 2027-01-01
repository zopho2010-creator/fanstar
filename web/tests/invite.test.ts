import assert from 'node:assert/strict';
import {test} from 'node:test';
import {codeOf} from '../src/lib/invite';

test('the code is found in whatever was pasted', () => {
  for (const text of ['aB3-x_9', ' aB3-x_9\n', 'https://a.example/join/aB3-x_9', '小雨邀请你来繁星：https://a.example/join/aB3-x_9 快来']) assert.equal(codeOf(text), 'aB3-x_9');
  assert.equal(codeOf('  '), '');
});

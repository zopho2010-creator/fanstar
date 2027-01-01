import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {describe, it} from 'node:test';
import {told} from '@/chat/answer';
import type {RunPart} from '@/protocol';
import {OWN} from '@/sync/deeds';

interface Case { name: string; parts: Array<{kind: string; text?: string}>; answer: string[]; remarks: Array<[number, string]> }
const read = (path: string) => JSON.parse(readFileSync(new URL(path, import.meta.url), 'utf8'));
// "x*201" stands for a long text.
const full = (text: string) => { const [c, n] = text.split('*'); return n ? c.repeat(Number(n)) : text; };
const partsOf = (list: Case['parts']) => list.map((p, pos) => ({run_id: 'r', pos, body: {paths: [], ...p, ...(p.kind === 'text' ? {text: full(p.text!)} : {})}}) as unknown as RunPart);

describe('what of a reply is the answer', () => {
  for (const one of read('./answers.json') as Case[]) {
    it(one.name, () => {
      const {answer, remarks} = told(partsOf(one.parts));
      assert.equal(answer, one.answer.map(full).join('\n\n'));
      assert.deepEqual(remarks.map(r => [r.pos, r.text]), one.remarks);
    });
  }
  it('while it works the last short word is a remark, a long one is read as it comes', () => {
    const step = {kind: 'step', tool: 'read', title: 'a'};
    assert.deepEqual(told(partsOf([step, {kind: 'text', text: '找到了'}]), true), {answer: '', remarks: [{pos: 1, text: '找到了'}]});
    assert.equal(told(partsOf([step, {kind: 'text', text: 'x*201'}]), true).answer.length, 201);
    assert.equal(told(partsOf([{kind: 'text', text: '你好'}]), true).answer, '你好');
  });
  it('the pages know every tool of fan', () => {
    for (const {name} of read('../../gateway/tools/tools.json') as Array<{name: string}>) assert.ok(name in OWN, name);
  });
});

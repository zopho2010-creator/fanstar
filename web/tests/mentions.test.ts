import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import {aloud, byBoth, calledIn, cutWhole, offered, piecesOf} from '@/chat/mentions';

describe('a remark of mine', () => {
  const people = [{id: 'u1', name: '楼下老王', said: '王远'}, {id: 'u2', name: '小雨', said: '小雨'}];
  it('finds them, and nobody else reads it', () => {
    assert.deepEqual(offered(people, '老王').map(p => p.said), ['王远']);
    assert.deepEqual(offered(people, '王远').map(p => p.id), ['u1']);
    assert.deepEqual(calledIn('@楼下老王 和 @王远', byBoth(people)), ['u1']);
    assert.equal(aloud('@楼下老王 晚上来吗 @小雨', people), '@王远 晚上来吗 @小雨');
    assert.equal(aloud('楼下老王不来', people), '楼下老王不来');
  });
});

describe('calledIn', () => {
  const people = [
    {id: 'u1', name: '小红'},
    {id: 'u2', name: '小红花'},
    {id: 'b1', name: '星河'},
  ];

  it('prefers the longest matching name', () => {
    assert.deepEqual(calledIn('@小红花 来看一下', people), ['u2']);
    assert.deepEqual(calledIn('@小红花 和 @小红 一起看', people), ['u2', 'u1']);
  });

  it('deduplicates repeated mentions and handles empty text', () => {
    assert.deepEqual(calledIn('@星河 再帮我看看 @星河', people), ['b1']);
    assert.deepEqual(calledIn('没有艾特任何人', people), []);
    assert.deepEqual(calledIn('', people), []);
  });
  it('all people and all Bots are two calls, however they are written', () => {
    const all = [...people, {id: 'all', name: '所有人'}, {id: 'bots', name: '所有 Bot'}];
    assert.deepEqual(calledIn('@所有人 周六见', all), ['all']);
    assert.deepEqual(calledIn('@全体成员 周六见', all), ['all']);
    for (const text of ['@所有 Bot 报到', '@所有Bot 报到', '@所有bot报到']) assert.deepEqual(calledIn(text, all), ['bots']);
    assert.deepEqual(offered(all, '所有').map(p => p.id), ['all', 'bots']);
    assert.deepEqual(offered(all, '所有bot').map(p => p.id), ['bots']);
  });
});

describe('names and commands in a text', () => {
  const people = [{id: 'u1', name: '小红'}, {id: 'u2', name: '小红花'}, {id: 'b1', name: '星河'}, {id: 'bots', name: '所有 Bot'}];
  const kinds = (text: string) => piecesOf(text, people).map(p => [p.text, p.who ?? p.command ?? (p.link ? 'link' : '')]);

  it('are found with their places, and nothing is lost', () => {
    assert.deepEqual(kinds('问 @小红花 和@星河，见 https://a.cn/@小红'), [['问 ', ''], ['@小红花', 'u2'], [' 和', ''], ['@星河', 'b1'], ['，见 ', ''], ['https://a.cn/@小红', 'link']]);
    for (const text of ['', '没有', '@星河 /review 只看 https://a.cn 和 @小红', '  /init', '@所有bot 报到']) {
      assert.equal(piecesOf(text, people).map(p => p.text).join(''), text);
      for (const p of piecesOf(text, people)) assert.equal(text.slice(p.from, p.from + p.text.length), p.text);
    }
  });
  it('a command is the first word, or the first behind the calls, and belongs to the last one called', () => {
    assert.deepEqual(piecesOf('/review 看看', people)[0], {text: '/review', from: 0, command: 'review'});
    assert.deepEqual(piecesOf('@小红 @星河 /review', people).find(p => p.command), {text: '/review', from: 8, command: 'review', of: 'b1'});
    for (const text of ['看 /review', '/home/me/a.txt', '/ 或者', '//注释']) assert.equal(piecesOf(text, people).some(p => p.command), false);
    assert.equal(piecesOf('/review', []).length, 1);
  });
  it('go as a whole when one character of them is deleted', () => {
    const text = '叫 @星河 看', chips = piecesOf(text, people).filter(p => p.who);
    assert.deepEqual(cutWhole(text, '叫 @星 看', 4, chips), {text: '叫  看', caret: 2});
    assert.equal(cutWhole(text, '叫 @星河看', 5, chips), undefined);   // the space behind it
    assert.equal(cutWhole(text, '叫 @星河 看看', 7, chips), undefined);
  });
});

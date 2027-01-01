import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import {moveTo, pack, tilesOf} from '@/panel/layout';
import type {Placement, Tile} from '@/protocol';

const plugin = (id: string, more: Partial<Placement> = {}) => ({id, component_id: `c_${id}`, card: true, ...more}) as Placement;
const tile = (id: string, size: Tile['size']): Tile => ({id, size});
const spots = (tiles: Tile[]) => pack(tiles).map(page => page.map(s => [s.id, s.col, s.row]));

describe('the desk', () => {
  it('begins with status and tasks across, the rest small, and an icon for what shows nothing', () => {
    const there = [plugin('status', {card: false}), plugin('todo'), plugin('album'), plugin('old', {card: false})];
    assert.deepEqual(tilesOf(there, null).map(t => t.size), ['wide', 'wide', 'small', 'icon']);
  });
  it('keeps my order, forgets what is gone and puts what is new at the end', () => {
    const there = [plugin('a'), plugin('b'), plugin('c'), plugin('d', {disabled: true})];
    const desk = [tile('b', 'large'), tile('gone', 'wide'), tile('d', 'wide'), tile('b', 'icon')];
    assert.deepEqual(tilesOf(there, desk), [tile('b', 'large'), tile('d', 'icon'), tile('a', 'small'), tile('c', 'small')]);
  });
  it('fills a page of 4 by 6, then begins the next', () => {
    assert.deepEqual(spots([tile('s', 'wide'), tile('t', 'wide'), tile('a', 'small'), tile('+', 'icon')]), [[['s', 0, 0], ['t', 0, 2], ['a', 0, 4], ['+', 2, 4]]]);
    assert.deepEqual(spots([tile('a', 'large'), tile('b', 'icon'), tile('c', 'small'), tile('d', 'large'), tile('e', 'icon')]), [[['a', 0, 0], ['b', 0, 4], ['c', 2, 4]], [['d', 0, 0], ['e', 0, 4]]]);
    assert.equal(pack(Array.from({length: 25}, (_, n) => tile(`${n}`, 'icon'))).length, 2);
    assert.deepEqual(pack([]), [[]]);
  });
  it('moves one before or behind another', () => {
    const all = ['a', 'b', 'c'].map(id => tile(id, 'icon')), ids = (t: Tile[]) => t.map(x => x.id).join('');
    assert.equal(ids(moveTo(all, 'a', 'c')), 'bca');
    assert.equal(ids(moveTo(all, 'c', 'a')), 'cab');
    assert.equal(moveTo(all, 'a', 'x'), all);
  });
});

import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import {hereOf, layout, stateOfBranch, type Tree, type Twig} from '@/panel/tree';

const commit = (id: string, at: number) => ({id, at, title: id});
const twig = (name: string, at: number, from: string | null, into: string | null = null, more: Partial<Twig> = {}): Twig => ({name, head: name, at, files: 1, ahead: 1, unsaved: 0, merged: into !== null, from, into, ...more});
const names = (tree: Pick<Tree, 'commits' | 'branches'>) => layout(tree).rows.map(r => (r.kind === 'main' ? 'main' : r.kind === 'commit' ? r.commit.id : r.branch.name));

describe('panel/tree', () => {
  const commits = [commit('c3', 30), commit('c2', 20), commit('c1', 10)];
  it('puts each branch by its time, above where it left and below where it came back', () => {
    const branches = [twig('new', 40, 'c3'), twig('old', 15, 'c1'), twig('done', 99, 'c1', 'c2')];
    assert.deepEqual(names({commits, branches}), ['new', 'main', 'c2', 'done', 'old', 'c1']);
    // One without commits of its own has the time of the commit it is at.
    assert.deepEqual(names({commits, branches: [twig('fresh', 30, 'c3')]}), ['fresh', 'main', 'c2', 'c1']);
  });
  it('draws lines side by side only where they would cross', () => {
    const {lines, lanes} = layout({commits, branches: [twig('a', 40, 'c3'), twig('b', 12, 'c1'), twig('c', 13, 'c1')]});
    const lane = Object.fromEntries(lines.map(l => [l.branch.name, l.lane]));
    assert.equal(lanes, 2);
    assert.ok(lane.a === 0 && lane.b !== lane.c);
  });
  it('goes on past the last row when nobody knows where a branch left', () => {
    const {rows, lines} = layout({commits, branches: [twig('far', 5, null)]});
    assert.equal(lines[0].from, rows.length);
  });
  it('is just the main folder before the first commit', () => { assert.deepEqual(names({commits: [], branches: []}), ['main']); });

  const of = (made: boolean, chat_id = 'c') => ({chat_id, bot_id: 'b', title: '', made});
  const tree = (branches: Twig[], own: string | null = null): Tree => ({git: true, folder: '', main: {on: 'main', unsaved: 0}, own, commits, branches, open: [], merged: []});
  it('says where a topic works', () => {
    const night = twig('night', 40, 'c3', null, {of: of(true)}), own = twig('fan/x', 20, 'c2', null, {of: of(false), files: 0, ahead: 0});
    assert.equal(hereOf(tree([]), 'c', 'b'), null);
    assert.equal(hereOf(tree([night, twig('other', 50, 'c3', null, {of: of(true, 'd')})]), 'c', 'b'), 'night');
    assert.equal(hereOf(tree([{...night, merged: true, into: 'c3'}]), 'c', 'b'), null);
    assert.equal(hereOf(tree([own], 'fan/x'), 'c', 'b'), 'fan/x');
  });
  it('says how it stands', () => {
    assert.equal(stateOfBranch(twig('a', 1, 'c1')), '1 个文件未合并');
    assert.equal(stateOfBranch(twig('a', 1, 'c1', 'c2')), '已合并');
    assert.equal(stateOfBranch(twig('a', 1, 'c1', null, {merged: true})), '无未合并的改动');
  });
});

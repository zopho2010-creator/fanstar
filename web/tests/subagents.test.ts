import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import type {RunPart, StepBody} from '../src/protocol.ts';
import {buildRunEntries, layoutSubagents, subagentStatusText} from '../src/chat/subagentLayout.ts';

function step(pos: number, opts: Partial<StepBody> = {}): RunPart {
  return {
    pos,
    ver: 1,
    body: {
      kind: 'step',
      title: opts.title ?? `step-${pos}`,
      tool: opts.tool ?? 'read',
      status: opts.status ?? 'done',
      paths: opts.paths ?? [],
      id: opts.id,
      parent: opts.parent,
      output: opts.output,
    },
  };
}

describe('subagent grouping', () => {
  it('groups child steps under matching parent step by id and preserves timeline order', () => {
    const parts: RunPart[] = [
      step(0, {id: 'call-a', title: '调研后端', status: 'running'}),
      step(1, {parent: 'call-a', title: '读 routes.rs', status: 'done'}),
      step(2, {parent: 'call-a', title: '读 work.rs', status: 'running'}),
      step(3, {id: 'call-b', title: '调研前端', status: 'done'}),
      step(4, {parent: 'call-b', title: '读 BotMessage.tsx', status: 'done'}),
      {pos: 5, ver: 1, body: {kind: 'text', text: '正在汇总'}},
    ];

    const groups = layoutSubagents(parts, true);
    assert.deepEqual(groups.map(g => [g.title, g.state, g.stepCount]), [['调研后端', 'running', 2], ['调研前端', 'done', 1]]);
    assert.equal(subagentStatusText(groups[0]), '2 步');

    const entries = buildRunEntries(parts, true);
    assert.deepEqual(
      entries.map(e => (e.kind === 'subagent' ? `sa:${e.group.title}` : `p:${e.part.pos}`)),
      ['sa:调研后端', 'sa:调研前端', 'p:5'],
    );
  });

  it('handles legacy child-only records without parent step id', () => {
    const parts: RunPart[] = [
      step(0, {parent: 'legacy-123456789', title: '子步骤', status: 'done'}),
    ];
    const [group, ...more] = layoutSubagents(parts, false);
    assert.equal(more.length, 0);
    assert.equal(group.parentPart, null);
    assert.equal(group.state, 'done');
    assert.match(group.title, /子代理任务/);

    const entries = buildRunEntries(parts, false);
    assert.equal(entries.length, 1);
    assert.equal(entries[0].kind, 'subagent');
  });

  it('reports running state cleanly instead of finished when live has no child steps yet', () => {
    const parts: RunPart[] = [
      step(0, {id: 'p1', title: '后台任务', status: 'running'}),
      step(1, {parent: 'p1', title: '读文件', status: 'done'}),
    ];
    assert.equal(layoutSubagents(parts, true)[0].state, 'running');
    assert.equal(layoutSubagents(parts, false)[0].state, 'done');
  });
});

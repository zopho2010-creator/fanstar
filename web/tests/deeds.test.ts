import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import type {RunPart, StepBody} from '@/protocol';
import {commandOf, doingOf, firstCommand, lastLine, outputOf, stepText, taskName, taskOf} from '@/sync/deeds';
import {summary} from '@/chat/steps';
import {countText, shrunk} from '@/sync/select';

const step = (more: Partial<StepBody>): StepBody => ({kind: 'step', title: '', tool: 'execute', status: 'done', paths: [], ...more});
const part = (body: RunPart['body'], pos = 0): RunPart => ({run_id: 'r', pos, body});

describe('what a step says', () => {
  it('names a command by what it is for, else by its first line that does something', () => {
    assert.equal(stepText(step({title: 'cd /e/work; npm test', about: '重跑登录测试'})), '重跑登录测试');
    assert.equal(stepText(step({title: 'cd /e/work && npm test'})), 'npm test');
    assert.equal(firstCommand('# 先准备\nset -euo pipefail\ncd "/e/my work"; . ./env.sh; export A=1 && cargo build\nls'), 'cargo build');
    assert.equal(firstCommand('cd /tmp'), 'cd /tmp');
    assert.equal(firstCommand('cdk deploy'), 'cdk deploy');
    assert.equal(stepText(step({title: 'fan:panel_list'})), '查看侧栏');
    const long = `cd ${'a/'.repeat(5000)}!`, begun = Date.now(); firstCommand(long); assert.ok(Date.now() - begun < 200);
  });
  it('names what runs in the background in a few words, whether it was told what it is for or the whole command', () => {
    assert.equal(taskName('等待第二次检查'), '等待第二次检查');
    assert.equal(taskName(''), '未命名的任务');
    const command = 'cd /e/work; B=/e/tools/bin; export PGHOST=127.0.0.1 PGPORT=5433; sed -n 1,30p tools/pg.ps1 | grep -n "user" ; U=$(grep -o "x" t\n……（后面的省略了）';
    assert.equal(taskName(command), 'sed -n 1,30p tools/pg.ps1 | grep -n "user" ; U=$(grep -o "x"…');
    assert.deepEqual([taskOf(command).short, taskOf(command).text.endsWith('"x" t'), taskOf('npm run dev…')], [true, true, {text: 'npm run dev', short: true}]);
    assert.equal(stepText(step({tool: 'background', title: 'cd /e/work && npm run dev'})), '后台任务已结束：npm run dev');
    assert.equal(firstCommand('A=1 npm test'), 'A=1 npm test');
  });
  it('says what goes on', () => {
    const doing = (body: RunPart['body']) => doingOf([part(body)]);
    assert.equal(doing(step({title: 'npm test', status: 'running'})), '正在运行 npm test');
    assert.equal(doing(step({title: 'x', about: '重跑测试', status: 'running'})), '正在重跑测试');
    assert.equal(doing(step({title: 'x', about: 'Run the tests', status: 'running'})), 'Run the tests');
    assert.equal(doing({kind: 'notice', code: 'compacted', text: '正在压缩上下文', status: 'running'}), '正在压缩上下文');
    assert.equal(doing({kind: 'notice', code: 'compacted', text: '上下文已压缩', status: 'done'}), undefined);
  });
  it('shows what came out without the fence, and knows that something is missing', () => {
    assert.deepEqual(outputOf(step({output: '```console\na\n  b\n```'})), {text: 'a\n  b', short: false});
    assert.deepEqual(outputOf(step({output: '```console\na\nb\n……（后面的省略了）'})), {text: 'a\nb', short: true});
    assert.deepEqual(outputOf(step({output: 'a', cut: ['output']})), {text: 'a', short: true});
    assert.equal(outputOf(step({output: '```js\na\n```\n说明\n```js\nb\n```'})).text, '```js\na\n```\n说明\n```js\nb\n```');
    assert.equal(outputOf(step({output: '  a\n'})).text, '  a');
    assert.equal(lastLine(step({output: '```\na\nb\n```'})), 'b');
    assert.deepEqual(commandOf(step({title: 'ls\n……（后面的省略了）'})), {text: 'ls', short: true});
    assert.equal(commandOf(step({title: 'ls', command: 'ls\ncat a'})).text, 'ls\ncat a');
    assert.equal(countText(860), '860 ');
    assert.equal(countText(19_400), '1.9 万');
  });
  it('counts how often the context was made shorter', () => {
    const notice = (status: StepBody['status'] | undefined, text = '') => part({kind: 'notice', code: 'compacted', text, status});
    assert.equal(summary([part(step({title: 'ls'})), notice('done'), notice('done'), notice('failed'), notice(undefined, '较早的上下文已压缩，部分细节可能不再记得')], 60_000), '1 步，压缩 3 次，1 分钟');
    assert.equal(summary([part(step({title: 'ls'}))], 60_000), '1 步，1 分钟');
    assert.equal(shrunk({before: 203_000, after: 38_400}), '203K → 38K');
    assert.equal(shrunk({before: 203_000}), '');
  });
});

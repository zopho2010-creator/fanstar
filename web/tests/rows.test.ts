import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import {told} from '@/chat/answer';
import {partsOf, rowsOf, sayings} from '@/chat/rows';
import type {Message, Run} from '@/protocol';
import type {Chat} from '@/sync/store';

const T0 = 1_700_000_000_000;

function baseChat(patch: Partial<Chat> = {}): Chat {
  return {
    id: 'c_1',
    rev: 1,
    kind: 'group',
    title: '开发群',
    owner_id: 'u_me',
    last_seq: 0,
    members: {},
    bots: {},
    messages: [],
    begins: true,
    group: null,
    rounds: {},
    slots: {},
    runs: {},
    parts: {},
    dues: {},
    placements: {},
    changes: {},
    drafts: {},
    memory: null,
    uses: {},
    proposals: {},
    ...patch,
  };
}

function userMsg(seq: number, sender: string, at: number, extra: Partial<Message> = {}): Message {
  return {
    id: `m_${seq}`,
    seq,
    sender_kind: 'user',
    sender_id: sender,
    parts: [{kind: 'text', text: `msg ${seq}`}],
    recalled: false,
    created_at: at,
    ...extra,
  };
}

describe('chat/rows', () => {
  it('groups consecutive messages from the same user and inserts time dividers', () => {
    const chat = baseChat({
      messages: [
        userMsg(1, 'u_bob', T0),
        userMsg(2, 'u_bob', T0 + 30_000),
        userMsg(3, 'u_bob', T0 + 15 * 60_000),
      ],
    });
    const rows = rowsOf(chat, [], 'u_me');
    assert.deepEqual(rows.map(r => r.kind), ['time', 'message', 'message', 'time', 'message']);
    if (rows[1].kind === 'message' && rows[2].kind === 'message' && rows[4].kind === 'message') {
      assert.equal(rows[1].next, false);
      assert.equal(rows[1].end, false);
      assert.equal(rows[2].next, true);
      assert.equal(rows[2].end, true);
      assert.equal(rows[4].next, false);
      assert.equal(rows[4].end, true);
    }
  });

  it('deduplicates outbox rows already confirmed by server messages', () => {
    const chat = baseChat({
      messages: [userMsg(1, 'u_me', T0, {client_id: 'cli_1'})],
    });
    const rows = rowsOf(
      chat,
      [
        {client_id: 'cli_1', chat: 'c_1', at: T0, text: 'dup', mentions: [], files: []},
        {client_id: 'cli_2', chat: 'c_1', at: T0 + 1000, text: 'pending', mentions: [], files: []},
      ],
      'u_me',
    );
    assert.deepEqual(rows.filter(r => r.kind === 'out').map(r => r.key), ['cli_2']);
  });

  it('slices reply parts and renders matching text', () => {
    const run: Run = {
      id: 'r_1',
      chat_id: 'c_1',
      bot_id: 'b_1',
      session_id: 's_1',
      state: 'done',
      decider_id: 'u_me',
      stop_requested: false,
      yields: false,
      created_at: T0,
      replies: [
        {message_id: 'm_a', from_pos: 0},
        {message_id: 'm_b', from_pos: 2},
      ],
    };
    const parts = [
      {run_id: 'r_1', pos: 0, body: {kind: 'text' as const, text: '第一段 '}},
      {run_id: 'r_1', pos: 1, body: {kind: 'text' as const, text: '内容'}},
      {run_id: 'r_1', pos: 2, body: {kind: 'text' as const, text: '第二段'}},
    ];
    const reply = {run, parts, from: 0, to: 2, last: false};
    assert.equal(told(partsOf(reply)).answer, '第一段 内容');
  });

  it('emits context cuts, pass markers, held rounds and paused counters', () => {
    const chat = baseChat({
      kind: 'direct',
      bots: {b_1: {id: 'b_1'}},
      messages: [
        userMsg(1, 'u_me', T0),
        userMsg(2, 'u_me', T0 + 5_000),
      ],
      dues: {
        d1: {message_id: 'm_1', bot_id: 'b_1', turn: 0, root_id: 'rt_1', hop: 0, via: 'user', session_id: 's_1', run_id: 'r_1', dropped: false},
        d2: {message_id: 'm_2', bot_id: 'b_1', turn: 0, root_id: 'rt_1', hop: 0, via: 'user', session_id: 's_2', run_id: null, dropped: false},
        d3: {message_id: 'm_2', bot_id: 'b_2', turn: 0, root_id: 'rt_2', hop: 4, via: 'relay', from_bot: 'b_1', session_id: 's_3', run_id: null, dropped: false},
      },
      rounds: {rt_2: {root_id: 'rt_2', allowed: 3}},
      slots: {b_1: {chat_id: 'c_1', bot_id: 'b_1', session_id: 's_2', fresh: true, paused: true, model: null, effort: null, permission: null, directory: null, session_model: null, session_effort: null, branch: null, repo: null}},
    });
    const rows = rowsOf(chat, [], 'u_me');
    assert.ok(rows.some(r => r.kind === 'cut' && r.text === '重新开始'));
    // A context that only goes on: nothing to see.
    const cuts = (more: object) => rowsOf({...chat, ...more}, [], 'u_me').filter(r => r.kind === 'cut').length;
    assert.equal(cuts({slots: {b_1: {...chat.slots.b_1, goes_on: true}}}), 0);
    assert.ok(rows.some(r => r.kind === 'pass'));
    assert.ok(rows.some(r => r.kind === 'held'));
    assert.ok(rows.some(r => r.kind === 'paused'));
    // Asked before the computer was away for long: one row below the last of these messages, and it counts as nothing else.
    const asked = (id: string) => ({message_id: id, bot_id: 'b_1', turn: 0, seq: 1, root_id: id, hop: 0, via: 'user' as const, session_id: 's_2', requested_by: 'u_me', dropped: false, hurry: false, late: true});
    const [first, second] = chat.messages, late = rowsOf({...chat, dues: {a: asked(first.id), b: asked(second.id)}}, [], 'u_me'), at = late.findIndex(r => r.kind === 'late');
    assert.deepEqual(late[at], {kind: 'late', key: 'late u_me', by: 'u_me', n: 2, since: first.created_at});
    assert.equal(late[at - 1].key, second.id);
    assert.ok(late.every(r => r.kind !== 'paused' && !(r.kind === 'message' && r.waits)));
  });

  it('does not say that a Bot has stopped while it is still coming to its halt', () => {
    const run = {id: 'r_1', chat_id: 'c_1', bot_id: 'b_1', session_id: 's_1', state: 'running', decider_id: 'u_me', stop_requested: true, yields: false, created_at: T0} as Run;
    const chat = (state: Run['state']) => baseChat({
      messages: [userMsg(1, 'u_me', T0)],
      slots: {b_1: {bot_id: 'b_1', session_id: 's_1', paused: true} as Chat['slots'][string]},
      dues: {d1: {message_id: 'm_1', bot_id: 'b_1', turn: 0, root_id: 'rt_1', hop: 0, via: 'user', session_id: 's_1', requested_by: 'u_me'} as Chat['dues'][string]},
      runs: {r_1: {...run, state}},
    });
    const says = (state: Run['state']) => rowsOf(chat(state), [], 'u_me').some(r => r.kind === 'paused');
    assert.deepEqual([says('running'), says('stopped')], [false, true]);
  });

  it('keeps an answer in one message, and only small talk in several', () => {
    assert.deepEqual(sayings('植物园吧\n\n爬山就算了'), ['植物园吧', '爬山就算了']);
    assert.deepEqual(sayings(''), []);
    const whole = (text: string) => assert.deepEqual(sayings(text), [text]);
    whole('老人和孩子分开安排。\n\n**两种做法**\n\n| 做法 | 影响 |\n|---|---|\n| 甲 | 乙 |\n\n推荐第二种，改成：\n\n```yaml\na: 1\n```');
    whole('**两种做法**\n\n甲和乙');
    whole('好的\n\n- 一\n- 二\n\n就这些');
    whole('看\n\n```\na\n\nb\n```');
    whole('改成：\n\n甲');
    whole(Array(9).fill('嗯').join('\n\n'));
    whole(`${'长'.repeat(90)}\n\n好`);
    whole(Array(4).fill('字'.repeat(60)).join('\n\n'));
  });
});

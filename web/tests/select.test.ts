import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import {active, apiNameOf, askTitle, closedOf, contextOf, crewOf, isTopic, lastAt, latestContext, mainOf, sizeIn, swappedOf, topicsOf, fileName, nameOf, previewOf, unreadOf, type S} from '@/sync/select';
import {rowsOf} from '@/chat/rows';
import type {Chat} from '@/sync/store';

const BASE_CHAT: Chat = {
  id: 'c_group',
  rev: 1,
  kind: 'group',
  title: '产品群',
  owner_id: 'u_me',
  last_seq: 5,
  members: {
    u_me: {kind: 'user', id: 'u_me', nickname: null, left: false},
    u_bob: {kind: 'user', id: 'u_bob', nickname: '群里老周', left: false},
  },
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
};

function state(patch: Partial<S> = {}): S {
  return {
    ready: true,
    online: true,
    signedOut: false,
    userRev: 1,
    me: {id: 'u_me', username: 'me', name: '我', avatar: null, role: 'user', readonly: false, preferences: {}},
    people: {u_bob: {id: 'u_bob', name: '周行远', username: 'bob', avatar: null}},
    contacts: {},
    requests: {},
    machines: {},
    bots: {},
    shares: {},
    memory: null,
    abilities: {},
    packs: {},
    apis: {},
    prefs: {
      c_group: {chat_id: 'c_group', read_seq: 2, mention_seq: 0, hidden_before_seq: 0, muted: false, pinned: false, archived: false, gone: false, sort: null},
    },
    chats: {c_group: BASE_CHAT},
    outbox: [],
    drafts: {},
    lines: [],
    speech: false,
    ...patch,
  };
}

describe('sync/select', () => {
  it('resolves names by remark > group nickname > person name > fallback', () => {
    const s = state();
    assert.equal(nameOf(s, 'u_bob', BASE_CHAT), '群里老周');
    assert.equal(nameOf(s, 'u_bob'), '周行远');
    const remarked = state({contacts: {u_bob: {kind: 'user', id: 'u_bob', state: 'friend', remark: '备注老周'}}});
    assert.equal(nameOf(remarked, 'u_bob', BASE_CHAT), '备注老周');
    assert.equal(nameOf(s, 'missing'), '用户');
  });

  it('computes unread counts respecting hidden_before_seq and read_seq', () => {
    assert.equal(unreadOf(state(), BASE_CHAT), 3);
    const hidden = state({
      prefs: {
        c_group: {chat_id: 'c_group', read_seq: 2, mention_seq: 0, hidden_before_seq: 4, muted: false, pinned: false, archived: false, gone: false, sort: null},
      },
    });
    assert.equal(unreadOf(hidden, BASE_CHAT), 1);
  });

  it('formats previews, active run state, ask titles and file names', () => {
    assert.equal(fileName('E:\\agent\\fan\\README.md'), 'README.md');
    assert.equal(active({id: 'r', chat_id: 'c', bot_id: 'b', session_id: 's', state: 'running', decider_id: 'u', stop_requested: false, yields: false, created_at: 0}), true);
    assert.equal(active({id: 'r', chat_id: 'c', bot_id: 'b', session_id: 's', state: 'done', decider_id: 'u', stop_requested: false, yields: false, created_at: 0}), false);
    assert.equal(askTitle({kind: 'ask', about: 'permission', tool: 'execute', title: 'ls', detail: 'ls', diffs: [], options: [], closed: false, answer: null}), '运行一条命令');

    const chat: Chat = {
      ...BASE_CHAT,
      messages: [{id: 'm1', seq: 5, sender_kind: 'user', sender_id: 'u_bob', parts: [{kind: 'text', text: '**完成**'}], recalled: false, created_at: 1}],
    };
    assert.deepEqual(previewOf(state(), chat), {text: '群里老周：完成'});
  });

  it('tells who was invited, not the line for programs that follows it', () => {
    const line = (seq: number, event: 'added' | 'brief', text = '') => ({id: `m${seq}`, seq, sender_kind: 'system' as const, parts: [{kind: 'event' as const, event, by: 'u_me', who: ['u_bob'], text}], recalled: false, created_at: seq});
    const chat: Chat = {...BASE_CHAT, messages: [line(4, 'added'), line(5, 'brief', '群聊：产品群')]};
    assert.deepEqual(previewOf(state(), chat), {text: '你邀请群里老周加入了群聊'});
    assert.deepEqual(rowsOf(chat, [], 'u_me').flatMap(r => (r.kind === 'message' ? [r.key] : [])), ['m4']);
    // Whoever invited has nothing new, everybody else one thing.
    const seen = (me: string) => ({...state(), me: {...state().me!, id: me}, prefs: {c_group: {...state().prefs.c_group, read_seq: 3, hidden_before_seq: 0}}});
    assert.equal(unreadOf(seen('u_me'), chat), 0);
    assert.equal(unreadOf(seen('u_bob'), chat), 1);
  });

  it('counts no conversation that was made shorter as something new', () => {
    const said = {id: 'm1', seq: 4, sender_kind: 'user' as const, sender_id: 'u_bob', parts: [{kind: 'text' as const, text: '完成'}], recalled: false, created_at: 1};
    const line = {id: 'm2', seq: 5, sender_kind: 'system' as const, parts: [{kind: 'event' as const, event: 'compacted' as const, by: 'b_dev', who: [], text: ''}], recalled: false, created_at: 9};
    const chat: Chat = {...BASE_CHAT, last_seq: 5, messages: [said, line]}, s = state({prefs: {c_group: {...state().prefs.c_group, read_seq: 4, hidden_before_seq: 0}}});
    assert.equal(unreadOf(s, chat), 0);
    assert.equal(lastAt(chat), 1);
    assert.deepEqual(previewOf(s, chat), {text: '群里老周：完成'});
  });

  it('reports closed reason for groups the user left', () => {
    const left: Chat = {...BASE_CHAT, members: {u_me: {kind: 'user', id: 'u_me', nickname: null, left: true}}};
    assert.equal(closedOf(state(), left), '你已不在该群');
    assert.equal(closedOf(state(), BASE_CHAT), '');
  });
});

describe('who is in a group', () => {
  it('shows the owner, the Bot in charge and then the others, oneself among them', () => {
    const one = (id: string, kind: 'user' | 'bot' = 'user', left = false) => ({[id]: {kind, id, nickname: null, left}});
    const chat = {...BASE_CHAT, members: {...one('u_bob'), ...one('b_a', 'bot'), ...one('u_gone', 'user', true), ...one('b_b', 'bot'), ...one('u_me')}, group: {coordinator_id: 'b_b'} as Chat['group']};
    assert.deepEqual(crewOf(chat).map(m => m.id), ['u_me', 'b_b', 'u_bob', 'b_a']);
  });
});

describe('the topics of a Bot', () => {
  const chat = (id: string, at: number, parent_id: string | null = 'c_home') => ({...BASE_CHAT, id, kind: 'direct', title: null, parent_id, last_seq: at, messages: at ? [{created_at: at}] : []}) as unknown as Chat;
  const held = (...all: Chat[]) => ({drafts: {}, outbox: [], chats: Object.fromEntries(all.map(c => [c.id, c])), prefs: Object.fromEntries(all.map(c => [c.id, {gone: c.id === 'c_gone'}]))}) as unknown as S;
  const ids = (s: S) => [mainOf(s, s.chats.c_home).id, ...topicsOf(s, 'c_home').map(c => c.id)];
  it('puts the one in which something was said last first, whichever it is', () => {
    assert.deepEqual(ids(held(chat('c_home', 5, null), chat('c_a', 9), chat('c_b', 7), chat('c_gone', 99))), ['c_a', 'c_b', 'c_home']);
    assert.deepEqual(ids(held(chat('c_home', 20, null), chat('c_a', 9))), ['c_home', 'c_a']);
  });
  it('puts one that waits before one at work, and that before what was said last', () => {
    const at = (chat: Chat, ...states: string[]) => ({...chat, runs: Object.fromEntries(states.map((state, k) => [`r${k}`, {id: `r${k}`, bot_id: 'b', state, created_at: k}]))}) as unknown as Chat;
    const home = chat('c_home', 9, null), works = at(chat('c_a', 3), 'done', 'running'), waits = at(chat('c_b', 2), 'waiting'), over = at(chat('c_c', 8), 'failed');
    assert.equal(ids(held(home, works, waits, over))[0], 'c_b');
    assert.equal(ids(held(home, works, over))[0], 'c_a');
    assert.equal(ids(held(home, over))[0], 'c_home');
  });
  it('lists a new one from the first word on, sent or not, and leaves out an empty first chat', () => {
    const fresh = held(chat('c_home', 5, null), chat('c_new', 0), chat('c_a', 3)), listed = ['c_home', 'c_new', 'c_a'];
    assert.deepEqual(ids(fresh), ['c_home', 'c_a']);
    assert.deepEqual(ids({...fresh, drafts: {c_new: {text: '整理'}}}), listed);
    assert.deepEqual(ids({...fresh, outbox: [{chat: 'c_new'}]} as unknown as S), listed);
    assert.deepEqual(ids({...fresh, chats: {...fresh.chats, c_new: {...fresh.chats.c_new, title: '周报'}}}), listed);
    assert.deepEqual(ids(held(chat('c_home', 0, null), chat('c_a', 9))), ['c_a']);
    assert.deepEqual(ids(held(chat('c_home', 0, null))), ['c_home']);
  });
  it('gives the first chat a name of its own only among others', () => {
    const alone = held(chat('c_home', 5, null)), two = held(chat('c_home', 5, null), chat('c_a', 9));
    assert.deepEqual([isTopic(alone, alone.chats.c_home), isTopic(two, two.chats.c_home)], [false, true]);
  });
});

describe('live context selection', () => {
  it('prefers the newest run usage of the active session over a lagging slot snapshot', () => {
    const chat: Chat = {
      ...BASE_CHAT,
      bots: {
        b_1: {id: 'b_1', name: 'Bot', harness: {id: 'h', name: 'H', models: [], efforts: [], permissions: ['full'], model: 'm-a'}, model: 'default', effort: null, permission: 'full'} as unknown as Chat['bots'][string],
      },
      slots: {
        b_1: {bot_id: 'b_1', session_id: 's_now', model: null, effort: null, permission: null, directory: null, paused: false, fresh: false, context: {used: 20_000, size: 200_000, model: 'm-a'}},
      },
      runs: {
        run_01: {id: 'run_01', chat_id: 'c_group', bot_id: 'b_1', session_id: 's_old', state: 'done', decider_id: 'u_me', stop_requested: false, yields: false, created_at: 1, model: 'm-a', usage: {used: 180_000, size: 200_000}},
        run_02: {id: 'run_02', chat_id: 'c_group', bot_id: 'b_1', session_id: 's_now', state: 'running', decider_id: 'u_me', stop_requested: false, yields: false, created_at: 2, model: 'default', usage: {used: 65_000, size: 200_000}},
        // A later run with billing tokens only (no `used`) does not wipe out the known occupancy.
        run_03: {id: 'run_03', chat_id: 'c_group', bot_id: 'b_1', session_id: 's_now', state: 'failed', decider_id: 'u_me', stop_requested: false, yields: false, created_at: 3, model: 'default', usage: {input: 500, output: 100}},
      },
    };
    const s = state({chats: {c_group: chat}});
    assert.deepEqual(latestContext(chat, 'b_1'), {used: 65_000, size: 200_000, model: 'default'});
    assert.equal(sizeIn(s, chat, 'b_1'), 200_000);
    assert.deepEqual(contextOf(s, chat, 'b_1'), {used: 65_000, part: 33, text: '65K / 200K'});
  });
});

describe('a model the program went over to by itself', () => {
  const chat = (run: object, model = 'm-a') => ({
    ...BASE_CHAT,
    bots: {b_1: {id: 'b_1', name: 'Bot', harness: {id: 'h', name: 'H', models: [{id: 'm-a', name: '甲'}, {id: 'm-b', name: '乙'}], efforts: [], permissions: ['full'], model: 'm-a'}}},
    slots: {b_1: {bot_id: 'b_1', session_id: 's_now', model}},
    runs: {r: {id: 'r', bot_id: 'b_1', session_id: 's_now', state: 'done', created_at: 1, model: 'm-a', ...run}},
  }) as unknown as Chat;
  it('is told for the last answer only, and not when it is chosen meanwhile', () => {
    assert.equal(swappedOf(chat({}), 'b_1'), '');
    assert.equal(swappedOf(chat({ran_on: 'm-b'}), 'b_1'), '上次回复自动改用了 乙');
    assert.equal(swappedOf(chat({ran_on: 'm-b', state: 'running'}), 'b_1'), '本次已自动改用 乙');
    assert.equal(swappedOf(chat({ran_on: 'm-c'}), 'b_1'), '上次回复自动改用了 m-c');
    assert.equal(swappedOf(chat({ran_on: 'm-b', session_id: 's_old'}), 'b_1'), '');
    assert.equal(swappedOf(chat({ran_on: 'm-b'}, 'm-b'), 'b_1'), '');
  });
});

describe('the model API of a Bot', () => {
  const chat = {...BASE_CHAT, bots: {b_1: {id: 'b_1', harness: {id: 'h', model: null, models: [], efforts: []}}}, slots: {}} as unknown as Chat;
  const state = (bot: object) => ({
    bots: {b_1: {id: 'b_1', machine_id: 'pc', harness: 'h', api_id: null, ...bot}}, apis: {a: {id: 'a', name: '我的 API'}},
    machines: {pc: {harnesses: [{id: 'h', model: 'ds:flash', models: [{id: 'ds:flash', name: 'flash', group: 'DeepSeek'}, {id: 'own', name: 'own'}]}]}},
  }) as unknown as S;
  it('is the one that was chosen in fan, or the one its program names', () => {
    assert.equal(apiNameOf(state({api_id: 'a'}), chat, 'b_1'), '我的 API');
    assert.equal(apiNameOf(state({}), chat, 'b_1'), 'DeepSeek');
    assert.equal(apiNameOf(state({}), {...chat, slots: {b_1: {bot_id: 'b_1', model: 'own'}}} as unknown as Chat, 'b_1'), '');
    assert.equal(apiNameOf({...state({}), bots: {}} as S, chat, 'b_1'), '');
  });
});

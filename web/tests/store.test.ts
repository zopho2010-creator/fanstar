import assert from 'node:assert/strict';
import {beforeEach, describe, it} from 'node:test';
import type {ChatNews, Message, UserNews} from '@/protocol';
import {addOlder, keepable, setDraft, setFiles, setPref, takeNews, useStore} from '@/sync/store';

function msg(seq: number, text: string, extra: Partial<Message> = {}): Message {
  return {
    id: `m_${seq}`,
    seq,
    sender_kind: 'user',
    sender_id: 'u_me',
    parts: [{kind: 'text', text}],
    recalled: false,
    created_at: seq * 1000,
    ...extra,
  };
}

function userNews(patch: Partial<UserNews> = {}): UserNews {
  return {
    type: 'user',
    rev: 1,
    reset: true,
    people: [],
    contacts: [],
    requests: [],
    apis: [],
    machines: [],
    bots: [],
    shares: [],
    abilities: [],
    packs: [],
    prefs: [],
    ...patch,
  };
}

function chatNews(patch: Partial<ChatNews> = {}): ChatNews {
  return {
    type: 'chat',
    id: 'c_1',
    rev: 1,
    reset: true,
    kind: 'group',
    title: '测试群',
    owner_id: 'u_me',
    last_seq: 0,
    members: [],
    bots: [],
    messages: [],
    group: null,
    rounds: [],
    slots: [],
    runs: [],
    parts: [],
    dues: [],
    placements: [],
    changes: [],
    drafts: [],
    uses: [],
    proposals: [],
    people: [],
    ...patch,
  };
}

describe('sync/store', () => {
  beforeEach(() => {
    useStore.setState({
      ready: false,
      online: false,
      signedOut: false,
      userRev: 0,
      me: null,
      people: {},
      contacts: {},
      requests: {},
      machines: {},
      bots: {},
      shares: {},
      memory: null,
      abilities: {},
      packs: {},
      apis: {},
      prefs: {},
      chats: {},
      outbox: [],
      drafts: {},
      lines: [],
      speech: false,
    });
  });

  it('merges incremental messages without inserting older gaps and clears outbox', () => {
    useStore.setState({
      outbox: [{client_id: 'cli_4', chat: 'c_1', at: 4000, text: 'hi', mentions: [], files: []}],
    });
    takeNews([chatNews({messages: [msg(3, 'c'), msg(4, 'd', {client_id: 'cli_4'})], last_seq: 4})]);
    assert.equal(useStore.getState().outbox.length, 0);

    takeNews([chatNews({reset: false, rev: 2, messages: [msg(1, 'too old'), msg(4, 'd2'), msg(5, 'e')], last_seq: 5})]);
    const held = useStore.getState().chats.c_1.messages;
    assert.deepEqual(
      held.map(m => [m.seq, m.parts[0]?.kind === 'text' ? m.parts[0].text : '']),
      [
        [3, 'c'],
        [4, 'd2'],
        [5, 'e'],
      ],
    );
  });

  it('prepends older pages and ignores stale responses after a reset', () => {
    takeNews([chatNews({messages: [msg(3, 'c')], last_seq: 3})]);
    addOlder('c_1', 99, {
      messages: [msg(1, 'stale')],
      more: false,
      runs: [],
      parts: [],
      dues: [],
      changes: [],
      drafts: [],
      uses: [],
    });
    assert.equal(useStore.getState().chats.c_1.messages.length, 1);

    addOlder('c_1', 3, {
      messages: [msg(1, 'a'), msg(2, 'b')],
      more: false,
      runs: [],
      parts: [],
      dues: [],
      changes: [],
      drafts: [],
      uses: [],
    });
    const chat = useStore.getState().chats.c_1;
    assert.deepEqual(chat.messages.map(m => m.seq), [1, 2, 3]);
    assert.equal(chat.begins, true);
  });

  it('filters gone chats and trims hidden messages when user prefs update', () => {
    takeNews([chatNews({id: 'c_keep', messages: [msg(1, 'old'), msg(2, 'new')], last_seq: 2})]);
    takeNews([chatNews({id: 'c_gone', messages: [msg(1, 'bye')], last_seq: 1})]);
    takeNews([
      userNews({
        prefs: [
          {chat_id: 'c_keep', read_seq: 0, mention_seq: 0, hidden_before_seq: 1, muted: false, pinned: false, archived: false, gone: false, sort: null},
          {chat_id: 'c_gone', read_seq: 0, mention_seq: 0, hidden_before_seq: 0, muted: false, pinned: false, archived: false, gone: true, sort: null},
        ],
      }),
    ]);

    const {chats} = useStore.getState();
    assert.equal(chats.c_gone, undefined);
    assert.deepEqual(chats.c_keep.messages.map(m => m.seq), [2]);
    assert.equal(chats.c_keep.begins, true);

    setPref('c_keep', {read_seq: 2, pinned: true});
    assert.equal(useStore.getState().prefs.c_keep.read_seq, 2);
    assert.equal(useStore.getState().prefs.c_keep.pinned, true);
  });

  it('keeps the files of a draft with its words, and only what can still be sent', () => {
    const file = {key: 'a', name: '合影.jpg', size: 10, at: 1000}, done = {kind: 'file' as const, id: 'f_1', name: '合影.jpg', mime: 'image/jpeg', size: 10, width: 1, height: 1};
    setFiles('c_1', () => [file, {...file, key: 'b', done}]);
    setDraft('c_1', {text: '看这张'});
    const drafts = useStore.getState().drafts;
    assert.equal(drafts.c_1?.files?.length, 2);
    assert.deepEqual(keepable(drafts, 2000).c_1?.files?.map(f => f.key), ['b']);
    assert.deepEqual(keepable(drafts, 1000 + 86_400_000).c_1?.files, []);
    setDraft('c_1', null);
    assert.equal(useStore.getState().drafts.c_1, undefined);
  });

  it('stores non-empty drafts and drops empty ones', () => {
    setDraft('c_1', {text: 'hello'});
    assert.equal(useStore.getState().drafts.c_1?.text, 'hello');
    setDraft('c_1', {text: ''});
    assert.equal(useStore.getState().drafts.c_1, undefined);
  });

  it('merges older RunParts per pos without dropping earlier steps of a spanning run', () => {
    takeNews([
      chatNews({
        messages: [msg(30, 'latest')],
        last_seq: 30,
        parts: [{run_id: 'r_1', pos: 2, body: {kind: 'text', text: 'newer-2'}}],
      }),
    ]);
    addOlder('c_1', 30, {
      messages: [msg(29, 'earlier')],
      more: false,
      runs: [],
      parts: [
        {run_id: 'r_1', pos: 0, body: {kind: 'text', text: 'older-0'}},
        {run_id: 'r_1', pos: 1, body: {kind: 'text', text: 'older-1'}},
        {run_id: 'r_1', pos: 2, body: {kind: 'text', text: 'stale-2'}},
      ],
      dues: [],
      changes: [],
      drafts: [],
      uses: [],
    });
    const parts = useStore.getState().chats.c_1.parts.r_1;
    assert.deepEqual(
      parts.map(p => [p.pos, p.body.kind === 'text' ? p.body.text : '']),
      [
        [0, 'older-0'],
        [1, 'older-1'],
        [2, 'newer-2'],
      ],
    );
  });
});

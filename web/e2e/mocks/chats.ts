import type {ChatNews} from '../../src/protocol';
import {DAY, HOUR, json, MIN, NOW, TINY_PNG, type MockRequest} from './helpers';

const place = (id: string, name: string, icon: string, color: number, more: object) => ({
  id: `pl_${id}`, component_id: `c_${id}`, version: 1, hash: `h_${id}`, name, icon, color, sub: '', sort: 1, placed_by: 'u_me', items_rev: 1, created_at: NOW - 8 * DAY, removed_at: null, native: false, ...more,
});
const item = (collection: string, id: string, body: object, n: number) => ({collection, id, body, by_kind: 'user', by_id: 'u_me', created_at: NOW - DAY + n, updated_at: NOW - DAY + n, deleted: false});
const form = (card: object, collections: object) => ({name: '', icon: 'wallet', color: 1, about: '', format: 1, collections, permissions: [], hosts: [], sample: {}, license: '', news: '', card});
const TASKS = [['订植物园门票', 'u_bob'], ['买野餐垫和水', 'u_me'], ['给妈妈带双软底鞋', ''], ['查周六天气，顺便看看路上堵不堵，要不要提前一小时出发', 'b_dev']];
export const CONTENTS: Record<string, {manifest: object; items: object[]}> = {
  pl_todo: {
    manifest: form({style: 'list', collection: 'tasks', done: [{state: 'done'}, {state: 'dropped'}]}, {tasks: {name: '任务', about: '', title: 'title', tasks: true, fields: {title: {type: 'text', pos: 0}, who: {type: 'member', pos: 1}, state: {type: 'text', pos: 2}}}}),
    items: [...TASKS.map(([title, who], n) => item('tasks', `t${n}`, {title, state: 'open', ...(who ? {who} : {})}, n)), item('tasks', 't9', {title: '已经办完的事', state: 'done'}, 9)],
  },
  pl_album: {manifest: form({style: 'image', collection: 'photos', field: 'image'}, {photos: {name: '照片', about: '', title: 'album', fields: {image: {type: 'image', pos: 0}}}}), items: [item('photos', 'p1', {image: 'f_img_1'}, 1)]},
  pl_money: {manifest: form({style: 'number', collection: 'rows', field: 'money'}, {rows: {name: '账', about: '', title: 'what', fields: {money: {type: 'number', unit: '元', pos: 0}}}}), items: [item('rows', 'r1', {money: 128}, 1), item('rows', 'r2', {money: 90.5}, 2)]},
};
export const GROUP_CHAT: ChatNews = {
  type: 'chat',
  id: 'c_group',
  rev: 3,
  reset: true,
  kind: 'group',
  title: '产品开发群',
  owner_id: 'u_me',
  last_seq: 3,
  members: [
    {kind: 'user', id: 'u_me', nickname: null, left: false},
    {kind: 'user', id: 'u_bob', nickname: null, left: false},
    {kind: 'bot', id: 'b_dev', nickname: null, left: false},
    {kind: 'bot', id: 'b_api', nickname: null, left: false},
  ],
  people: [
    {id: 'u_me', name: '林知夏', username: 'alice', avatar: null},
    {id: 'u_bob', name: '周行远', username: 'bob', avatar: null},
  ],
  bots: [
    {
      id: 'b_dev',
      owner_id: 'u_me',
      name: '星河',
      shape: 2,
      color: 1,
      duty: '负责代码实现与排查',
      persona: '负责代码实现与排查',
      model: 'gpt-5-codex',
      effort: 'high',
      permission: 'ask',
      archived: false,
      machine_id: 'm_studio',
      online: true,
      computer: true,
      off: null,
      pack: {id: 'pk_dev', name: '前端开发'},
      harness: {
        id: 'codex',
        name: 'Codex',
        version: '0.42.0',
        state: 'ready',
        note: '',
        models: [{id: 'gpt-5-codex', name: 'GPT-5 Codex'}],
        model: 'gpt-5-codex',
        efforts: [{id: 'high', name: '深'}],
        effort: 'high',
        permissions: ['read', 'ask', 'edits', 'full'],
        steer: true,
        ranges: false,
        rooms: true,
      },
    },
    {
      id: 'b_api',
      owner_id: 'u_me',
      name: '文档审校',
      shape: 4,
      color: 3,
      duty: '只读审查方案与接口文档',
      persona: '只读审查方案与接口文档',
      model: 'gpt-4o',
      effort: null,
      permission: 'read',
      archived: false,
      machine_id: null,
      online: true,
      computer: false,
      off: null,
      pack: {id: 'pk_review', name: '日常办公'},
      harness: {
        id: 'api',
        name: '模型 API',
        version: '',
        state: 'ready',
        note: '',
        models: [{id: 'gpt-4o', name: 'GPT-4o'}],
        model: 'gpt-4o',
        efforts: [],
        effort: null,
        permissions: ['read'],
        steer: false,
        ranges: true,
      },
    },
  ],
  group: {
    coordinator_id: 'b_dev',
    relay_limit: 4,
    worktrees: true,
    panel_locked: false,
    goal: '开发预约小程序，元旦前上线。\n接口文档以 docs/api.md 为准。\n发布前先由文档审校检查。',
  },
  rounds: [],
  slots: [
    {
      bot_id: 'b_dev',
      session_id: 's_group_dev',
      model: 'gpt-5-codex',
      effort: 'high',
      permission: 'ask',
      directory: 'E:\\projects\\fan',
      branch: {name: 'integrate/all', ahead: 0, files: 0},
      paused: false,
      previous_id: null,
      session_model: 'gpt-5-codex',
      session_effort: 'high',
      fresh: false,
      session_title: '集成联调记录',
    },
  ],
  placements: [
    place('status', '状态', 'activity', 210, {native: true, sort: 1}),
    place('todo', '待办', 'list-checks', 210, {card: true, sort: 2, sub: '4 项未开始'}),
    place('album', '相册', 'images', 26, {card: true, sort: 3, sub: '1 张照片'}),
    place('money', '记账', 'wallet', 152, {card: true, sort: 4, sub: '2 笔'}),
    place('vote', '投票', 'vote', 288, {sort: 5}),
  ],
  messages: [
    {
      id: 'm_g1',
      seq: 1,
      sender_kind: 'system',
      parts: [{kind: 'event', event: 'note', by: 'u_me', who: [], text: '已接入集成联调工作空间'}],
      created_at: NOW - 3 * HOUR,
      recalled: false,
    },
    {
      id: 'm_g2',
      seq: 2,
      sender_kind: 'user',
      sender_id: 'u_bob',
      parts: [{kind: 'text', text: '接口文档已经合并到 docs/api.md，大家按新字段验证。'}],
      created_at: NOW - 2 * HOUR,
      recalled: false,
      reactions: [{emoji: '👍', users: ['u_me', 'u_bob']}],
    },
    {
      id: 'm_g3',
      seq: 3,
      sender_kind: 'user',
      sender_id: 'u_me',
      parts: [{kind: 'file', id: 'f_voice_1', name: '语音.webm', mime: 'audio/webm', size: 14200, width: null, height: null, seconds: 12, text: '桌面和移动端截图都核对一下'}],
      created_at: NOW - 20 * MIN,
      recalled: false,
    },
  ],
  runs: [],
  parts: [],
  dues: [],
  changes: [],
  drafts: [],
  uses: [],
};

export const DIRECT_BOT_CHAT: ChatNews = {
  type: 'chat',
  id: 'c_direct_bot',
  rev: 1,
  reset: true,
  kind: 'direct',
  title: null,
  owner_id: 'u_me',
  last_seq: 2,
  members: [
    {kind: 'user', id: 'u_me', nickname: null, left: false},
    {kind: 'bot', id: 'b_dev', nickname: null, left: false},
  ],
  people: [{id: 'u_me', name: '林知夏', username: 'alice', avatar: null}],
  bots: [GROUP_CHAT.bots[0]],
  group: null,
  rounds: [],
  slots: [
    {
      bot_id: 'b_dev',
      session_id: 's_direct_dev',
      model: 'gpt-5-codex',
      effort: 'high',
      permission: 'ask',
      directory: 'E:\\projects\\fan',
      branch: null,
      paused: false,
      previous_id: null,
      session_model: 'gpt-5-codex',
      session_effort: 'high',
      fresh: false,
      context: {used: 84_000, size: 200_000, model: 'gpt-5-codex'},
      session_title: null,
    },
  ],
  placements: [place('status', '状态', 'activity', 210, {native: true, sort: 1}), place('todo', '待办', 'list-checks', 210, {card: true, sort: 2}), place('album', '相册', 'images', 26, {card: true, sort: 3})],
  messages: [
    {
      id: 'm_d1',
      seq: 1,
      sender_kind: 'user',
      sender_id: 'u_me',
      parts: [{kind: 'text', text: '帮我确认一下多账户额度进度条逻辑'}],
      created_at: NOW - 45 * MIN,
      recalled: false,
    },
    {
      id: 'm_d2',
      seq: 2,
      sender_kind: 'bot',
      sender_id: 'b_dev',
      parts: [{kind: 'text', text: '已经核对过了：低于等于 15% 显示警告色，为 0% 显示错误色。'}],
      created_at: NOW - 44 * MIN,
      recalled: false,
    },
  ],
  runs: [
    {
      id: 'r_1',
      bot_id: 'b_dev',
      session_id: 's_direct_dev',
      state: 'done',
      requested_by: 'u_me',
      decider_id: 'u_me',
      stop_requested: false,
      yields: false,
      created_at: NOW - 45 * MIN,
      ended_at: NOW - 44 * MIN,
      permission: 'ask',
      replies: [{message_id: 'm_d2', from_pos: 0}],
    },
  ],
  parts: [{run_id: 'r_1', pos: 0, body: {kind: 'text', text: '已经核对过了：低于等于 15% 显示警告色，为 0% 显示错误色。'}}],
  dues: [],
  changes: [],
  drafts: [],
  uses: [{run_id: 'r_1', count: 2}],
};

export const DIRECT_BOB_CHAT: ChatNews = {
  type: 'chat',
  id: 'c_direct_bob',
  rev: 1,
  reset: true,
  kind: 'direct',
  title: null,
  owner_id: null,
  last_seq: 1,
  members: [
    {kind: 'user', id: 'u_me', nickname: null, left: false},
    {kind: 'user', id: 'u_bob', nickname: null, left: false},
  ],
  people: [
    {id: 'u_me', name: '林知夏', username: 'alice', avatar: null},
    {id: 'u_bob', name: '周行远', username: 'bob', avatar: null},
  ],
  bots: [],
  group: null,
  rounds: [],
  slots: [],
  placements: [],
  messages: [
    {
      id: 'm_b1',
      seq: 1,
      sender_kind: 'user',
      sender_id: 'u_bob',
      parts: [{kind: 'text', text: '插件市场截图准备好了吗？'}],
      created_at: NOW - 8 * MIN,
      recalled: false,
    },
  ],
  runs: [],
  parts: [],
  dues: [],
  changes: [],
  drafts: [],
  uses: [],
};

/** Topics with the same Bot: one it works on, one with something new, one that waits, and those of long ago. */
const topic = (n: number, title: string | null, said: string, at: number, more: Partial<ChatNews> = {}): ChatNews => ({
  ...DIRECT_BOT_CHAT, id: `c0_${n}`, title, parent_id: 'c_direct_bot', placements: [], uses: [], parts: [], runs: [], last_seq: 2,
  messages: [{...DIRECT_BOT_CHAT.messages[0], id: `m_t${n}_1`, parts: [{kind: 'text', text: title ?? ''}], created_at: at - MIN}, {...DIRECT_BOT_CHAT.messages[1], id: `m_t${n}_2`, parts: [{kind: 'text', text: said}], created_at: at}],
  ...more,
});
const branched = {id: 'm_t1_0', seq: 1, sender_kind: 'system' as const, sender_id: null, parts: [{kind: 'event' as const, event: 'branched' as const, by: 'u_me', who: [], text: ''}], created_at: NOW - 4 * MIN, recalled: false};
/** What a Bot leaves behind where it opened a topic of its own accord. */
const begun = {...branched, id: 'm_t1_3', seq: 3, parts: [{kind: 'event' as const, event: 'note' as const, by: 'b_dev', who: [], text: '已新建话题“整理接口文档”', topic: 'c0_2'}], created_at: NOW - 2 * MIN};
const run = (n: number, state: 'running' | 'waiting') => [{...DIRECT_BOT_CHAT.runs[0], id: `r_t${n}`, state, ended_at: null, replies: []}];
export const TOPICS: ChatNews[] = [
  topic(1, '修复登录超时', '', NOW, {runs: run(1, 'running'), parts: [{run_id: 'r_t1', pos: 0, body: {kind: 'step', title: 'session.rs', tool: 'edit', status: 'running', paths: ['E:\\projects\\fan\\session.rs']}}], messages: [branched, {...DIRECT_BOT_CHAT.messages[0], id: 'm_t1_1', seq: 2, parts: [{kind: 'text', text: '登录页等 30 秒才报超时，改成 10 秒，失败时给个重试按钮'}], created_at: NOW - 3 * MIN}, begun]}),
  topic(2, '整理接口文档', '文档整理好了', NOW - 5 * MIN),
  topic(3, '升级测试库', '', NOW - 9 * MIN, {runs: run(3, 'waiting')}),
  ...['把构建时间从两分钟降到三十秒以内的几种办法', '写发布说明', '清理旧依赖', '调查内存占用'].map((title, k) => topic(4 + k, title, '好了', NOW - (k + 1) * DAY)),
];
/** The chat they all belong to, once there are others. */
export const FIRST_TOPIC = {...DIRECT_BOT_CHAT, title: '三千元手机选购'} as ChatNews;
export const TOPIC_PREFS = TOPICS.map(t => ({chat_id: t.id, read_seq: t.id === 'c0_2' ? 0 : 3, mention_seq: 0, hidden_before_seq: 0, muted: false, pinned: false, gone: false, sort: null}));

export function handleChats({route, path, method}: MockRequest): Promise<void> | null {
  if (path === '/messages/forward') return json(route, {});
  if (/^\/chats\/[^/]+\/topics$/.test(path) && method === 'POST') return json(route, {id: 'c0_2'});
  if (path.endsWith('/handover')) return json(route, method === 'POST' ? {chat_id: 'c0_2'} : {text: '最近聊过的：\n远航：整理接口文档\n星河：文档整理好了', messages: 2, files: 0});
  if (path.match(/^\/chats\/[^/]+(\/bots\/[^/]+)?$/) && (method === 'PATCH' || method === 'DELETE')) {
    return json(route, {});
  }
  if (path === '/files/f_img_1') return route.fulfill({contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"><path fill="#cfe3b4" d="M0 0h400v300H0z"/><circle cx="150" cy="80" r="26" fill="#fff"/><path fill="#6f9468" d="M0 190q90-70 190 0t210-20v130H0z"/><path fill="#3f6b45" d="M0 250q120-60 230 0t170-10v60H0z"/></svg>'});
  const items = path.match(/^\/placements\/([^/]+)\/items$/), held = items && CONTENTS[items[1]];
  if (held && method === 'GET') return json(route, {...held, rev: 1, hash: items[1].replace('pl_', 'h_')});
  if (held) return json(route, {change: 'e_1'});
  if (/^\/chats\/[^/]+\/bots\/[^/]+\/quota$/.test(path)) return json(route, {shown: true, quotas: [{group: '', models: [], minutes: 300, left: 63, resets_at: Date.now() + 2 * HOUR}, {group: '', models: [], minutes: 10_080, left: 12, resets_at: Date.now() + 3 * DAY}], quota_at: NOW, balance: null});
  if (/^\/chats\/[^/]+\/bots\/[^/]+\/commands$/.test(path)) return json(route, {items: [{name: 'unslop', run: '/unslop', about: '精修界面和文字', skill: true}, {name: 'review', run: '/review', about: '检查当前的改动', hint: '要看什么'}, {name: 'init', run: '/init', about: '生成项目说明文件'}]});
  if (/^\/chats\/[^/]+\/bots\/[^/]+\/context$/.test(path)) return json(route, path.includes('c_direct_bot') ? {used: 84_000, size: 200_000, exact: true, parts: [
    {kind: 'talk', tokens: 31_000}, {kind: 'tools', tokens: 26_600}, {kind: 'results', tokens: 14_300, items: [{name: 'Read', tokens: 9_800}, {name: 'Bash', tokens: 4_500}]},
    {kind: 'skills', tokens: 7_500, items: [{name: 'frontend-design', tokens: 1_200}, ...Array.from({length: 24}, (_, n) => ({name: `skill-${n + 1}`, tokens: 260}))]}, {kind: 'system', tokens: 4_600}]}
    : {used: 84_000, size: 200_000, exact: false, parts: [{kind: 'talk', tokens: 41_000}, {kind: 'results', tokens: 24_200}, {kind: 'other', tokens: 17_000}, {kind: 'role', tokens: 1_800}]});
  if (/^\/chats\/[^/]+\/bots\/[^/]+\/(compact|session)$/.test(path)) return json(route, {});
  if (path === '/search' && method === 'POST') {
    const req = route.request();
    const {kind = 'messages', text = ''} = (req.postDataJSON?.() ?? {}) as {kind?: string; text?: string};
    if (!text.trim()) return json(route, {items: [], next: null});
    if (kind === 'names') {
      return json(route, {
        items: [
          {kind: 'group', id: 'c_group', chat_id: 'c_group', name: '产品开发群'},
          {kind: 'bot', id: 'b_dev', chat_id: 'c_direct_bot', name: '星河', username: null},
        ],
      });
    }
    if (kind === 'files') {
      return json(route, {
        items: [
          {id: 'f_doc_1', name: '接口文档-api.md', mime: 'text/markdown', size: 18400, chat_id: 'c_group', seq: 2, sender_kind: 'user', sender_id: 'u_bob', created_at: NOW - 2 * HOUR},
        ],
        next: null,
      });
    }
    return json(route, {
      items: [
        {id: 'm_g2', chat_id: 'c_group', seq: 2, sender_kind: 'user', sender_id: 'u_bob', created_at: NOW - 2 * HOUR, text: '接口文档已经合并到 docs/api.md，大家按新字段验证。'},
      ],
      next: null,
    });
  }
  if (path === '/stickers' && method === 'GET') {
    return json(route, {items: [{id: 'k_1', width: 64, height: 64}]});
  }
  if (path === '/stickers/k_1' && method === 'GET') {
    return route.fulfill({status: 200, contentType: 'image/png', body: TINY_PNG});
  }
  return null;
}

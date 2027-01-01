import type {UserNews} from '../../src/protocol';
import {DAY, HOUR, json, MIN, NOW, type MockRequest} from './helpers';

export const USER_NEWS: UserNews = {
  type: 'user',
  rev: 1,
  reset: true,
  me: {
    id: 'u_me',
    username: 'alice',
    name: '林知夏',
    role: 'admin',
    avatar: null,
    preferences: {},
    readonly: false,
  },
  prefs: [
    {chat_id: 'c_group', read_seq: 3, mention_seq: 0, hidden_before_seq: 0, muted: false, pinned: true, gone: false, sort: 1},
    {chat_id: 'c_direct_bot', read_seq: 2, mention_seq: 0, hidden_before_seq: 0, muted: false, pinned: false, gone: false, sort: null},
    {chat_id: 'c_direct_bob', read_seq: 0, mention_seq: 0, hidden_before_seq: 0, muted: false, pinned: false, gone: false, sort: null},
  ],
  contacts: [
    {kind: 'user', id: 'u_bob', state: 'friend', remark: '老周'},
    {kind: 'user', id: 'u_carol', state: 'friend', remark: null},
  ],
  requests: [
    {id: 'fr_1', from_id: 'u_carol', note: '产品团队同事', state: 'pending', created_at: NOW - 2 * HOUR},
  ],
  people: [
    {id: 'u_me', name: '林知夏', username: 'alice', avatar: null},
    {id: 'u_bob', name: '周行远', username: 'bob', avatar: null},
    {id: 'u_carol', name: '陈语', username: 'carol', avatar: null},
  ],
  machines: [
    {
      id: 'm_studio',
      name: '主力笔记本',
      platform: 'win32',
      version: '0.4.1',
      protocol: 2,
      online: true,
      last_seen_at: NOW - 15_000,
      created_at: NOW - 14 * DAY,
      removed: false,
      directories: ['E:\\projects\\fan', 'E:\\projects\\docs'],
      update_available: true,
      update: null,
      auto_update: true,
      awake: 'work',
      screen: true,
      harnesses: [
        {
          id: 'codex',
          name: 'Codex',
          version: '0.42.0',
          state: 'ready',
          note: '',
          models: [
            {id: 'gpt-5-codex', name: 'GPT-5 Codex'},
            {id: 'gpt-4.1', name: 'GPT-4.1'},
          ],
          model: 'gpt-5-codex',
          efforts: [
            {id: 'low', name: '轻'},
            {id: 'high', name: '深'},
          ],
          effort: 'high',
          permissions: ['read', 'ask', 'edits', 'full'],
          steer: true,
          ranges: true,
          apis: ['openai'],
          hidden: false,
          programs: [
            {path: 'C:\\Users\\alice\\AppData\\Roaming\\npm\\codex.cmd', version: '0.42.0'},
            {path: 'D:\\tools\\codex\\codex.exe', version: '0.40.1'},
          ],
          program: 'C:\\Users\\alice\\AppData\\Roaming\\npm\\codex.cmd',
          login: true,
          many: true,
          updates: true,
          updating: false,
          update_note: '有新版本 0.43.0',
          history: true,
          accounts: [
            {
              id: '',
              name: 'alice@example.com',
              state: 'ready',
              note: '',
              link: null,
              quota_at: NOW - 3 * MIN,
              quotas: [
                {group: '5 小时窗口', models: ['gpt-5-codex'], minutes: 300, left: 76, resets_at: Date.now() + 2 * HOUR},
                {group: '每周额度', models: ['gpt-5-codex', 'gpt-4.1'], minutes: 10080, left: 12, resets_at: Date.now() + 3 * DAY},
              ],
            },
            {
              id: 'acc_work',
              name: '工作账户',
              state: 'ready',
              note: '团队席位',
              link: null,
              quota_at: NOW - 10 * MIN,
              quotas: [
                {group: '今日限额', models: ['gpt-5-codex'], minutes: 1440, left: 0, resets_at: Date.now() + 6 * HOUR},
              ],
            },
          ],
        },
        {
          id: 'claude',
          name: 'Claude Code',
          version: '1.0.20',
          state: 'ready',
          note: '',
          models: [{id: 'claude-sonnet-4', name: 'Claude Sonnet 4'}],
          model: 'claude-sonnet-4',
          efforts: [],
          effort: null,
          permissions: ['read', 'ask', 'full'],
          steer: true,
          ranges: true,
          apis: ['anthropic'],
          hidden: false,
          updates: true,
          updating: true,
          update_note: '正在安装 1.0.21',
          login: true,
          many: false,
          history: false,
          remembered: 46,
          accounts: [
            {
              id: '',
              name: '默认登录',
              state: 'signed_out',
              note: '登录已过期',
              link: null,
              quota_at: null,
              quotas: [],
            },
          ],
        },
      ],
    },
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
      machine_id: 'm_studio',
      harness: 'codex',
      api_id: null,
      directory: 'E:\\projects\\fan',
      model: 'gpt-5-codex',
      effort: 'high',
      permission: 'ask',
      joinable: true,
      pack_id: 'pk_dev',
      archived: false,
      deleted: false,
      created_at: NOW - 10 * DAY,
      account: 'acc_work',
    },
    {
      id: 'b_api',
      owner_id: 'u_me',
      name: '文档审校',
      shape: 4,
      color: 3,
      duty: '只读审查方案与接口文档',
      persona: '只读审查方案与接口文档',
      machine_id: null,
      harness: null,
      api_id: 'api_oa',
      directory: null,
      model: 'gpt-4o',
      effort: null,
      permission: 'read',
      joinable: false,
      pack_id: 'pk_review',
      archived: false,
      deleted: false,
      created_at: NOW - 5 * DAY,
      account: null,
    },
    {
      id: 'b_old',
      owner_id: 'u_me',
      name: '旧助手',
      shape: 1,
      color: 3,
      duty: '早期测试',
      persona: '早期测试',
      machine_id: null,
      harness: null,
      api_id: 'api_oa',
      directory: null,
      model: 'gpt-4o',
      effort: null,
      permission: 'read',
      joinable: false,
      pack_id: 'pk_review',
      archived: true,
      deleted: false,
      created_at: NOW - 5 * DAY,
      account: null,
    },
  ],
  machine_shares: [],
  shared_machines: [],
  memory: {rev: 2, pending: 2, bots: {b_dev: 2, 'c_group/b_dev': 2}},
  abilities: [
    {
      id: 'ab_skill_lint',
      kind: 'skill',
      name: 'ui-review',
      about: '检查页面排版、溢出与对比度',
      license: 'MIT',
      source: '繁星自带',
      only_for: null,
      looks: false,
      version: 1,
      secrets: [],
      proposed_by: null,
      why: '',
      removed: false,
      builtin: true,
    },
    {
      id: 'ab_mcp_notes',
      kind: 'mcp',
      name: 'notes',
      about: '读取与检索项目笔记',
      license: 'MIT',
      source: '主力笔记本',
      only_for: null,
      looks: true,
      version: 2,
      secrets: [{name: 'API_TOKEN', set: false}],
      proposed_by: null,
      why: '',
      removed: false,
      builtin: false,
    },
    {
      id: 'ab_proposed',
      kind: 'skill',
      name: 'release-check',
      about: '发版前快速核对变更与文档',
      license: 'Apache-2.0',
      source: '星河提议',
      only_for: null,
      looks: false,
      version: 1,
      secrets: [],
      proposed_by: 'b_dev',
      why: '最近三次发版都重复做了这几步',
      removed: false,
      builtin: false,
    },
  ],
  packs: [
    {id: 'pk_dev', name: '前端开发', items: ['ab_skill_lint', 'ab_mcp_notes'], removed: false},
    {id: 'pk_review', name: '日常办公', items: ['ab_skill_lint'], removed: false},
    {id: 'pk_custom', name: '发布检查', items: [], removed: false},
  ],
  apis: [
    {
      id: 'api_oa',
      mine: true,
      name: 'OpenAI 主站',
      protocol: 'openai',
      base_url: 'https://api.openai.com/v1',
      enabled: true,
      removed: false,
      models: [
        {id: 'gpt-4o', name: 'GPT-4o', images: true, tools: true, context: 128000, output: 16384},
        {id: 'gpt-4.1-mini', name: 'GPT-4.1 Mini', images: true, tools: true, context: 128000, output: 16384},
      ],
      chosen: ['gpt-4o'],
      balance: {left: 18.5, unit: 'USD', at: NOW - 5 * MIN, way: '/v1/usage'},
      created_at: NOW - 20 * DAY,
    },
    {
      id: 'api_ds',
      mine: true,
      name: 'DeepSeek',
      protocol: 'openai',
      base_url: 'https://api.deepseek.com/v1',
      enabled: true,
      removed: false,
      problem: 'bad_key',
      detail: 'HTTP 401',
      models: [{id: 'deepseek-chat', name: 'DeepSeek Chat', tools: true}],
      chosen: null,
      created_at: NOW - 12 * DAY,
    },
    {
      id: 'api_claude',
      mine: true,
      name: 'Claude',
      protocol: 'anthropic',
      base_url: 'https://api.anthropic.com/v1',
      enabled: true,
      removed: false,
      models: [{id: 'claude-sonnet-4', name: 'Claude Sonnet 4', images: true, tools: true}],
      chosen: null,
      created_at: NOW - 7 * DAY,
    },
  ],
};

export function handleAccount({route, path, method}: MockRequest): Promise<void> | null {
  if (path === '/me/assistant') return json(route, method === 'GET' ? {enabled: true, bot_id: 'b_api', friends: null, status: '本周出差，周日返回。紧急事项请电话联系。', able: ['b_api']} : {});
  if (/^\/letters\/[^/]+$/.test(path) && method === 'GET') {
    return json(route, {messages: [
      {friend: true, text: '在吗？打电话没接', at: NOW}, {friend: false, text: '本周出差，周日返回。请问有什么事需要转达？', at: NOW + 60_000},
      {friend: true, text: '周六的聚餐想改到周日晚上六点，地点不变', at: NOW + 180_000}, {friend: true, text: '今晚十点前要订位', at: NOW + 200_000},
      {friend: false, text: '已记录：聚餐改到周日晚上六点，地点不变，今晚十点前答复。能否参加由本人确认。', at: NOW + 240_000},
    ]});
  }
  if (path === '/friends/u_bob/bots' && method === 'GET') {
    return json(route, {bots: [
      {id: 'b_trip', name: '旅行助手', shape: 1, color: 4, online: true, joinable: true},
      {id: 'b_food', name: '今天吃什么', shape: 3, color: 2, online: true, joinable: false},
    ]});
  }
  if (/^\/friends\/[^/]+\/bots$/.test(path) && method === 'GET') return json(route, {bots: []});
  if (/^\/runs\/[^/]+\/answers\/\d+$/.test(path)) return json(route, {});
  if (path === '/me' && method === 'PATCH') return json(route, {});
  if (path === '/contacts/user/u_bob' && method === 'GET') return json(route, {about: '做预约系统的，周末爬山', assistant: {bot_id: 'b_trip', name: '旅行助手', shape: 1, color: 4}});
  if (/^\/contacts\/user\/[^/]+$/.test(path) && method === 'GET') return json(route, {about: '', assistant: null});
  if (/^\/machines\/[^/]+\/shares\/[^/]+$/.test(path)) return json(route, {});
  if (/^\/bots\/[^/]+$/.test(path) && method === 'PATCH') return json(route, {});
  if (/^\/bots\/[^/]+\/visit$/.test(path)) return json(route, {chat_id: 'c_guest'});
  if (path === '/me/export' && method === 'GET') {
    return json(route, {
      state: 'ready',
      size: 2_457_600,
      created_at: NOW - 45 * MIN,
      expires_at: NOW + 2 * DAY,
    });
  }
  if (path === '/me/logins' && method === 'GET') {
    return json(route, {
      items: [
        {id: 'lg_web', client: 'web', device: 'Edge · Windows', created_at: NOW - 5 * DAY, last_seen_at: NOW - MIN, expires_at: NOW + 85 * DAY, current: true},
        {id: 'lg_ios', client: 'ios', device: 'iPhone 16 Pro', created_at: NOW - 9 * DAY, last_seen_at: NOW - 2 * HOUR, expires_at: NOW + 81 * DAY, current: false},
        {id: 'lg_mac', client: 'web', device: 'Safari · macOS', created_at: NOW - 15 * DAY, last_seen_at: NOW - DAY, expires_at: NOW + 75 * DAY, current: false},
      ],
    });
  }
  if (path === '/push' && method === 'GET') {
    return json(route, {
      key: 'BEl62iUYgUivxIkv69yViEuiBIa-Ib9-SkvMeAtA3LFgDzkrxZJjSgSnfckjBJuBkr3qBUYIHBQFLXYp5Nksh8U', // gitleaks:allow, made up
      kinds: {web: true, apple: true, huawei: false, xiaomi: false},
    });
  }
  return null;
}

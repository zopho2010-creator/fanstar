import {DAY, HOUR, json, NOW, type MockRequest} from './helpers';

const MARKET_CATEGORIES = [
  {id: 'productivity', name: '效率'},
  {id: 'dev', name: '开发'},
  {id: 'team', name: '协作'},
];

const MARKET_LISTINGS = [
  {
    component_id: 'comp_board',
    version: 2,
    latest_version: 2,
    category: 'team',
    state: 'listed',
    summary: '轻量化团队看板，支持拖动状态与成员筛选',
    listed_at: NOW - 6 * DAY,
    updated_at: NOW - DAY,
    unlisted_at: null,
    name: '任务看板',
    icon: 'Kanban',
    color: 2,
    about: '适合小团队日常排期和进度同步',
    license: 'MIT',
    permissions: ['members', 'remind'],
    hosts: [],
    news: '新增负责人筛选',
    hash: 'h_board_v2',
    author_id: 'u_bob',
    author_name: '周行远',
    origin_author: null,
    origin_source: null,
    disabled: false,
    disabled_reason: null,
    user_count: 28,
    chat_count: 14,
    in_library: true,
    installed_version: 1,
    shots: [],
  },
  {
    component_id: 'comp_timer',
    version: 1,
    latest_version: 1,
    category: 'productivity',
    state: 'listed',
    summary: '群内共享番茄钟与阶段提醒',
    listed_at: NOW - 4 * DAY,
    updated_at: NOW - 4 * DAY,
    unlisted_at: null,
    name: '专注计时器',
    icon: 'Timer',
    color: 4,
    about: '同步专注阶段并自动发送提醒',
    license: 'Apache-2.0',
    permissions: ['remind'],
    hosts: ['api.example.com'],
    news: '',
    hash: 'h_timer_v1',
    author_id: 'u_carol',
    author_name: '陈语',
    origin_author: null,
    origin_source: null,
    disabled: false,
    disabled_reason: null,
    user_count: 11,
    chat_count: 6,
    in_library: false,
    installed_version: null,
    shots: [],
  },
  {
    component_id: 'comp_old',
    version: 1,
    latest_version: 1,
    category: 'dev',
    state: 'unlisted',
    summary: '旧版接口调试面板',
    listed_at: NOW - 15 * DAY,
    updated_at: NOW - 3 * DAY,
    unlisted_at: NOW - 3 * DAY,
    name: '旧调试器',
    icon: 'Bug',
    color: 5,
    about: '已由新版替代',
    license: 'MIT',
    permissions: [],
    hosts: [],
    news: '',
    hash: 'h_old_v1',
    author_id: 'u_bob',
    author_name: '周行远',
    origin_author: null,
    origin_source: null,
    disabled: false,
    disabled_reason: null,
    user_count: 3,
    chat_count: 2,
    in_library: false,
    installed_version: null,
    shots: [],
  },
  {
    component_id: 'comp_bad',
    version: 1,
    latest_version: 1,
    category: 'dev',
    state: 'unlisted',
    summary: '存在异常请求的插件',
    listed_at: NOW - 12 * DAY,
    updated_at: NOW - 2 * DAY,
    unlisted_at: NOW - 2 * DAY,
    name: '可疑脚本工具',
    icon: 'ShieldAlert',
    color: 0,
    about: '已被管理员停用',
    license: 'MIT',
    permissions: ['say'],
    hosts: ['evil.example.com'],
    news: '',
    hash: 'h_bad_v1',
    author_id: 'u_carol',
    author_name: '陈语',
    origin_author: null,
    origin_source: null,
    disabled: true,
    disabled_reason: '外呼域名异常，已停用核查',
    user_count: 1,
    chat_count: 1,
    in_library: false,
    installed_version: null,
    shots: [],
  },
];

const MARKET_INDEXES = [
  {
    id: 'idx_team',
    url: 'https://market.example.com/api/market/index',
    name: '团队内部插件源',
    added_by: 'u_me',
    created_at: NOW - 10 * DAY,
  },
];

const MARKET_REPORTS = [
  {
    id: 'rep_1',
    component_id: 'comp_timer',
    name: '专注计时器',
    author_id: 'u_carol',
    author_name: '陈语',
    reporter_id: 'u_bob',
    reporter_name: '周行远',
    reason: 'privacy',
    detail: '建议核实外部域名 api.example.com 的用途说明。',
    state: 'open',
    resolution: null,
    handled_by: null,
    created_at: NOW - 3 * HOUR,
    handled_at: null,
    disabled: false,
    disabled_reason: null,
    listed_state: 'listed',
  },
  {
    id: 'rep_2',
    component_id: 'comp_board',
    name: '任务看板',
    author_id: 'u_bob',
    author_name: '周行远',
    reporter_id: 'u_carol',
    reporter_name: '陈语',
    reason: 'broken',
    detail: '旧版本刷新较慢。',
    state: 'dismissed',
    resolution: 'v2 已优化性能',
    handled_by: 'u_me',
    created_at: NOW - 5 * DAY,
    handled_at: NOW - 4 * DAY,
    disabled: false,
    disabled_reason: null,
    listed_state: 'listed',
  },
  {
    id: 'rep_3',
    component_id: 'comp_bad',
    name: '可疑脚本工具',
    author_id: 'u_carol',
    author_name: '陈语',
    reporter_id: 'u_bob',
    reporter_name: '周行远',
    reason: 'malicious',
    detail: '检测到未声明的外呼域名。',
    state: 'actioned',
    resolution: '已停用并通知作者核查',
    handled_by: 'u_me',
    created_at: NOW - 3 * DAY,
    handled_at: NOW - 2 * DAY,
    disabled: true,
    disabled_reason: '外呼域名异常，已停用核查',
    listed_state: 'unlisted',
  },
];

export function handleMarket({route, url, path, method}: MockRequest): Promise<void> | null {
  if (path === '/components' && method === 'GET') {
    return json(route, {
      items: [
        {
          id: 'comp_board',
          name: '任务看板',
          icon: 'Kanban',
          color: 2,
          version: 1,
          latest: 2,
          from_id: null,
          author_id: 'u_bob',
          hash: 'h_board_v1',
          chats: [{chat_id: 'c_group', placement_id: 'pl_board', version: 1, latest: 2, has_update: true}],
          has_update: true,
          listed_state: 'listed',
          license: 'MIT',
        },
      ],
      own: [
        {id: 'c_about', name: '关于', icon: 'Info', color: 1, about: '群的目标、决定和成员分工', native: true},
        {id: 'c_files', name: '改动', icon: 'FileDiff', color: 3, about: '查看 Bot 的文件改动', native: true},
      ],
    });
  }
  if (path === '/market/categories' && method === 'GET') {
    return json(route, {items: MARKET_CATEGORIES});
  }
  if (path === '/market' && method === 'GET') {
    const category = url.searchParams.get('category') ?? '';
    const q = (url.searchParams.get('q') ?? '').trim().toLowerCase();
    const includeUnlisted = url.searchParams.get('include_unlisted') === 'true';
    const includeDisabled = url.searchParams.get('include_disabled') === 'true';
    let items = MARKET_LISTINGS.slice();
    if (!includeUnlisted) items = items.filter(x => x.state === 'listed' || (includeDisabled && x.disabled));
    if (!includeDisabled) items = items.filter(x => !x.disabled);
    if (category) items = items.filter(x => x.category === category);
    if (q) items = items.filter(x => x.name.toLowerCase().includes(q) || x.summary.toLowerCase().includes(q));
    return json(route, {
      items,
      total: items.length,
      limit: 20,
      offset: 0,
      categories: MARKET_CATEGORIES,
    });
  }
  if (path === '/market/indexes' && method === 'GET') {
    return json(route, {items: MARKET_INDEXES});
  }
  if (path === '/market/indexes/idx_team' && method === 'GET') {
    return json(route, {
      id: 'idx_team',
      url: MARKET_INDEXES[0].url,
      name: MARKET_INDEXES[0].name,
      updated_at: NOW - HOUR,
      items: [
        {
          id: 'ext_retro',
          version: 1,
          name: '复盘模板',
          icon: 'ClipboardCheck',
          color: 5,
          category: 'team',
          summary: '一键整理每周回顾',
          author: '外部团队',
          license: 'MIT',
          permissions: ['members'],
          hosts: [],
          users: 42,
          url: 'https://market.example.com/api/market/public/ext_retro',
        },
      ],
    });
  }
  if (path === '/market/reports' && method === 'GET') {
    const state = url.searchParams.get('state') ?? 'open';
    const items = MARKET_REPORTS.filter(r => r.state === state);
    return json(route, {items, total: items.length});
  }
  return null;
}

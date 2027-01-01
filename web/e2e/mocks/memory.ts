import type {Memory} from '../../src/protocol';
import {GROUP_CHAT} from './chats';
import {DAY, HOUR, json, NOW, type MockRequest} from './helpers';

const kept = (id: string, scope: Memory['scope'], place_id: string, text: string, more: Partial<Memory> = {}): Memory => ({id, scope, place_id, text, always: false, pending: false, deleted: false, by_kind: 'bot', by_id: 'b_dev', source: {}, created_at: NOW - DAY, updated_at: NOW - DAY, ...more});
const MEMORIES: Memory[] = [
  kept('mem_b1', 'bot', 'b_dev', '构建命令统一走 b.sh 排队执行', {always: true, by_kind: 'user', by_id: 'u_me', created_at: NOW - 5 * DAY}),
  kept('mem_b2', 'bot', 'b_dev', '发布脚本在 tools/release 里'),
  kept('mem_m1', 'member', 'c_group/b_dev', '首页改版由我负责，老周确认设计', {source: {chat_id: 'c_group', seq: 2}}),
  kept('mem_m2', 'member', 'c_group/b_dev', '登录页等接口完成后再改', {created_at: NOW - 2 * DAY}),
  kept('mem_pending', 'user', 'u_me', '修改代码前先给出方案', {pending: true, created_at: NOW - HOUR}),
  kept('mem_intro', 'intro', 'c_group', '测试环境每晚重置', {pending: true, by_id: 'b_api', source: {chat_id: 'c_group', seq: 2}, created_at: NOW - HOUR}),
];
/** What Claude Code remembered on the computer, and one import of it. */
const IMPORT = {id: 'imp_1', bot_id: 'b_dev', state: 'done', note: '', created_at: NOW - DAY, read: 34, saved: {user: 5, persona: 4, bot: 14}, skipped: [{text: '记账用旧的表格模板', why: 'outdated', back: false}, {text: '房租每月 5 号交', why: 'duplicate', back: false}, {text: '测试环境的登录密码', why: 'secret', back: false}]};
const REMEMBERED = {projects: [
  {id: '', name: '', directory: null, updated_at: NOW - DAY, count: 6, fresh: 6},
  {id: 'E--home', name: '家庭账本', directory: 'E:\\home\\家庭账本', updated_at: NOW - 3 * DAY, count: 28, fresh: 28},
  {id: 'E--old', name: '旧网站', directory: 'E:\\old\\旧网站', updated_at: NOW - 245 * DAY, count: 12, fresh: 12},
], last: null};

export function handleMemory({route, url, path, method}: MockRequest): Promise<void> | null {
  if (path === '/memories/overview') {
    return json(route, {
      places: [
        {scope: 'bot', place_id: 'b_dev', count: 2, pending: 0},
        {scope: 'member', place_id: 'c_group/b_dev', count: 2, pending: 0},
        {scope: 'user', place_id: 'u_me', count: 0, pending: 1},
        {scope: 'intro', place_id: 'c_group', count: 0, pending: 1},
      ],
      pending: MEMORIES.filter(m => m.pending),
    });
  }
  if (path === '/memories' && method === 'GET') {
    const scope = url.searchParams.get('scope');
    const place = url.searchParams.get('place');
    const find = (url.searchParams.get('find') ?? '').trim().toLowerCase();
    let items = MEMORIES.filter(m => !m.pending);
    if (scope) items = items.filter(m => m.scope === scope);
    if (place) items = items.filter(m => m.place_id === place);
    if (find) items = items.filter(m => m.text.toLowerCase().includes(find));
    return json(route, {items, more: false});
  }
  const memMatch = path.match(/^\/memories\/([^/]+)$/);
  if (memMatch && method === 'DELETE') return json(route, {});
  if (/^\/memories\/[^/]+\/confirm$/.test(path) && method === 'POST') return json(route, {});
  if (memMatch && method === 'GET') {
    const found = MEMORIES.find(m => m.id === memMatch[1]);
    return found ? json(route, found) : json(route, {code: 'not_found', message: '找不到'}, 404);
  }
  if (path === '/machines/m_studio/harnesses/claude/memories') return json(route, method === 'POST' ? {id: 'imp_1'} : REMEMBERED);
  if (path === '/memory-imports/imp_1') return json(route, IMPORT);
  if (path === '/memory-imports/imp_1/back') return json(route, {});
  if (path === '/chats/c_group/about') {
    return json(route, {
      goal: GROUP_CHAT.group?.goal ?? '',
      unfinished: 2,
    });
  }
  return null;
}

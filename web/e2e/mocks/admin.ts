import {DAY, HOUR, json, MIN, NOW, type MockRequest} from './helpers';

const PEOPLE = [{id: 'u_me', name: '林知夏', username: 'alice', avatar: null}, {id: 'u_bob', name: '周行远', username: 'bob', avatar: null}, {id: 'u_carol', name: '陈语', username: 'carol', avatar: null}];
const BOTS = [{id: 'b_home', name: '小管家', shape: 1, color: 4, owner_id: 'u_bob'}, {id: 'b_dev', name: '开发助手', shape: 0, color: 7, owner_id: 'u_bob'}];
const NAMED = {people: PEOPLE, bots: BOTS};
const run = (id: string, state: string, ago: number, more: object = {}) => ({id, chat_id: 'c_1', bot_id: 'b_dev', requested_by: 'u_bob', state, reason: null, model: 'sonnet', created_at: NOW - ago, ended_at: state === 'running' ? null : NOW - ago + 38_000, ...more});
const RUNS = [run('r_1', 'running', MIN), run('r_2', 'done', HOUR, {bot_id: 'b_home'}), run('r_3', 'failed', 2 * HOUR, {reason: 'not_signed_in'}), run('r_4', 'failed', 5 * HOUR, {reason: 'quota'})];
const user = (id: string, n: number, more: object) => ({...PEOPLE[n], role: 'user', enabled: true, readonly: false, created_at: NOW - (30 - n) * DAY, online: false, seen_at: NOW - n * 9 * HOUR, logins: 2, invited_by: '林知夏', bots: 2, machines: 1, chats: 11, messages: 402, runs: 88, files: 46 * 2 ** 20, database: 31 * 2 ** 20, id, ...more});
const USERS = [user('u_me', 0, {role: 'admin', online: true, invited_by: null, bots: 6, chats: 93, messages: 1840, runs: 612, files: 320 * 2 ** 20, database: 126 * 2 ** 20}), user('u_bob', 1, {}), user('u_carol', 2, {bots: 1, chats: 6, messages: 158, runs: 20, files: 0, database: 9 * 2 ** 20})];
const said = (seq: number, sender_kind: string, sender_id: string, text: string, ago: number) => ({id: `a${seq}`, seq, sender_kind, sender_id, parts: [{kind: 'text', text}], created_at: NOW - ago, recalled: false});
const SHOWN_RUN = {id: 'r_2', bot_id: 'b_home', session_id: 's', state: 'done', requested_by: 'u_bob', decider_id: 'u_bob', stop_requested: false, yields: false, created_at: NOW - HOUR, ended_at: NOW - HOUR + 38_000, permission: 'edits', model: 'sonnet', replies: [{message_id: 'a2', from_pos: 0}]};
const STEPS = [
  {run_id: 'r_2', pos: 0, body: {kind: 'step', title: '', tool: 'read', status: 'done', paths: ['12月.csv']}},
  {run_id: 'r_2', pos: 1, body: {kind: 'step', title: 'npm test login', tool: 'command', status: 'failed', paths: [], command: 'npm test login', output: '1 failed', more: true}},
  {run_id: 'r_2', pos: 2, body: {kind: 'text', text: '已整理成表格，共 46 笔。'}},
];
const RECORD = {requested_by: '周行远', decider: '周行远', role: '你是小管家。', inputs: ['把这个月的账单整理成表格'], machine: '老周的电脑', harness: 'Codex', place: {kind: 'directory', path: 'D:\\bills'}, branch: null, limits: {commands: true, range: null}, usage: {input: 12000, output: 800}, detail: null};
export const FEEDBACK = [
  {id: 'fb_1', user_id: 'u_bob', user: '周行远', kind: 'problem', text: '测试其实没有通过，Bot 却说通过了', state: 'open', reply: null, replied_at: null, pictures: 1, device: 'iPhone · Safari', version: 'DOuPn2vA', chat_id: 'c_1', run_id: 'r_2', message_id: 'a2', created_at: NOW - 30 * MIN},
  {id: 'fb_2', user_id: 'u_carol', user: '陈语', kind: 'idea', text: '希望支持夜间免打扰', state: 'open', reply: null, replied_at: null, pictures: 0, device: 'Windows · Chrome', version: 'DOuPn2vA', chat_id: null, run_id: null, message_id: null, created_at: NOW - DAY},
];
const PICTURE = '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="200"><rect width="320" height="200" fill="#bfe0f0"/><circle cx="200" cy="50" r="22" fill="#fff"/><path d="M0 140q90-60 170 0t150-20v80H0z" fill="#3b7286"/></svg>';

/** As the program that looks after a home server tells it; `null` as on every other server. */
export const HOME = {
  name: 'HOME-PC', version: '1.0.0', newer: null, checked: true, address: 'https://home.tail1234.ts.net', tailscale: {installed: true, signed_in: true}, page: null, autostart: true, awake: true,
  backup: {on: true, folder: 'D:\\繁星备份', last: NOW - 5 * HOUR, failed: null, list: [{name: 'fan-20261231T203000Z', at: NOW - 5 * HOUR, size: 48 * 2 ** 20}, {name: 'fan-20261230T203000Z', at: NOW - 29 * HOUR, size: 47 * 2 ** 20}]},
  busy: null, failed: null,
};
let speech: {base_url: string; model: string; key: boolean} | null = null;
export function handleAdmin({route, url, path, method}: MockRequest): Promise<void> | null {
  if (/^\/feedback\/[^/]+\/pictures\/\d+$/.test(path)) return route.fulfill({status: 200, contentType: 'image/svg+xml', body: PICTURE});
  if (/^\/feedback\/[^/]+\/pictures$/.test(path) && method === 'PUT') return json(route, {});
  if (path === '/site') return json(route, {address: null});
  if (path === '/server') return json(route, {people: 6, machines: {online: 5, all: 7}, lines: ['正在思考', '正在整理'], motion: 'hop', speech, gateways: [], runs: [], counts: {}});
  if (path === '/settings/speech') {
    const to = route.request().postDataJSON().service;
    speech = to && {base_url: to.base_url, model: to.model, key: true};
    return json(route, {unsure: null});
  }
  if (path === '/settings/motion') return json(route, {});
  if (path === '/feedback' && method === 'POST') return json(route, {id: 'fb_new'});
  if (path === '/feedback') return json(route, {items: [{...FEEDBACK[0], user: undefined}, {...FEEDBACK[1], id: 'fb_3', state: 'done', reply: '已加入计划，下个版本支持。', replied_at: NOW - HOUR}]});
  if (/^\/users\/[^/]+\/apis$/.test(path)) return json(route, {apis: []});
  if (!path.startsWith('/admin/')) return null;
  if (path === '/admin/server') return json(route, {kept: null});
  if (path === '/admin/overview') return json(route, {
    people: 6, active: 4, queued: 1, messages: 382, failed: 3, feedback: 2, machines: {online: 5, all: 7}, database: {size: 214 * 2 ** 20, open: 9, most: 100},
    at_once: {from: NOW - DAY, until: NOW, most: Array.from({length: 48}, (_, k) => Math.max(0, Math.round(3 + 3 * Math.sin((k - 14) / 8) + (k % 5 === 0 ? 1 : 0))))},
    failures: {...NAMED, items: RUNS.filter(r => r.state === 'failed')}, counts: {requests: {ok: 900, broken: 2}, answers: {50: 700, 100: 180, 500: 22}, messages: {100: 300, 1000: 4}},
    gateways: [{version: '1', started_at: Date.now() - 50 * HOUR, pages: 9, load: {host: 'server', cpu: 18, memory: [.9 * 2 ** 30, 2 * 2 ** 30], disk: [15 * 2 ** 30, 40 * 2 ** 30]}}],
  });
  if (path === '/admin/users') return json(route, {items: USERS, invites_open: true});
  if (/^\/admin\/users\/[^/]+\/chats$/.test(path)) return json(route, {...NAMED, items: [
    {id: 'c_1', kind: 'direct', title: '整理账单', parent_id: null, gone: false, other_id: 'b_home', count: 100, last_at: NOW - HOUR}, {id: 'c_1b', kind: 'direct', title: '年终总结', parent_id: 'c_1', gone: false, other_id: 'b_home', count: 28, last_at: NOW - DAY},
    {id: 'c_2', kind: 'direct', title: null, parent_id: null, gone: false, other_id: 'u_carol', count: 42, last_at: NOW - DAY}, {id: 'c_3', kind: 'group', title: '周末爬山', parent_id: null, gone: true, other_id: null, count: 18, last_at: NOW - 3 * DAY},
  ]});
  if (path.endsWith('/search') && method === 'POST') return json(route, {items: [{id: 'a1', chat_id: 'c_1', seq: 1, text: '把这个月的账单整理成表格', created_at: NOW - HOUR}], next: null});
  if (/^\/admin\/chats\/[^/]+\/messages$/.test(path)) return json(route, {...NAMED, id: 'c_1', kind: 'direct', title: '整理账单', more: true, runs: [SHOWN_RUN], messages: [
    said(1, 'user', 'u_bob', '把这个月的账单整理成表格', HOUR), {...said(2, 'bot', 'b_home', '已整理成表格，共 **46** 笔，合计 3,218 元。', HOUR - 40_000), parts: [{kind: 'text', text: '已整理成表格，共 **46** 笔，合计 3,218 元。'}, {kind: 'file', id: 'f_1', name: '12月账单.xlsx', mime: 'application/octet-stream', size: 48_000}]}, said(3, 'user', 'u_bob', '再按类别分一下', 20 * MIN),
  ]});
  if (path === '/admin/runs') { const state = url.searchParams.get('state'); return json(route, {...NAMED, more: false, items: RUNS.filter(r => !state || (state === 'failed' ? r.state === 'failed' : r.state === 'running'))}); }
  if (/^\/admin\/runs\/[^/]+\/steps\/\d+$/.test(path)) return json(route, {...STEPS[1].body, more: false, output: 'login.spec.ts: 1 failed'});
  if (/^\/admin\/runs\/[^/]+$/.test(path)) return json(route, {...NAMED, run: SHOWN_RUN, chat_id: 'c_1', parts: STEPS, record: RECORD});
  if (path === '/admin/feedback') return json(route, {items: url.searchParams.get('state') === 'done' ? [] : FEEDBACK});
  if (/^\/admin\/feedback\/[^/]+$/.test(path)) return json(route, method === 'PATCH' ? {} : {...FEEDBACK.find(f => path.endsWith(f.id)), message: {seq: 2, recalled: false, parts: [{kind: 'text', text: '测试全部通过，已经可以发布。'}]}});
  return null;
}

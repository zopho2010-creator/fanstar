import {DAY, json, NOW, type MockRequest} from './helpers';

export function handleMisc({route, path, method}: MockRequest): Promise<void> | null {
  const abMatch = path.match(/^\/abilities\/([^/]+)$/);
  if (abMatch && method === 'GET') {
    return json(route, {
      version: 1,
      versions: [{version: 1, created_at: NOW - 5 * DAY}],
      body: {
        files: [{path: 'SKILL.md', data: Buffer.from('# ui-review\n\n检查界面排版与对比度。\n').toString('base64')}],
      },
    });
  }
  if (path.match(/^\/apis\/[^/]+\/balance$/) && method === 'POST') {
    return json(route, {});
  }
  if (/^\/proposals\/[^/]+\/(accept|ignore)$/.test(path)) return json(route, {chat_id: null});
  if (path.startsWith('/usage')) {
    return json(route, {
      rows: [
        {api_id: 'api_oa', api: 'OpenAI 主站', mine: true, model: 'gpt-4o', user_id: 'u_me', bot_id: 'b_api', runs: 14, unknown: 0, input: 42800, output: 6400, cached: 12000},
      ],
      people: [{id: 'u_me', name: '林知夏'}],
    });
  }
  // A computer that shows a code. One of the same name was here before, and another one has been away for long.
  if (path === '/machines/client') return json(route, {windows: true});
  if (path === '/machines/m_studio' && method === 'PATCH') return json(route, {});
  if (path === '/machines/m_studio/ask' && method === 'POST') {
    if (route.request().postDataJSON().op !== 'library.scan') return json(route, {});
    const one = (kind: string, name: string, from: string[], more: object = {}) => ({id: `f_${name}`, kind, name, about: '', license: 'MIT', from, needs: [], wrong: null, ...more});
    return json(route, {items: [one('mcp', 'browser', ['Claude Code']), one('mcp', 'notes', ['Codex'], {needs: ['API_TOKEN']}), one('mcp', 'calendar', ['Codex'], {needs: ['CAL_KEY']}),
      one('skill', 'ui-review', ['Claude Code']), one('skill', 'web-review', ['Claude Code', 'Antigravity'], {license: ''}), one('skill', 'unslop', ['Codex']), one('skill', 'old-notes', ['Codex'], {wrong: 'SKILL.md 里没有写 name 或 description'})]});
  }
  if (path === '/bots/b_dev/inventory') {
    const item = (kind: string, name: string, source: string, state = 'ready') => ({kind, name, source, state});
    return json(route, {at: NOW, pack: {id: 'pk_dev', name: '前端开发'}, permission: 'ask', problems: [], inventory: {unread: [], commands: [], items: [item('skill', 'ui-review', 'pack'), item('mcp', 'notes', 'pack', 'missing'), item('skill', 'superpowers', 'machine'), item('mcp', 'fan', 'fan'), item('mcp', 'github', 'account', 'failed'), item('tool', 'shell', 'builtin')]}});
  }
  if (path === '/pairings/K7QF3MXA') return json(route, method === 'POST' ? {id: 'm_studio'} : {name: 'home', platform: 'windows', ip: '203.0.113.7'});
  if (path === '/bots' && method === 'POST') return json(route, {id: 'b_new', chat_id: 'c_new'});
  if (path === '/login/requests') return json(route, {code: 'K7QF3MXAK7QF3MXA', ticket: 't', minutes: 5});
  if (path === '/login/requests/K7QF3MXAK7QF3MXA') return json(route, method === 'POST' ? {} : {device: 'HOME', ip: '203.0.113.7'});
  if (path === '/login/ticket') return json(route, {waiting: true});
  if (path === '/machines/m_studio/harnesses/codex/sessions') {
    const old = (id: string, title: string | null, days: number, refused: string | null = null) => ({id, title, directory: 'E:\\projects\\fan', updated_at: new Date(NOW - days * DAY).toISOString(), refused});
    return json(route, {sessions: [old('s_1', '修复登录超时', 1), old('s_2', '整理接口文档', 3), old('s_3', '升级测试库', 5), old('s_4', '正在使用的会话', 0, '正在使用')]});
  }
  if (path.endsWith('/sessions/import')) return json(route, {id: 'x_1', chat_id: 'c_group_1'});
  return null;
}

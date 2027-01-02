import type {RunPart, Source, StepBody} from '@/protocol';

/** fan's own tools: what they change is told in the chat itself. */
export const OWN: Record<string, string> = {
  panel_list: '查看侧栏', panel_read: '读取侧栏内容', panel_write: '修改侧栏内容', panel_undo: '撤销改动', component_guide: '查看插件规范', component_get: '查看插件代码', component_preview: '准备预览',
  chat_read: '查看聊天记录', chat_search: '搜索其他聊天', file_list: '查看聊天里的文件', file_read: '读取文件内容', quota_read: '查看剩余额度', topic_create: '新建话题', memory_list: '查看记忆', memory_search: '搜索记忆', memory_save: '保存记忆', memory_delete: '删除记忆', ability_propose: '提议添加能力', file_send: '发送文件', folder_list: '查看目录', folder_read: '读取文件', folder_search: '查找文字', handover_propose: '提议转交', message_propose: '提议发送消息', group_propose: '提议创建群聊', bot_propose: '提议修改 Bot',
};
export const ownTool = (step: StepBody) => OWN[step.title.replace(/^fan:/, '')];
/** Whether a run did more than talk. This alone decides what a chat shows of it; there are no kinds of Bots. */
export const acts = (parts: RunPart[] | undefined) => Boolean(parts?.some(({body}) => body.kind === 'step' && !ownTool(body)));

/** Where an ability comes from. */
export const SOURCES: Array<[Source, string]> = [['pack', '能力包'], ['fan', '繁星'], ['account', '账户自带'], ['machine', '电脑自带'], ['builtin', '程序内置']];

export const fileName = (path: string) => path.split(/[\\/]/).findLast(Boolean) ?? path;
/** Going to a folder and setting things up says nothing about what a command does. */
const BEFORE = /^(?:\w+=(?:"[^"]*"|'[^']*'|[^\s;&"'])*(?:\s*(?:&&|;)\s*|\s*$)|(?:cd|pushd|export|source|\.|set)(?:\s+(?:"[^"]*"|'[^']*'|[^\s;&"'])+)+(?:\s*(?:&&|;)\s*|\s*$)|#.*$)/;
export function firstCommand(text: string): string {
  for (let line of text.split('\n')) {
    line = line.trim();
    for (let next = line.replace(BEFORE, ''); next !== line; next = line.replace(BEFORE, '')) line = next.trim();
    if (line) return line;
  }
  return text.trim();
}
/** Older steps say at their end that something is missing, and some programs put a fence around what they give out. */
const MISSING = /\n?……（后面的?省略了?）$/, FENCE = /^(`{3,})[\w-]*\n([\s\S]*?)\n?(?:\1)?\s*$/;
const clean = (text: string, short = false) => ({text: text.replace(MISSING, ''), short: short || MISSING.test(text)});
export function outputOf(step: StepBody) {
  const {text, short} = clean(step.output ?? '', step.cut?.includes('output')), inside = FENCE.exec(text)?.[2];
  return {text: (inside === undefined || /^`{3}/m.test(inside) ? text : inside).replace(/^\s*\n|\s+$/g, ''), short};
}
export const isCommand = (step: StepBody) => step.tool === 'execute' && !ownTool(step);
export const commandOf = (step: StepBody) => clean(step.command || step.title, step.cut?.includes('command'));
/** Something in the background. Some programs name it by what it is for, others by the whole command. */
export const taskOf = (name: string) => clean(name.trim().replace(/…$/, ''), name.trim().endsWith('…'));
export const taskName = (name: string) => { const said = firstCommand(taskOf(name).text) || '未命名的任务'; return said.length > 60 ? `${said.slice(0, 60).trimEnd()}…` : said; };
/** The last thing it said, for one line. */
export const lastLine = (step: StepBody) => outputOf(step).text.split('\n').at(-1) || undefined;
/** What a step did, in plain words; the kinds are those every Harness reports. */
export function stepText(step: StepBody): string {
  const file = step.paths.length ? (step.paths.length > 1 ? `${step.paths.length} 个文件` : fileName(step.paths[0])) : '';
  if (step.tool === 'background') return `后台任务已结束${step.title ? `：${taskName(step.title)}` : ''}`;
  if (step.source) return `用${SOURCES.find(([id]) => id === step.source?.source)?.[1]}的 ${step.source.name}`;
  switch (step.tool) {
    case 'read': return file ? `查看 ${file}` : step.title;
    case 'edit': return file ? `修改 ${file}` : step.title;
    case 'delete': return file ? `删除 ${file}` : step.title;
    case 'move': return file ? `移动 ${file}` : step.title;
    case 'execute': return ownTool(step) || step.about || firstCommand(step.title);
    default: return ownTool(step) || step.title || '执行操作';
  }
}
/** What it does right now, as far as one can say. */
export function doingOf(parts: RunPart[] | undefined): string | undefined {
  const step = parts?.findLast(p => (p.body.kind === 'step' || (p.body.kind === 'notice' && p.body.code === 'compacted')) && p.body.status === 'running')?.body;
  if (step?.kind === 'notice') return step.text;
  if (step?.kind !== 'step') return undefined;
  // What a program says of its command may be in any language, and only in ours it goes on from there.
  if (isCommand(step)) return !step.about ? `正在运行 ${firstCommand(step.title)}` : /^\p{Script=Han}/u.test(step.about) && !step.about.startsWith('正在') ? `正在${step.about}` : step.about;
  return `正在${stepText(step)}`;
}

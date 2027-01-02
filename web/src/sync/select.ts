import {useMemo} from 'react';
import type {Api, Bot, Ask, EventPart, Harness, Look, Machine, Message, Offer, Part, Proposal, RecordPart, Permission, Run, SharedMachine} from '@/protocol';
import {useShallow} from 'zustand/react/shallow';
import {acts, doingOf, fileName} from './deeds';
import {useStore, type Chat} from './store';

// What the pages show, worked out from the store. Every name, state and text of a list has its one place here.

export type S = ReturnType<typeof useStore.getState>;
type Names = Pick<S, 'people' | 'contacts' | 'bots' | 'chats'>;

/** A Bot as this chat shows it, one of mine, or one I only know from another chat. */
export const findBot = (s: Pick<S, 'bots' | 'chats'>, id: string, chat?: Chat) => chat?.bots[id] ?? s.bots[id] ?? Object.values(s.chats).find(c => c.bots[id])?.bots[id];
/** The name I see: my remark, else the name in this group, else what they are called. People and Bots alike. */
export const nameOf = (s: Names, id: string | null | undefined, chat?: Chat) =>
  (id && (s.contacts[id]?.remark || chat?.members[id]?.nickname || chat?.bots[id]?.name || s.people[id]?.name || findBot(s, id)?.name)) || '用户';
/** What everybody calls them: this goes into a text others read. My remark is for me alone. */
export const publicName = (s: Names, id: string, chat?: Chat) => chat?.members[id]?.nickname || chat?.bots[id]?.name || s.people[id]?.name || findBot(s, id)?.name || nameOf(s, id, chat);
export const otherOf = (chat: Chat, me: string | undefined) => Object.keys(chat.members).find(id => id !== me) ?? '';
export const inside = (chat: Chat) => Object.values(chat.members).filter(m => !m.left);
/** As they are shown: the owner, the Bot in charge, the others as they came. */
export const crewOf = (chat: Chat) => { const place = (m: {id: string}) => (m.id === chat.owner_id ? 0 : m.id === chat.group?.coordinator_id ? 1 : 2); return inside(chat).sort((a, b) => place(a) - place(b)); };
export const botsIn = (chat: Chat) => inside(chat).filter(m => m.kind === 'bot').map(m => chat.bots[m.id]).filter(Boolean);
/** It can be closed in, or asks before every file. Without either only its owner, and whom they let do as much, may use it in a group. */
export const keptIn = (harness: Harness | null | undefined) => Boolean(harness?.rooms || harness?.ranges !== false);
/** In this group it does nothing for me: the server says the same (`shut_to`). */
export const shutTo = (chat: Chat, id: string, me: string | undefined) => { const bot = chat.bots[id]; return Boolean(chat.kind === 'group' && bot?.computer && bot.harness && bot.owner_id !== me && !chat.slots[id]?.for_members && !keptIn(bot.harness)); };
/** The Bot of a private chat with one. */
export const botOf = (chat: Chat) => (chat.kind === 'direct' ? Object.values(chat.bots)[0] : undefined);
export const chatName = (s: S, chat: Chat) => (isTopic(s, chat) ? topicName(chat) : rowName(s, chat));
/** What a row of the list and everything that belongs to all topics is called: after the Bot, whichever topic opens. */
export const rowName = (s: S, chat: Chat) => (chat.kind === 'group' ? chat.title || '群聊' : chat.guest_until ? `${nameOf(s, botOf(chat)?.owner_id, chat)}的留言助手` : nameOf(s, otherOf(chat, s.me?.id), chat));
export const topicName = (chat: Chat) => chat.title || '新话题';
export const isFriend = (s: Pick<S, 'contacts'>, id: string) => s.contacts[id]?.state === 'friend';
export const directWith = (s: S, id: string) => Object.values(s.chats).find(c => c.kind === 'direct' && !c.parent_id && !c.guest_until && c.members[id]);
/** Where the plugins and the settings are: the chat a topic belongs to, else the chat itself. */
export const homeOf = (s: Pick<S, 'chats'>, chat: Chat) => s.chats[chat.parent_id ?? ''] ?? chat;
export const useHome = (chat: Chat) => useStore(s => homeOf(s, chat));
type Held = Pick<S, 'chats' | 'prefs' | 'drafts' | 'outbox'>;
/** Whether there is anything in it: said, on its way, or written and not sent yet. Until then a topic is nowhere but on the page that shows it. */
export const begun = (s: Pick<S, 'drafts' | 'outbox'>, chat: Chat) => Boolean(chat.last_seq || chat.title || s.drafts[chat.id] || s.outbox.some(o => o.chat === chat.id));
const kidsOf = (s: Held, home: Chat) => (home.kind === 'group' ? [] : Object.values(s.chats).filter(c => c.parent_id === home.id && s.prefs[c.id] && !s.prefs[c.id].gone && begun(s, c)));
/** What the row of a Bot shows and opens: a topic that waits for me, else one it works in, else the one in which something was said last. */
export const mainOf = (s: Held, home: Chat) => kidsOf(s, home).reduce((first, c) => (urgency(c) - urgency(first) || lastAt(c) - lastAt(first)) > 0 ? c : first, home);
const urgency = (chat: Chat) => Object.values(chat.runs).reduce((most, r) => Math.max(most, r.state === 'waiting' ? 2 : active(r) ? 1 : 0), 0);
/** Whether it goes by a name of its own; the first chat with a Bot does once there are others. */
export const isTopic = (s: Held, chat: Chat) => Boolean(chat.parent_id) || kidsOf(s, chat).length > 0;
/** The other topics with a Bot, the newest first; one that waits for its first words is on top. The first chat is left out while it is empty. */
export const topicsOf = (s: Held, id: string) => {
  const home = s.chats[id], main = home && mainOf(s, home);
  return home ? [...(lastAt(home) ? [home] : []), ...kidsOf(s, home)].filter(c => c !== main).sort((a, b) => (lastAt(b) || Infinity) - (lastAt(a) || Infinity) || (a.id < b.id ? 1 : -1)) : [];
};
/** What I did myself is not news to me, and what nobody sees is none at all. */
export const unreadOf = (s: Pick<S, 'prefs' | 'me'>, chat: Chat) => {
  const pref = s.prefs[chat.id];
  if (!pref) return 0;
  const from = Math.max(pref.read_seq, pref.hidden_before_seq), none = (m: Message) => aside(m) || (m.sender_kind === 'system' && m.parts.every(p => p.kind === 'event' && p.by === s.me?.id));
  return Math.max(0, chat.last_seq - from - chat.messages.filter(m => m.seq > from && none(m)).length);
};
export const calledIn = (s: Pick<S, 'prefs'>, chat: Chat) => { const pref = s.prefs[chat.id]; return Boolean(pref && pref.mention_seq > pref.read_seq); };

// ---- what Bots do

export const active = (run: Run) => run.state === 'starting' || run.state === 'running' || run.state === 'waiting';
export const runOf = (chat: Chat, bot: string) => Object.values(chat.runs).find(r => r.bot_id === bot && active(r));
export const lastRunOf = (chat: Chat, bot: string) => Object.values(chat.runs).filter(r => r.bot_id === bot).reduce<Run | undefined>((a, b) => (a && a.created_at > b.created_at ? a : b), undefined);
export const waitsIn = (chat: Chat, bot: string) => Object.values(chat.dues).filter(d => d.bot_id === bot && !d.run_id && !d.dropped);

export const PERMISSIONS: Record<Permission, [string, string]> = {
  read: ['只读', '仅查看文件，不修改、不运行命令'], ask: ['逐步确认', '修改文件和运行命令前需你确认'], edits: ['自动编辑', '自动修改文件，运行命令前需你确认'], full: ['完全访问', '修改文件和运行命令均无需确认'],
};
const WHY: Record<string, string> = {
  not_signed_in: '电脑上的账户未登录', directory_missing: '找不到工作目录', quota: '该账户额度已用完', machine_removed: '电脑已删除', harness_missing: '电脑上未安装所需程序',
  harness_failed: '电脑上的程序启动失败', harness_exited: '电脑上的程序意外退出', host_failed: '电脑程序运行出错', host_restarted: '电脑程序已重启，任务中断', files_failed: '附件传输到电脑失败',
  bad_key: '模型 API 密钥错误或已失效', rate_limited: '模型 API 请求过于频繁，请稍后重试', no_model: '模型 API 已不提供该模型', too_long: '内容过长，超出模型上限', api_unreachable: '无法连接模型 API',
  api_down: '模型 API 服务出错', api_broken: '模型 API 回复中断', api_refused: '模型 API 拒绝了请求', api_blocked: '模型 API 地址不可用', api_moved: '模型 API 地址已变更', gateway_restarted: '服务器已重启，任务中断', gateway_failed: '服务器出错',
  api_off: '模型 API 已停用', api_deleted: '模型 API 已删除', api_unfit: '该程序不支持此模型 API',
  no_room: '该程序暂不支持群成员使用，主人可在群内设置里打开“允许群成员操作电脑”', room_failed: '沙箱未能启动',
  not_shared: '好友已停止分享这台电脑', no_ranges: '该程序不能限制可访问的文件，需由电脑主人允许运行命令',
};
export const whyOf = (reason: string | null | undefined) => (reason && WHY[reason]) || '运行出错';

export type Mood = 'idle' | 'work' | 'wait' | 'done' | 'off';
/** How a Bot is, in this chat (or in all chats when none is given): its eyes and the words next to them. */
export function stateOf(s: S, bot: Look & {online?: boolean; machine_removed?: boolean; off?: string | null}, chat?: Chat): {mood: Mood; text: string; tone?: 'tint' | 'warn' | 'bad'} {
  const chats = chat ? [chat] : Object.values(s.chats).filter(c => c.bots[bot.id]), runs = chats.map(c => runOf(c, bot.id)).filter(r => r !== undefined);
  if (runs.some(r => r.state === 'waiting')) return {mood: 'wait', text: '待确认', tone: 'warn'};
  const machine = placeOf(s, bot.machine_id), online = machine ? machine.online : bot.online !== false;
  if (bot.archived) return {mood: 'off', text: '已归档'};
  const off = bot.off ?? chats[0]?.bots[bot.id]?.off;
  if (off === 'not_shared' || (machine && 'revoked' in machine && machine.revoked)) return {mood: 'off', text: '无法使用'};
  if (bot.machine_removed || (machine && 'removed' in machine && machine.removed)) return {mood: 'off', text: '电脑已删除'};
  if (!online) return {mood: 'off', text: '电脑离线'};
  if (off) return {mood: 'off', text: whyOf(off)};
  if (runs.length) return chats.some(c => runs.some(r => acts(c.parts[r.id]))) ? {mood: 'work', text: '工作中', tone: 'tint'} : {mood: 'work', text: '正在输入'};
  const last = chat && lastRunOf(chat, bot.id);
  if (last && (last.state === 'failed' || last.state === 'unknown') && !waitsIn(chat, bot.id).length) return {mood: 'idle', text: FAILED, tone: 'bad'};
  return {mood: 'idle', text: ''};
}

export const useBotState = (bot: Parameters<typeof stateOf>[1], chat?: Chat) => useStore(useShallow(s => stateOf(s, bot, chat)));

export interface Waiting { chat: Chat; run: Run; pos: number; ask: Ask }
/** Everything that stands still until I answer, oldest first. */
export function useWaiting(): Waiting[] {
  const chats = useStore(s => s.chats), me = useStore(s => s.me?.id);
  return useMemo(() => Object.values(chats).flatMap(chat => Object.values(chat.runs).filter(r => r.state === 'waiting' && r.decider_id === me)
    .flatMap(run => openAsks(chat, run))).sort((a, b) => a.run.created_at - b.run.created_at), [chats, me]);
}
export const openAsks = (chat: Chat, run: Run): Waiting[] =>
  (chat.parts[run.id] ?? []).flatMap(({pos, body}) => (body.kind === 'ask' && !body.closed && !body.answer ? [{chat, run, pos, ask: body}] : []));
/** What a Bot would add to what I have, until I say yes or no. */
export function useProposed() {
  const all = useStore(s => s.abilities);
  return useMemo(() => Object.values(all).filter(a => a.proposed_by && !a.removed), [all]);
}
/** What one run proposes and nobody has decided yet: work for another Bot, or something in my name. */
export const openOffers = (chat: Pick<Chat, 'proposals' | 'offers'>, run: string): Array<Offer | Proposal> => [...Object.values(chat.proposals), ...Object.values(chat.offers)].filter(p => p.run_id === run && p.state === 'open').sort((a, b) => (a.id < b.id ? -1 : 1));
export interface Offered { chat: Chat; run: Run; offer: Offer | Proposal }
/** Those that are for me to decide, oldest first. Once the talk with this Bot went on they only stand in the chat. */
export function useOffered(): Offered[] {
  const chats = useStore(s => s.chats), me = useStore(s => s.me?.id);
  return useMemo(() => Object.values(chats).filter(chat => Object.keys(chat.proposals).length || Object.keys(chat.offers).length).flatMap(chat => Object.keys(chat.slots).flatMap(bot => {
    const run = lastRunOf(chat, bot);
    return run && run.requested_by === me ? openOffers(chat, run.id).map(offer => ({chat, run, offer})) : [];
  })).sort((a, b) => a.run.created_at - b.run.created_at), [chats, me]);
}
/** How many things wait for me. */
export const useTodo = () => useWaiting().length + useOffered().length + useProposed().length + useStore(s => s.memory?.pending ?? 0);
/** What the Harness calls it, else a plain word. */
export const askTitle = (ask: Ask) => (ask.about === 'question' ? ask.title || '需要你回答' : ask.diffs.length ? `修改 ${ask.diffs.length > 1 ? `${ask.diffs.length} 个文件` : fileName(ask.diffs[0].path)}` : ask.tool === 'execute' && (!ask.title || ask.title === ask.detail) ? '运行一条命令' : ask.title || '需要你确认');
export {fileName};
export const folderOf = (path: string) => path.split(/[\\/]/).slice(0, -1).join('\\');

// ---- the list of chats

/** Only for programs: how the group stands, after the line that says who came. People see nothing of it, neither in the chat nor in the list. */
export const silent = (m: Pick<Message, 'parts'>) => m.parts.length > 0 && m.parts.every(p => p.kind === 'event' && p.event === 'brief');
/** The Harness did something with its own memory: the chat shows a line, but there is nothing new to read. */
const aside = (m: Message) => m.sender_kind === 'system' && (silent(m) || m.parts.every(p => p.kind === 'event' && p.event === 'compacted'));
export function eventText(s: S, part: EventPart, chat?: Chat) {
  const name = (id: string) => (id === s.me?.id ? '你' : nameOf(s, id, chat)), who = part.who.map(name).join('、');
  switch (part.event) {
    case 'friends': return '你们已经是好友了，可以开始聊天';
    case 'created': return who ? `${name(part.by)}创建了群聊，并邀请了${who}` : `${name(part.by)}创建了群聊`;
    case 'added': return `${name(part.by)}邀请${who}加入了群聊`;
    case 'removed': return `${name(part.by)}将${who}移出了群聊`;
    case 'left': return `${name(part.by)}退出了群聊`;
    case 'renamed': return `${name(part.by)}将群名称修改为“${part.text}”`;
    case 'placed': return `${name(part.by)}添加了“${part.text}”`;
    case 'note': case 'imported': return part.text;
    case 'branched': return `从“${part.text || nameOf(s, otherOf(chat!, s.me?.id), chat)}”的聊天分出，带上了之前的内容`;
    case 'compacted': { const how = shrunk(part); return `${part.by === s.me?.id ? '上下文已压缩' : '上下文已自动压缩'}${how ? `，${how}` : ''}`; }
    case 'compact_undone': return '已恢复压缩前的上下文';
    case 'not_shared': return `${name(part.by)}推送到共享仓库失败：${part.text}`;
    case 'brief': return '';
  }
}
/** Marks of Markdown would only be noise in one line. */
const plain = (text: string) => text.replace(/```\w*|\\[[\]()]|[*_`#>|]+|\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/\s+/g, ' ').trim();
export function partText(s: S, part: Part, chat?: Chat): string {
  switch (part.kind) {
    case 'text': return plain(part.text);
    case 'file': return part.seconds ? `[语音 ${part.seconds} 秒]${part.text ? ` ${part.text}` : ''}` : part.mime.startsWith('image/') ? '[图片]' : `[文件] ${part.name}`;
    case 'card': return `[${part.type === 'bot' ? 'Bot' : part.type === 'task' ? '任务' : part.type === 'handover' ? '交接' : part.type === 'machine' ? '电脑' : '插件'}] ${part.name}`;
    case 'event': return eventText(s, part, chat);
    case 'record': return part.title;
    case 'letter': return `${s.contacts[part.user_id]?.remark || part.name}的留言`;
    case 'ended': return part.state === 'stopped' ? '已停止' : whyOf(part.reason);
  }
}
/** What was passed on together, one line for each: 老周：登录页在手机上折成两行 */
export const recordLines = (s: S, record: RecordPart) => record.items.map(item => `${item.from.name}：${partsText(s, item.parts)}`);
export const partsText = (s: S, parts: Part[], chat?: Chat) => parts.map(p => partText(s, p, chat)).filter(Boolean).join(' ');

/** Without the marks of Markdown, for one line of an answer. */
export const unmarked = (text: string) => text.replace(/\*\*|`+|^\s*(#+|>|[-*]) /gm, '');
/** Only that it cannot answer now; the reason is there for whoever asks. */
export const FAILED = '暂时无法回复';
/** What the list says of an answer without words: the same as the chat does. */
function wordless(chat: Chat, id: string) {
  const run = Object.values(chat.runs).find(r => r.replies?.some(x => x.message_id === id)), told = run && chat.parts[run.id]?.findLast(p => p.body.kind === 'notice' && p.body.code !== 'compacted')?.body;
  return told?.kind === 'notice' ? told.text : run?.state === 'stopped' ? '已停止' : run && run.state !== 'done' ? FAILED : '已完成，无回复内容';
}
export type Mark = 'work' | 'wait' | 'done' | 'bad';
/** How things stand in a chat, for its face in the list. Finished work is marked until it was seen (`seen`: it is open). */
export function markOf(s: S, chat: Chat, seen?: boolean): Mark | undefined {
  const bots = Object.values(chat.bots), states = bots.map(b => stateOf(s, b, chat)), has = (mood: Mood) => states.some(b => b.mood === mood);
  if (has('wait') || has('work')) return has('wait') ? 'wait' : 'work';
  const bot = botOf(chat), run = bot && lastRunOf(chat, bot.id);
  if (!run) return undefined;
  if (states[0].tone === 'bad') return 'bad';
  return run.state === 'done' && !seen && unreadOf(s, chat) > 0 && acts(chat.parts[run.id]) ? 'done' : undefined;
}
/** Since when a Bot works there, if one does. */
export const workingSince = (chat: Chat) => Object.values(chat.runs).filter(r => active(r) && r.state !== 'waiting').reduce((first, r) => Math.min(first, r.created_at), Infinity);
/** The second line of a chat: a Bot that waits or works comes before the last message. */
export function previewOf(s: S, chat: Chat): {text: string; tone?: 'tint' | 'warn' | 'bad'} {
  const runs = Object.values(chat.runs).filter(active), group = chat.kind === 'group';
  const waiting = runs.find(r => r.state === 'waiting');
  if (waiting) {
    const ask = openAsks(chat, waiting)[0];
    return {text: `${waiting.decider_id === s.me?.id ? '待确认' : `等${nameOf(s, waiting.decider_id)}确认`}${ask ? `：${askTitle(ask.ask)}` : ''}`, tone: 'warn'};
  }
  if (runs.length) {
    // The same words as in the chat itself. Of several those that get on count, and if any of them works, that.
    const all = [...new Set(runs.map(r => r.bot_id))].flatMap(id => (chat.bots[id] ? [{id, ...stateOf(s, chat.bots[id], chat)}] : []));
    if (all.length) {
      const on = all.filter(b => b.mood === 'work'), those = on.length ? on : all;
      const doing = on.length === 1 && on[0].tone === 'tint' ? doingOf(chat.parts[runOf(chat, on[0].id)!.id]) : undefined, text = doing ?? those.find(b => b.tone === 'tint')?.text ?? those[0].text, who = those.map(b => nameOf(s, b.id, chat));
      return {text: `${group ? who.length > 2 ? `${who.slice(0, 2).join('、')}等 ${who.length} 个 Bot ` : `${who.join('、')} ` : ''}${text}`, ...(on.length ? {tone: 'tint' as const} : {})};
    }
  }
  if (markOf(s, chat) === 'bad') return {text: FAILED, tone: 'bad'};
  const last = chat.messages.findLast(m => !aside(m));
  if (!last) return {text: ''};
  const who = last.sender_id === s.me?.id ? '你' : nameOf(s, last.sender_id, chat);
  if (last.recalled) return {text: `${who}撤回了一条消息`};
  const ended = last.parts.find(p => p.kind === 'ended');
  const text = ended?.kind === 'ended' && last.parts.length === 1 && ended.state !== 'stopped' ? FAILED : unmarked(partsText(s, last.parts, chat)) || (last.sender_kind === 'bot' ? wordless(chat, last.id) : '');
  return {text: group && last.sender_kind !== 'system' && last.sender_id !== s.me?.id ? `${who}：${text}` : text};
}

export const lastAt = (chat: Chat) => (chat.messages.findLast(m => !aside(m)) ?? chat.messages.at(-1))?.created_at ?? 0;
/** A Bot just made has said nothing yet, but it is what one wants to talk to now. */
const freshness = (s: Pick<S, 'bots'>, chat: Chat, last?: Map<string, number>) => Math.max(lastAt(chat), last?.get(chat.id) ?? 0) || s.bots[botOf(chat)?.id ?? '']?.created_at || 0;
/** Pinned ones keep the places they were dragged to; one just pinned has none yet and comes first. */
const inOrder = (s: Pick<S, 'prefs' | 'bots'>, chats: Chat[], last: Map<string, number>) => chats.sort((a, b) => {
  const x = s.prefs[a.id], y = s.prefs[b.id];
  return Number(y.pinned) - Number(x.pinned) || (x.pinned ? (x.sort ?? 0) - (y.sort ?? 0) : 0) || freshness(s, b, last) - freshness(s, a, last);
});

/** With a Bot I archived: it is found under the Bot in the contacts. */
const putAway = (s: Pick<S, 'bots'>, chat: Chat) => Boolean(s.bots[botOf(chat)?.id ?? '']?.archived);
/** The chats of the list, pinned ones first, then by the newest message. One I deleted stays away until something new is said. */
export function useChatList(): Chat[] {
  const chats = useStore(s => s.chats), prefs = useStore(s => s.prefs), bots = useStore(s => s.bots);
  return useMemo(() => {
    // Something new in a topic brings its Bot up.
    const all = Object.values(chats), last = new Map<string, number>();
    for (const c of all) if (c.parent_id && !prefs[c.id]?.gone) last.set(c.parent_id, Math.max(last.get(c.parent_id) ?? 0, lastAt(c)));
    return inOrder({prefs, bots}, all.filter(c => !c.parent_id && !c.guest_until && prefs[c.id] && !prefs[c.id].gone && !putAway({bots}, c) && (c.messages.length || botOf(c))), last);
  }, [chats, prefs, bots]);
}
export function useUnread(except?: string): number {
  return useStore(s => Object.values(s.chats).reduce((n, c) => (c.id === except || c.guest_until || ((s.prefs[c.id]?.muted || s.prefs[c.parent_id ?? '']?.muted) && !calledIn(s, c)) || putAway(s, c) ? n : n + unreadOf(s, c)), 0));
}
export const mine = (s: S, message: Message) => message.sender_id === s.me?.id;

// ---- the address book

const chosenModel = (model?: string | null) => (model && model !== 'default' ? model : null);
const validSize = (size?: number | null) => (typeof size === 'number' && size > 0 ? size : undefined);

/** Latest context usage for this Bot's current session, preferring live run usage over the lagging slot snapshot. */
export function latestContext(chat: Chat, id: string): {used?: number; size?: number | null; model?: string | null} | null {
  const slot = chat.slots[id];
  const sessionId = slot?.session_id;
  let latest: Run | undefined;
  if (sessionId) {
    for (const r of Object.values(chat.runs)) {
      if (r.bot_id === id && r.session_id === sessionId && typeof r.usage?.used === 'number') {
        if (!latest || r.id > latest.id) latest = r;
      }
    }
  }
  if (latest && typeof latest.usage?.used === 'number') {
    return {
      used: latest.usage.used,
      size: validSize(latest.usage.size) ?? validSize(slot?.context?.size) ?? null,
      model: latest.model ?? slot?.context?.model ?? null,
    };
  }
  return slot?.context ?? null;
}

/** How much a model can hold, as a program last said it in one of my chats; the list of a model API may say it too. */
export function sizeOf(s: S, harness: string | null | undefined, model: string | null, api?: string | null): number | undefined {
  const wanted = chosenModel(model);
  if (!wanted) return undefined;
  for (const c of Object.values(s.chats)) {
    for (const slot of Object.values(c.slots)) {
      if (c.bots[slot.bot_id]?.harness?.id !== harness) continue;
      const ctx = latestContext(c, slot.bot_id);
      const size = validSize(ctx?.size);
      if (size && chosenModel(ctx?.model) === wanted) return size;
    }
    for (const r of Object.values(c.runs)) {
      if (c.bots[r.bot_id]?.harness?.id !== harness) continue;
      const size = validSize(r.usage?.size);
      if (size && chosenModel(r.model) === wanted) return size;
    }
  }
  return s.apis[api ?? '']?.models.find(m => m.id === wanted)?.context;
}
/** The same for the model used next in this chat. */
export function sizeIn(s: S, chat: Chat, id: string): number | undefined {
  const model = chosenModel(settingsOf(chat, id).model), told = latestContext(chat, id);
  const toldModel = chosenModel(told?.model), toldSize = validSize(told?.size);
  return toldSize && (!toldModel || !model || toldModel === model) ? toldSize : sizeOf(s, chat.bots[id]?.harness?.id, model, s.bots[id]?.api_id);
}
/** How full the context is, as far as the program says; `part` in percent. */
export function contextOf(s: S, chat: Chat, id: string) {
  const used = latestContext(chat, id)?.used;
  if (typeof used !== 'number') return null;
  const size = sizeIn(s, chat, id);
  return {used, part: size ? Math.min(100, Math.round(used / size * 100)) : null, text: size ? `${tokensText(used)} / ${tokensText(size)}` : `已用 ${tokensText(used)}`};
}
export function useContext(chat: Chat, id: string) {
  return useStore(useShallow(s => contextOf(s, chat, id)));
}
export const tokensText = (n: number) => `${Math.round(n / 1000)}K`;
/** 203K → 38K, where both are known. */
export const shrunk = ({before, after}: {before?: number; after?: number}) => (before && after ? `${tokensText(before)} → ${tokensText(after)}` : '');
/** 860 , 1.9 万 */
export const countText = (n: number) => (n < 10_000 ? `${n} ` : `${Math.round(n / 1000) / 10} 万`);
/** The plugins of a chat. What Bots do is nothing to see where there is none. */
export const placedIn = (chat: Chat) => Object.values(chat.placements).filter(p => !p.removed_at && (p.component_id !== 'c_status' || botsIn(chat).length > 0)).sort((a, b) => a.sort - b.sort || (a.id < b.id ? -1 : 1));

const byName = <T extends {name: string}>(list: T[]) => list.sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'));
export function useFriends() {
  const people = useStore(s => s.people), contacts = useStore(s => s.contacts);
  return useMemo(() => byName(Object.values(contacts).filter(c => c.state === 'friend' && c.kind === 'user' && people[c.id])
    .map(c => ({...people[c.id], name: c.remark || people[c.id].name}))), [people, contacts]);
}
export function useMyBots(archived = false) {
  const bots = useStore(s => s.bots);
  return useMemo(() => byName(Object.values(bots).filter(b => !b.deleted && b.archived === archived)), [bots, archived]);
}
export function useMyMachines() {
  const machines = useStore(s => s.machines);
  return useMemo(() => Object.values(machines).filter(m => !m.removed), [machines]);
}
/** Computers of friends I may have Bots on. */
export function useSharedMachines() {
  const shared = useStore(s => s.shared);
  return useMemo(() => byName(Object.values(shared).filter(m => !m.revoked)), [shared]);
}
/** Where a Bot runs: a computer of mine, or one of a friend, also after it was taken back. */
export const placeOf = (s: Pick<S, 'machines' | 'shared'>, id: string | null | undefined): Machine | SharedMachine | undefined => (id ? s.machines[id] ?? s.shared[id] : undefined);
/** The friend's computer a Bot of mine may no longer use. */
export const lostPlace = (s: Pick<S, 'shared'>, bot: Bot | undefined) => { const at = bot?.lent ? s.shared[bot.machine_id ?? ''] : undefined; return at?.revoked ? at : undefined; };
/** Whom a computer of mine is shared with. */
export const sharesOf = (s: Pick<S, 'given'>, machine: string) => Object.values(s.given).filter(x => x.machine_id === machine && !x.revoked);
export function useApis() {
  const apis = useStore(s => s.apis);
  return useMemo(() => Object.values(apis).filter(a => !a.removed), [apis]);
}
/** The models of an API that may be used. */
export const modelsOf = (api: Api) => api.models.filter(m => !api.chosen || api.chosen.includes(m.id));
export const pendingRequests = (s: S) => Object.values(s.requests).filter(r => r.state === 'pending').length;

// ---- which model and permission hold for a Bot in one chat

/** Chosen here, else the Bot's own; a Bot without any uses what its program has set. */
export function settingsOf(chat: Chat, id: string) {
  const bot = chat.bots[id], slot = chat.slots[id], harness = bot?.harness;
  const model = slot?.model ?? bot?.model ?? harness?.model ?? null;
  const effort = slot?.effort ?? bot?.effort ?? harness?.effort ?? null;
  const permission = slot?.permission ?? bot?.permission ?? 'ask';
  return {model, effort, permission, modelText: modelName(harness, model, effort)};
}
/** The program went over to another model by itself in the last answer of this conversation, when the chosen one declined for example. */
export function swappedOf(chat: Chat, id: string): string {
  const run = lastRunOf(chat, id), slot = chat.slots[id];
  if (!run?.ran_on || run.session_id !== slot?.session_id || run.ran_on === settingsOf(chat, id).model) return '';
  const name = modelName(chat.bots[id]?.harness, run.ran_on, null);
  return active(run) ? `本次已自动改用 ${name}` : `上次回复自动改用了 ${name}`;
}
/** The model API my Bot runs on: one of fan, or one its program was given on the computer, as far as that says so. */
export function apiNameOf(s: Pick<S, 'bots' | 'machines' | 'apis'>, chat: Chat, id: string): string {
  const bot = s.bots[id];
  if (bot?.api_id) return s.apis[bot.api_id]?.name ?? '';
  const harness = s.machines[bot?.machine_id ?? '']?.harnesses.find(h => h.id === bot?.harness), model = chosenModel(settingsOf(chat, id).model) ?? harness?.model;
  return harness?.models.find(m => m.id === model)?.group ?? '';
}
const EFFORTS: Record<string, string> = {default: '默认', off: '关闭', none: '关闭', minimal: '最低', low: '低', medium: '中', high: '高', xhigh: '极高', max: '最高'};
export const effortName = (effort: {id: string; name?: string}) => EFFORTS[effort.id] ?? effort.name ?? effort.id;
export const modelName = (harness: Pick<Harness, 'models' | 'efforts'> | null | undefined, model: string | null, effort: string | null) =>
  [model && model !== 'default' ? harness?.models.find(m => m.id === model)?.name ?? model : '默认模型', effort && effort !== 'default' && harness?.efforts.length ? effortName(harness.efforts.find(e => e.id === effort) ?? {id: effort}) : ''].filter(Boolean).join('，');

// ---- what I may do in a chat

/** Why nothing can be said here any more. */
export function closedOf(s: S, chat: Chat): string {
  const other = otherOf(chat, s.me?.id), bot = botOf(chat);
  if (chat.kind === 'group') return chat.members[s.me?.id ?? '']?.left !== false ? '你已不在该群' : '';
  if (bot) {
    if (s.bots[bot.id]?.deleted) return '该 Bot 已删除';
    if (bot.archived) return '该 Bot 已归档';
    if (lostPlace(s, s.bots[bot.id])) return '选一个新的地方继续用';
    if (chat.guest_until && chat.guest_until <= Date.now()) return '对话已结束';
    if (bot.owner_id !== s.me?.id && !chat.guest_until) return `${nameOf(s, bot.owner_id)}的 Bot 不能在这里使用`;
    return '';
  }
  return isFriend(s, other) ? '' : '你们还不是好友';
}

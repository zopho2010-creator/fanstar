import {useState} from 'react';
import {useLocation, useNavigate, type NavigateFunction} from 'react-router-dom';
import {useShallow} from 'zustand/react/shallow';
import {Bell, BellOff, CheckCheck, ChevronDown, ChevronUp, Pencil, Trash2} from 'lucide-react';
import {api} from '@/api';
import {when} from '@/lib/time';
import {cn} from '@/lib/utils';
import {active, botOf, closedOf, directWith, homeOf, lastAt, mainOf, stateOf, topicName, topicsOf, unreadOf} from '@/sync/select';
import {renameTopic} from '@/pages/names';
import {useStore, type Chat} from '@/sync/store';
import {Row} from '@/ui/parts';
import {ask, attempt, HoldMenu, type Item} from '@/ui/popups';
import {setPrefs} from './prefs';
import {workActions} from './work';

// Several topics with one Bot: chats of their own, listed below the one they belong to.

/** Begin one, empty or with what was said up to a message, and go there once it has arrived. */
export async function openTopic(chat: Chat, go: (to: string) => void, message_id?: string) {
  await attempt(api<{id: string}>('POST', `/chats/${chat.id}/topics`, {message_id}).then(({id}) => goThere(id, go)));
}
/** From the row of a Bot in the list, if it is one to begin a topic with: not a group, not a person or somebody's 留言助手, and not closed. */
export function topicOf(chat: Chat, go: NavigateFunction) {
  const s = useStore.getState(), main = mainOf(s, chat);
  if (!s.bots[botOf(chat)?.id ?? ''] || chat.guest_until || closedOf(s, main)) return undefined;
  // The first of two taps has opened the chat; one goes back from the new topic to the list, not to it.
  return () => void openTopic(main, to => go(to, {replace: location.pathname.startsWith(`/chat/${main.id}`)}));
}
/** Go to a chat that was just made, once it has arrived. */
export async function goThere(id: string, go: (to: string) => void) { await there(id); go(`/chat/${id}`); }
/** To the private chat with a Bot or a person, begun if there is none yet. */
export async function openDirect(id: string, bot: boolean, go: (to: string) => void) {
  const s = useStore.getState(), known = directWith(s, id);
  if (known) go(`/chat/${mainOf(s, known).id}`); else await attempt(api<{id: string}>('POST', '/chats', bot ? {bot_id: id} : {user_id: id}).then(r => goThere(r.id, go)));
}
const there = (id: string) => new Promise<void>(done => {
  if (useStore.getState().chats[id]) { done(); return; }
  const end = () => { clearTimeout(timer); stop(); done(); }, timer = setTimeout(() => end(), 5000), stop = useStore.subscribe(s => { if (s.chats[id]) end(); });
});

export function topicActions(chat: Chat, go: NavigateFunction): Item[] {
  const s = useStore.getState(), muted = s.prefs[chat.id]?.muted, unread = unreadOf(s, chat) > 0;
  const home = homeOf(s, chat), first = home === chat;   // the first chat holds what all share: it is muted with the row of the Bot
  return [
    {icon: Pencil, label: '重命名', on: () => renameTopic(chat)},
    !first && {icon: muted ? Bell : BellOff, label: muted ? '取消免打扰' : '免打扰', on: () => void setPrefs(chat, {muted: !muted})},
    unread && {icon: CheckCheck, label: '标为已读', on: () => void setPrefs(chat, {read_seq: chat.last_seq})},
    ...workActions(chat, go),
    '-', {icon: Trash2, label: '删除话题', danger: true, on: () => void remove(chat, go)},
  ];
}
async function remove(chat: Chat, go: NavigateFunction) {
  if (!await ask({title: `删除“${topicName(chat)}”？`, body: '话题的聊天记录将被删除，进行中的工作会停止，无法恢复。', yes: '删除'})) return;
  const open = location.pathname.startsWith(`/chat/${chat.id}`);
  if (!await attempt(api('DELETE', `/chats/${chat.id}`), '已删除') || !open) return;
  const s = useStore.getState(), home = homeOf(s, chat), next = [mainOf(s, home), ...topicsOf(s, home.id)].find(t => t.id !== chat.id) ?? home;
  go(`/chat/${next.id}`, {replace: true});
}

/** Which Bots have their topics unfolded, on this device; folded away is the usual. */
const UNFOLDED = 'fan-topics-unfolded';
/** So many topics are listed at first. */
export const MOST = 5;
const read = (): string[] => { try { return JSON.parse(localStorage.getItem(UNFOLDED) || '[]'); } catch { return []; } };
export function useFolded(id: string) {
  const [folded, setFolded] = useState(() => !read().includes(id));
  const turn = () => { const rest = read().filter(x => x !== id); localStorage.setItem(UNFOLDED, JSON.stringify(folded ? [...rest, id] : rest)); setFolded(!folded); };
  return [folded, turn] as const;
}
/** Up and down only: an arrow to the right leads to a page of its own. */
export function Fold({folded, turn}: {folded: boolean; turn: () => void}) {
  const Icon = folded ? ChevronDown : ChevronUp;
  return <button type="button" className="fold tap" aria-label={folded ? '展开话题' : '收起话题'} aria-expanded={!folded} onPointerDown={e => e.stopPropagation()} onClick={turn}><Icon className="i" /></button>;
}

/** Unfolded, the topic the row tells about is listed too while a Bot is at it, so that one sees which it is. */
export const listed = (chat: Chat, folded: boolean) => !folded && Object.values(chat.runs).some(active);
/** The newest ones, and those one should not miss; the rest on demand. Folded away, only those one should not miss: the open one, those at work and those with something new. */
export function Topics({home, folded}: {home: Chat; folded: boolean}) {
  const s = useStore(), {pathname} = useLocation(), [all, setAll] = useState(false), main = mainOf(s, home), topics = [...(listed(main, folded) ? [main] : []), ...topicsOf(s, home.id)];
  const shown = all && !folded ? topics : topics.filter((t, k) => (!folded && k < MOST) || pathname.startsWith(`/chat/${t.id}`) || Object.values(t.runs).some(active) || (!s.prefs[t.id].muted && unreadOf(s, t) > 0));
  return folded && !shown.length ? null : (
    <div className="kids">
      {shown.map(t => <Topic key={t.id} chat={t} />)}
      {!folded && topics.length > MOST ? <Row t={<span className="dim">{all ? '收起' : '全部话题'}</span>} label={all ? '收起' : '全部话题'} right={all ? '' : <span className="dim small">{topics.length}</span>} onClick={() => setAll(!all)} /> : null}
    </div>
  );
}
export function Topic({chat, dated}: {chat: Chat; dated?: boolean}) {
  const go = useNavigate(), {pathname} = useLocation(), name = topicName(chat), open = pathname.startsWith(`/chat/${chat.id}`);
  const unread = useStore(s => unreadOf(s, chat) > 0), muted = useStore(s => s.prefs[chat.id]?.muted || s.prefs[homeOf(s, chat).id]?.muted), draft = useStore(s => Boolean(s.drafts[chat.id]?.text)), bot = botOf(chat), busy = Object.values(chat.runs).some(active), state = useStore(useShallow(s => (bot && busy ? stateOf(s, bot, chat) : null)));
  const note = state ? <span className={`small ${state.tone === 'warn' ? 'warn' : 'dim'}`}>{state.text}</span>
    : unread && !open ? <i className={cn('dot', muted && 'soft')} role="img" aria-label="未读" /> : draft && !open ? <span className="small bad">草稿</span> : null;
  return <HoldMenu items={() => topicActions(chat, go)} className="block"><Row s={dated} to={`/chat/${chat.id}`} on={open} label={name} t={name} right={dated ? <>{note}{lastAt(chat) ? when(lastAt(chat)) : ''}</> : note} /></HoldMenu>;
}

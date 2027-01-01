import {memo, useEffect, useRef, useState, type MouseEvent, type PointerEvent, type ReactNode} from 'react';
import {closestCenter, DndContext, MouseSensor, TouchSensor, useSensor, useSensors, type DragEndEvent} from '@dnd-kit/core';
import {arrayMove, SortableContext, useSortable, verticalListSortingStrategy} from '@dnd-kit/sortable';
import {CSS} from '@dnd-kit/utilities';
import {useLocation, useNavigate, type NavigateFunction} from 'react-router-dom';
import {Archive, Bell, BellOff, Bot, CheckCheck, Hand, Link as LinkIcon, MessageSquarePlus, MessagesSquare, Pin, PinOff, Plus, ScanLine, Trash2, UserPlus, type LucideIcon} from 'lucide-react';
import {api} from '@/api';
import {archiveBot} from '@/pages/archiveBot';
import {newBot} from '@/pages/BotForm';
import {newGroup} from '@/pages/NewGroup';
import {openSearch, SearchBox} from '@/pages/Search';
import {AddHere} from '@/pages/here';
import {inviteFriend} from '@/pages/invite';
import {Guide, useGuide} from '@/pages/start/Checklist';
import {canScan, touch} from '@/device';
import {useKeepScroll} from '@/lib/keepScroll';
import {when} from '@/lib/time';
import {Fold, listed, topicActions, topicOf, Topics, useFolded} from '@/chat/topics';
import {lasting} from '@/chat/steps';
import {useNow} from '@/chat/waiting';
import {workActions} from '@/chat/work';
import {begun, botOf, calledIn, isTopic, lastAt, mainOf, markOf, previewOf, rowName, topicName, topicsOf, unreadOf, useChatList, useTodo, workingSince} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {setPrefs} from '@/chat/prefs';
import {BotFace, ListFace} from '@/ui/Face';
import {Badge, Card, Ic, Row, Sq} from '@/ui/parts';
import {ask, attempt, HoldMenu, Menu, type Item} from '@/ui/popups';
import {twice} from '@/ui/twice';

export function ChatList() {
  const go = useNavigate(), box = useKeepScroll('chats'), list = useChatList(), todo = useTodo(), guided = useGuide();
  const [moved, setMoved] = useState<Chat[] | null>(null), shown = moved ?? list;   // stays where it was dropped until the gateway has it
  const sensors = useSensors(useSensor(MouseSensor, {activationConstraint: {distance: 8}}), useSensor(TouchSensor, {activationConstraint: {delay: 300, tolerance: 8}}));
  useEffect(() => setMoved(null), [list]);
  const drop = ({active, over}: DragEndEvent) => {
    const from = list.findIndex(c => c.id === active.id), to = list.findIndex(c => c.id === over?.id);
    if (to < 0 || from === to) return;
    const next = arrayMove(list, from, to), chat = list[from], prefs = useStore.getState().prefs, pinned = list.filter(c => prefs[c.id].pinned).length, was = prefs[chat.id].pinned;
    // Dropped among the pinned ones it is pinned there, dragged out of them it no longer is. The others are in order of time.
    const inside = to < pinned + (was ? 0 : 1);
    if (!was && !inside) return;
    setMoved(next);
    void attempt(inside ? api('PUT', '/chats/pinned', {ids: next.slice(0, pinned + (was ? 0 : 1)).map(c => c.id)}) : api('PATCH', `/chats/${chat.id}`, {pinned: false})).then(ok => { if (!ok) setMoved(null); });
  };
  return (
    <>
      <header className="top">
        <h1 className="big">聊天</h1>
        <Menu trigger={<Ic icon={Plus} label="新建" />} items={() => [
          canScan() && {icon: ScanLine, label: '扫一扫', on: () => go('/scan')}, {icon: UserPlus, label: '添加好友', on: () => go('/contacts/add')}, {icon: MessagesSquare, label: '创建群聊', on: () => newGroup(go)}, {icon: Bot, label: '新建 Bot', on: () => newBot(go)},
        ]} />
      </header>
      <div className="list scrolls" ref={box}>
        {list.length ? <div className="px-1 pt-0.5 pb-2"><SearchBox onClick={() => openSearch()} /></div> : null}
        <AddHere />
        {guided ? <Guide /> : null}
        {todo ? (
          <Row to="/waiting" chev t="待处理" sub={`${todo} 项`}
            lead={<span className="grid size-11 place-items-center rounded-full" style={{background: 'var(--warn-soft)', color: 'var(--warn)'}}><Hand className="i" /></span>} />
        ) : null}
        <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={drop}>
          <SortableContext items={shown.map(c => c.id)} strategy={verticalListSortingStrategy}>{shown.map(chat => <Place key={chat.id} chat={chat} />)}</SortableContext>
        </DndContext>
        {!list.length ? <Start guided={guided} /> : null}
      </div>
    </>
  );
}

/** Nobody to talk to yet. What there is to set up stands above it, in the guide. */
function Start({guided}: {guided: boolean}) {
  const go = useNavigate();
  return (
    <div className="px-1.5">
      {guided ? null : <div className="flex flex-col items-center pt-11 pb-5"><BotFace shape={1} color={4} mood="done" size={72} /><b className="mt-3.5 text-[20px] font-semibold">开始使用</b></div>}
      <Card inset={54}>
        {guided ? null : <Row s lead={<Sq icon={Bot} />} t="新建 Bot" onClick={() => newBot(go)} chev />}
        <Row s lead={<Sq icon={UserPlus} />} t="添加好友" to="/contacts/add" chev />
        <Row s lead={<Sq icon={LinkIcon} />} t="邀请朋友" onClick={() => inviteFriend()} chev />
      </Card>
    </div>
  );
}

export function chatActions(chat: Chat, go: NavigateFunction): Item[] {
  return isTopic(useStore.getState(), chat) ? topicActions(chat, go) : rowActions(chat, go);
}
/** Of a row: pinned and muted is the Bot with all its topics, read and handed over is the one that opens. Topics are deleted one by one. */
function rowActions(chat: Chat, go: NavigateFunction): Item[] {
  const s = useStore.getState(), main = mainOf(s, chat), pref = s.prefs[chat.id], unread = unreadOf(s, main), bot = s.bots[botOf(chat)?.id ?? ''], begin = topicOf(chat, go);
  if (!pref) return [];
  return [
    begin && {icon: MessageSquarePlus, label: '新话题', on: begin},
    {icon: pref.pinned ? PinOff : Pin, label: pref.pinned ? '取消置顶' : '置顶', on: () => void setPrefs(chat, {pinned: !pref.pinned})},
    {icon: pref.muted ? Bell : BellOff, label: pref.muted ? '取消免打扰' : '免打扰', on: () => void setPrefs(chat, {muted: !pref.muted})},
    unread > 0 && {icon: CheckCheck, label: '标为已读', on: () => void setPrefs(main, {read_seq: main.last_seq})},
    ...workActions(main, go),
    bot && !bot.archived && {icon: Archive, label: '归档 Bot', on: () => void archiveBot(bot)},
    ...(isTopic(s, chat) ? [] : ['-' as const, {icon: Trash2, label: '删除聊天', danger: true, on: () => void removeChat(chat)}]),
  ];
}
export async function removeChat(chat: Chat) {
  if (!await ask({title: '删除聊天？', body: '将清空你的聊天记录，对方不受影响。收到新消息时，聊天会重新显示。', yes: '删除'})) return;
  await attempt(api('DELETE', `/chats/${chat.id}`), '已删除');
}

const Place = memo(function Place({chat}: {chat: Chat}) {
  const {setNodeRef, listeners, transform, transition, isDragging} = useSortable({id: chat.id}), [folded, turn] = useFolded(chat.id), topics = useStore(s => topicsOf(s, chat.id).length > 0);
  return <div ref={setNodeRef} className="chatrow" style={{transform: CSS.Translate.toString(transform), transition, opacity: isDragging ? .5 : undefined}}><div {...listeners}><ChatRow chat={chat} fold={topics ? {folded, turn} : undefined} /></div>{topics ? <Topics home={chat} folded={folded} /> : null}</div>;
});
/** For how long it has been at it, once that is worth saying. */
function Took({since}: {since: number}) {
  const minutes = Math.floor((useNow(true) - since) / 60_000);
  return minutes > 0 && Number.isFinite(minutes) ? <span className="flex-none">{lasting(minutes * 60_000)}</span> : null;
}
export const ChatRow = memo(function ChatRow({chat, fold}: {chat: Chat; fold?: {folded: boolean; turn: () => void}}) {
  const go = useNavigate(), {pathname} = useLocation(), name = useStore(s => rowName(s, chat)), main = useStore(s => mainOf(s, chat)), pref = useStore(s => s.prefs[chat.id]), bot = useStore(s => s.bots[botOf(chat)?.id ?? '']);
  const text = useStore(s => previewOf(s, main).text), tone = useStore(s => previewOf(s, main).tone), draft = useStore(s => s.drafts[main.id]?.text);
  const own = useStore(s => unreadOf(s, main)), called = useStore(s => calledIn(s, main)), open = pathname.startsWith(`/chat/${main.id}`), mark = useStore(s => markOf(s, main, open)), quiet = pref?.muted && !called, about = useStore(s => (isTopic(s, chat) ? `${topicName(main)}：` : '')), unread = open ? 0 : own;
  // A new topic with nothing in it is not listed; whoever is in it is still with this Bot.
  const blank = useStore(s => { const here = s.chats[pathname.split('/')[2]]; return Boolean(here && here.parent_id === chat.id && !begun(s, here)); });
  const row = (
    <Row to={`/chat/${main.id}`} onClick={e => { const begin = topicOf(chat, go); if (begin) twice(e, begin); }} on={blank || (open && !(fold && listed(main, fold.folded)))} label={name} t={name}
      lead={<ListFace chat={main} mark={mark}>{!unread ? null : quiet ? <i className="dot soft" role="img" aria-label="未读" /> : <Badge n={unread} />}</ListFace>}
      sub={called ? <><span className="warn">有人 @ 你　</span>{text}</> : draft && !open && !tone ? <><span className="bad">草稿　</span>{draft}</> : !text ? '' : mark === 'work' || tone ? <span className="flex gap-1.5"><span className={`cut ${tone ?? ''}`}>{text}</span>{mark === 'work' ? <Took since={workingSince(main)} /> : null}</span>
        : <>{mark === 'done' && !text.startsWith('已完成') ? <span className="good">已完成　</span> : null}{about}{text}</>}
      column right={<>{lastAt(main) ? when(lastAt(main)) : ''}<span className="flex items-center gap-1.5">{pref?.pinned ? <Pin className="i size-3.5! text-ink3" aria-label="已置顶" /> : null}{pref?.muted ? <BellOff className="i size-3.5! text-ink3" aria-label="免打扰" /> : null}{fold ? <Fold {...fold} /> : null}</span></>} />
  );
  return (
    <HoldMenu items={() => rowActions(chat, go)} className="block">
      {touch() ? <Swipe before={[[pref?.pinned ? PinOff : Pin, pref?.pinned ? '取消置顶' : '置顶', () => void setPrefs(chat, {pinned: !pref?.pinned}), 'var(--warn-soft)', 'var(--warn)']]}
        after={[[pref?.muted ? Bell : BellOff, pref?.muted ? '提醒' : '免打扰', () => void setPrefs(chat, {muted: !pref?.muted}), 'var(--fill2)', 'var(--ink)'],
          bot ? [Archive, '归档', () => void archiveBot(bot), 'var(--tint)', 'var(--on-tint)'] : [Trash2, '删除', () => void removeChat(chat), 'var(--bad-soft)', 'var(--bad)']]}>{row}</Swipe> : row}
    </HoldMenu>
  );
});

type Side = Array<[LucideIcon, string, () => void, string, string]>;
const WIDE = 74, FAR = 8;
/**
 * A row that slides aside under the finger. Closed is how it is drawn when nothing has happened, so no script has to put it there:
 * rows out of sight are not laid out (`content-visibility`), and a position set by script then can get lost.
 * Up and down stays with the browser (`touch-action: pan-y`). An open row closes at the next touch elsewhere or when the list moves.
 */
function Swipe({before, after, children}: {before: Side; after: Side; children: ReactNode}) {
  const box = useRef<HTMLDivElement>(null), track = useRef<HTMLDivElement>(null), [open, setOpen] = useState(0), slid = useRef(-Infinity);
  const from = useRef<{id: number; x: number; y: number; at: number; left: number; now: number; on: boolean} | null>(null);
  const put = (x: number, smooth: boolean) => { const el = track.current; if (el) { el.style.transition = smooth ? '' : 'none'; el.style.transform = x ? `translateX(${x}px)` : ''; } };
  const rest = (x: number) => { put(x, true); setOpen(x); };
  useEffect(() => {
    if (!open) return;
    const close = () => rest(0), away = (e: Event) => { if (!box.current?.contains(e.target as Node)) close(); };
    document.addEventListener('pointerdown', away, true);
    document.addEventListener('scroll', close, true);
    document.addEventListener('visibilitychange', close);
    return () => { document.removeEventListener('pointerdown', away, true); document.removeEventListener('scroll', close, true); document.removeEventListener('visibilitychange', close); };
  }, [open]);
  const down = (e: PointerEvent) => { slid.current = -Infinity; if (e.isPrimary && e.pointerType !== 'mouse') from.current = {id: e.pointerId, x: e.clientX, y: e.clientY, at: e.timeStamp, left: open, now: open, on: false}; };
  const move = (e: PointerEvent) => {
    const f = from.current;
    if (!f || f.id !== e.pointerId) return;
    const dx = e.clientX - f.x, dy = e.clientY - f.y;
    if (!f.on) {
      if (Math.max(Math.abs(dx), Math.abs(dy)) < FAR) return;
      if (Math.abs(dy) >= Math.abs(dx) || box.current!.closest('[data-popup-open]')) { from.current = null; return; }
      f.on = true; f.x = e.clientX;
      box.current!.setPointerCapture(e.pointerId);
      return;
    }
    // From an open side it goes back to closed, not on to the other side.
    f.now = Math.max(f.left > 0 ? 0 : -after.length * WIDE, Math.min(f.left < 0 ? 0 : before.length * WIDE, f.left + dx));
    put(f.now, false);
  };
  const up = (e: PointerEvent) => {
    const f = from.current;
    if (!f || f.id !== e.pointerId) return;
    from.current = null;
    if (!f.on) return;
    slid.current = e.timeStamp;
    const side = Math.sign(f.left || f.now), full = side > 0 ? before.length * WIDE : -after.length * WIDE, gone = f.now - f.left;
    const quick = Math.abs(gone) > 20 && e.timeStamp - f.at < 250;
    rest(side && (quick ? Math.sign(gone) === side : Math.abs(f.now) > Math.abs(full) / 2) ? full : 0);
  };
  const stopped = (e: PointerEvent) => { const f = from.current; if (f?.id === e.pointerId) { from.current = null; if (f.on) rest(f.left); } };
  // The end of a slide opens nothing, and a touch on an open row only closes it.
  const click = (e: MouseEvent) => {
    const late = e.timeStamp - slid.current < 350;
    if (!late && (!open || (e.target as Element).closest('.under'))) return;
    e.preventDefault(); e.stopPropagation();
    if (!late) rest(0);
  };
  const buttons = (side: Side, at: string, shown: boolean) => <div className="under" data-at={at} inert={!shown}>{side.map(([Icon, name, on, background, color]) => (
    <button key={name} type="button" style={{background, color}} onClick={() => { rest(0); on(); }}><Icon className="i" />{name}</button>
  ))}</div>;
  return (
    <div className="swipe" ref={box} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={stopped} onClickCapture={click}>
      <div ref={track}>{buttons(before, 'left', open > 0)}{children}{buttons(after, 'right', open < 0)}</div>
    </div>
  );
}

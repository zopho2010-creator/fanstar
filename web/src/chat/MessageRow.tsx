import {memo, useCallback} from 'react';
import {Menu as MenuPrimitive} from '@base-ui/react/menu';
import {useNavigate} from 'react-router-dom';
import {BookmarkPlus, Captions, CheckCheck, Copy, Download, GitBranch, ListChecks, MessageSquareWarning, CornerUpLeft, Forward, RefreshCw, Smile, Square, TextSelect, Undo2} from 'lucide-react';
import {api, fileUrl} from '@/api';
import {touch} from '@/device';
import {copy} from '@/lib/clipboard';
import {useHasSide} from '@/lib/media';
import {Newcomer} from '@/memory/Newcomer';
import {keepMessage} from '@/memory/write';
import {placePath} from '@/panel/Panel';
import type {FilePart, Message, Quote, RecordPart} from '@/protocol';
import {active, botOf, closedOf, eventText, nameOf, partText} from '@/sync/select';
import {setDraft, useStore, type Chat, type Outgoing} from '@/sync/store';
import {Face} from '@/ui/Face';
import {attempt, HoldMenu, notify, openPopup, Popup, type Item} from '@/ui/popups';
import {download} from '@/ui/save';
import {cn} from '@/lib/utils';
import {told} from './answer';
import {undoOf} from './compact';
import {Avatar, holdFace, openProfile} from './avatar';
import {StarRing} from '@/ui/Mark';
import {BotMessage} from './BotMessage';
import {Files, isPicture} from './files';
import {forwardMessages} from './forward';
import {Cards, Words} from './cards';
import {RecordCard} from './Record';
import {partsOf, type Reply, type TalkRow} from './rows';
import {keepSticker} from './Stickers';
import {openTopic} from './topics';

export interface Hands { jump: (seq: number) => void; select: (id: string) => void; focus: () => void; info: () => void }
/** What is held: a face, one of the files (its id), or what was said. Beside them there is nothing to hold. */
const heldAt = (at: Element) => at.closest<HTMLElement>('[data-hold]')?.dataset.hold ?? (at.closest('.mb > *') ? 'said' : undefined);

/** One message of anybody. A tap held down, or a right click, opens what can be done with it. */
export const MessageRow = memo(function MessageRow({chat, row, hands}: {chat: Chat; row: TalkRow & {kind: 'message'}; hands: Hands}) {
  const {message, reply, next, end, waits} = row, me = useStore(s => s.me?.id), go = useNavigate(), mine = message.sender_id === me, group = chat.kind === 'group';
  const name = useStore(s => nameOf(s, message.sender_id, chat));
  const profile = useCallback(() => openProfile(chat.id, message.sender_id ?? '', hands, go), [chat.id, message.sender_id, hands, go]);
  if (message.sender_kind === 'system') return <Events chat={chat} message={message} />;
  if (message.recalled) return <Recalled message={message} name={mine ? '你' : name} mine={mine} />;
  const now = () => useStore.getState().chats[chat.id] ?? chat;
  const menu = (held: string) => actions(now(), message, reply, held, hands, go), head = () => (closedOf(useStore.getState(), chat) ? null : <Quick message={message} me={me} />);
  const direct = (held: string) => (held === 'who' ? () => holdFace(now(), message.sender_id ?? '', hands, go) : undefined);
  if (message.sender_kind === 'bot') return <HoldMenu items={menu} head={head} of={heldAt} direct={direct}><BotMessage chat={chat} message={message} reply={reply} next={next} lead={group && chat.group?.coordinator_id === message.sender_id} onFace={profile} /><div className="pl-10.5"><Reactions chat={chat} message={message} me={me} /></div></HoldMenu>;
  return (
    <HoldMenu items={menu} head={head} of={heldAt} direct={direct}>
      <div className={cn('m', mine && 'me', next && 'next')}>
        {mine ? null : next ? <span className="w-8 flex-none" /> : <Avatar name={name} onClick={profile}><Face id={message.sender_id ?? ''} chat={chat} size={32} /></Avatar>}
        <div className="mb">
          {group && !mine && !next ? <span className="who" data-hold="who">{name}</span> : null}
          <Content chat={chat} message={message} end={end} jump={hands.jump} />
          <Reactions chat={chat} message={message} me={me} />
          {waits ? <Waits chat={chat} message={message} mine={mine} hands={hands} /> : null}
        </div>
      </div>
    </HoldMenu>
  );
}, (old, now) => sameRow(old.row, now.row) && old.hands === now.hands && (old.chat === now.chat || !moves(now.row) && KEEPS.every(k => old.chat[k] === now.chat[k])));
/** Every piece of news makes a new chat, but most of them say nothing about this row. */
const KEEPS = ['members', 'bots', 'group', 'placements', 'changes', 'drafts', 'owner_id'] as const;
const moves = (row: TalkRow & {kind: 'message'}) => row.waits || Boolean(row.reply && active(row.reply.run));
const sameRow = (a: TalkRow & {kind: 'message'}, b: TalkRow & {kind: 'message'}) => a.message === b.message && a.next === b.next && a.end === b.end && a.waits === b.waits
  && a.reply?.run === b.reply?.run && a.reply?.parts === b.reply?.parts && a.reply?.from === b.reply?.from && a.reply?.to === b.reply?.to && a.reply?.last === b.reply?.last;

export function OutRow({chat, out}: {chat: Chat; out: Outgoing}) {
  const online = useStore(s => s.online);
  const message = {id: out.client_id, seq: 0, sender_kind: 'user', recalled: false, created_at: out.at, quote: out.quote,
    parts: [...(out.text ? [{kind: 'text', text: out.text, mentions: out.mentions}] : []), ...out.files]} as Message;
  if (out.doing) return <div className="m me"><div className="mb"><div className="bub l">{out.quote ? <Quoted chat={chat} quote={out.quote} jump={() => {}} /> : null}<span className="flex items-center gap-2"><StarRing size={18} className="text-current!" label={out.doing} />{out.doing}</span></div></div></div>;
  return <div className="m me"><div className="mb"><Content chat={chat} message={message} end jump={() => {}} />{online && !out.held ? null : <span className="dim text-[12px]">等待网络</span>}</div></div>;
}

const react = (message: Message, emoji: string, on: boolean) => void attempt(api('POST', `/messages/${message.id}/reactions`, {emoji, on}));
/** Who said what about it with one sign; a tap adds one's own or takes it away. */
function Reactions({chat, message, me}: {chat: Chat; message: Message; me?: string}) {
  const names = useStore(s => (message.reactions ?? []).map(r => r.users.map(id => (id === s.me?.id ? '你' : nameOf(s, id, chat))).join('、')).join('\n')).split('\n');
  if (!message.reactions) return null;
  return <div className="flex flex-wrap gap-1.5">{message.reactions.map((r, k) => { const own = r.users.includes(me ?? ''); return (
    <button key={r.emoji} type="button" data-hold="said" className="btn sm px-2.5!" style={own ? {background: 'var(--soft)', color: 'var(--tint-ink)'} : undefined} aria-pressed={own} title={names[k]} onClick={() => react(message, r.emoji, !own)}>{r.emoji} {r.users.length}</button>
  ); })}</div>;
}
const QUICK = ['👍', '❤️', '😂', '🎉', '😢'];
function Quick({message, me}: {message: Message; me?: string}) {
  return <div className="flex justify-between px-1 pb-1">{QUICK.map(emoji => <MenuPrimitive.Item key={emoji} className="mi px-0.5! text-[20px]!" aria-label={emoji} onClick={() => react(message, emoji, !message.reactions?.some(r => r.emoji === emoji && r.users.includes(me ?? '')))}>{emoji}</MenuPrimitive.Item>)}</div>;
}

function Content({chat, message, end, jump}: {chat: Chat; message: Message; end: boolean; jump: (seq: number) => void}) {
  const files = message.parts.some(p => p.kind === 'file'), texts = message.parts.filter(p => p.kind === 'text');
  const records = message.parts.filter((p): p is RecordPart => p.kind === 'record'), last = !files && !records.length && !message.parts.some(p => p.kind === 'card') && end;
  return (
    <>
      {texts.map((p, k) => <div key={k} className={cn('bub', last && k === texts.length - 1 && 'l')}>{message.quote ? <Quoted chat={chat} quote={message.quote} jump={jump} /> : null}<Words chat={chat} text={p.text} mentions={p.mentions} from={message.sender_id ?? undefined} /></div>)}
      {!texts.length && message.quote ? <div className="bub"><Quoted chat={chat} quote={message.quote} jump={jump} /></div> : null}
      <Cards parts={message.parts} chat={chat} from={message.sender_id} />
      {records.map((r, k) => <RecordCard key={k} chat={chat} record={r} message={message} />)}
      <Files parts={message.parts} />
    </>
  );
}
export function quoteText(s: ReturnType<typeof useStore.getState>, quote: Quote, chat?: Chat) {
  return quote.recalled ? '这条消息已撤回' : `${quote.sender_id === s.me?.id ? '你' : nameOf(s, quote.sender_id, chat)}：${quote.part ? partText(s, quote.part, chat) : ''}`;
}
function Quoted({chat, quote, jump}: {chat: Chat; quote: Quote; jump: (seq: number) => void}) {
  const text = useStore(s => quoteText(s, quote, chat));
  return <button type="button" className="quote" onClick={() => jump(quote.seq)}><span>{text}</span></button>;
}

function Events({chat, message}: {chat: Chat; message: Message}) {
  const go = useNavigate(), beside = useHasSide(), placed = message.parts.map(p => (p.kind === 'event' && p.event === 'placed' ? chat.placements[p.about ?? ''] : undefined)).find(Boolean);
  const text = useStore(s => message.parts.map(p => (p.kind === 'event' ? eventText(s, p, chat) : partText(s, p, chat))).join('，'));
  const came = useStore(s => chat.kind === 'group' && message.parts.some(p => p.kind === 'event' && (p.event === 'added' || p.event === 'created') && p.who.includes(s.me?.id ?? '')));
  const now = useStore(s => s.chats[chat.id] ?? chat);   // a row is not drawn again for what happens elsewhere in the chat
  const branched = message.parts.some(p => p.kind === 'event' && p.event === 'branched');
  const topic = useStore(s => message.parts.map(p => (p.kind === 'event' ? p.topic : undefined)).find(id => id && s.chats[id]));
  const undo = undoOf(now, message), line = message.parts.some(p => p.kind === 'event' && p.event === 'compacted');
  return <><div className={cn('ev', line && 'cutline')}>{branched ? <GitBranch className="i mr-1.5 inline size-[15px]! align-[-2px]" /> : null}{text}{placed && !placed.removed_at ? <button type="button" className="tint tap ml-2" onClick={() => go(placePath(chat, placed, beside))}>打开</button> : null}{placed ? <button type="button" className="tap ml-2 font-medium text-ink" onClick={() => go(`/components/${placed.component_id}?at=${placed.id}`)}>详情</button> : null}{topic ? <button type="button" className="tap ml-2 font-medium text-ink" onClick={() => go(`/chat/${topic}`)}>打开</button> : null}{undo ? <button type="button" className="tap ml-2 font-medium text-ink" onClick={undo}>撤销</button> : null}</div>{came ? <Newcomer chat={chat} /> : null}</>;
}
function Recalled({message, name, mine}: {message: Message; name: string; mine: boolean}) {
  const text = recalled.get(message.id);
  return <div className="ev">{name}撤回了一条消息{mine && text ? <button type="button" className="tint tap ml-2" onClick={() => { setDraft(text.chat, {text: text.text}); recalled.delete(message.id); }}>重新编辑</button> : null}</div>;
}
/** What I took back a moment ago can be put into the box again. */
const recalled = new Map<string, {chat: string; text: string}>();

/** It is not read by the Bot yet. */
function Waits({chat, message, mine, hands}: {chat: Chat; message: Message; mine: boolean; hands: Hands}) {
  const running = Object.values(chat.dues).some(d => d.message_id === message.id && !d.run_id && !d.dropped && Object.values(chat.runs).some(r => r.bot_id === d.bot_id && active(r)));
  if (!running) return null;    // it is just being handed over, or the Bot is stopped: the row below the chat says so
  return (
    <div className="act">待处理{mine ? <><button type="button" className="tap" onClick={() => void attempt(api('POST', `/messages/${message.id}/now`))}>立即发送</button><button type="button" className="tap" onClick={() => void takeBack(chat, message, true, hands)}>撤回</button></> : null}</div>
  );
}
async function takeBack(chat: Chat, message: Message, waiting: boolean, hands: Hands) {
  const text = message.parts.flatMap(p => (p.kind === 'text' ? [p.text] : [])).join('\n');
  recalled.set(message.id, {chat: chat.id, text});
  await attempt(api<{started: boolean}>('DELETE', `/messages/${message.id}${waiting ? '?waiting=true' : ''}`).then(({started}) => {
    if (started) notify('Bot 已读取该消息，已执行的操作不会撤销');
    if (waiting) { const old = useStore.getState().drafts[chat.id]; setDraft(chat.id, {text: [text, old?.text].filter(Boolean).join('\n'), quote: old?.quote ?? message.quote}); recalled.delete(message.id); hands.focus(); }
  }));
}

function actions(chat: Chat, message: Message, reply: Reply | undefined, held: string, hands: Hands, go: (to: string) => void): Item[] {
  const s = useStore.getState(), run = reply?.run, mine = message.sender_id === s.me?.id, live = Boolean(run && active(run));
  const file = message.parts.find((p): p is FilePart => p.kind === 'file' && p.id === held), can = !live && message.parts.some(p => p.kind !== 'ended');
  const text = (reply?.parts ? told(partsOf(reply), live).answer : '') || message.parts.flatMap(p => (p.kind === 'text' || (p.kind === 'file' && p.text) ? [p.text!] : [])).join('\n\n');
  const part = text ? {kind: 'text' as const, text: text.slice(0, 200)} : message.parts[0];   // a quote is of the whole message
  const quote = can && {icon: CornerUpLeft, label: '引用', on: () => {
    setDraft(chat.id, {text: s.drafts[chat.id]?.text ?? '', quote: {id: message.id, seq: message.seq, sender_kind: message.sender_kind, sender_id: message.sender_id, part, recalled: false}});
    hands.focus();
  }};
  const forward = can && {icon: Forward, label: '转发', on: () => forwardMessages(chat, [message])};
  const last = [
    can && {icon: CheckCheck, label: '多选', on: () => hands.select(message.id)},
    mine && Date.now() - message.created_at < 120_000 && {icon: Undo2, label: '撤回', on: () => void takeBack(chat, message, false, hands)},
    can && {icon: MessageSquareWarning, label: '反馈问题', on: () => go(`/me/feedback/new?message=${message.id}`)},
  ];
  if (file) {
    const picture = isPicture(file.mime);
    return [
      {icon: Download, label: picture ? '保存图片' : '下载', on: () => void download(fileUrl(file.id, file.held ? 'full' : undefined), file.name)},
      picture && !file.held && {icon: Smile, label: '添加到表情', on: () => keepSticker(file.id)},
      quote, forward, ...last,
    ];
  }
  const said = document.getSelection()?.toString().trim(), may = Boolean(text) && can && !chat.guest_until && !closedOf(s, chat);
  const voice = message.parts.find((p): p is FilePart => p.kind === 'file' && Boolean(p.seconds) && !p.text);
  return [
    quote,
    text ? {icon: Copy, label: said ? '复制选中的文字' : '复制', on: () => void copy(said || text)} : null,
    text && touch() ? {icon: TextSelect, label: '选择文字', on: () => { openPopup(<Popup title="选择文字"><div className="pb-3 whitespace-pre-wrap select-text">{text}</div></Popup>); }} : null,
    voice && s.speech && {icon: Captions, label: '转成文字', on: () => void attempt(api('POST', `/files/${voice.id}/text`))},
    forward,
    may && {icon: ListChecks, label: '添加到待办', on: () => void attempt(import('@/panel/TaskPage').then(m => { void m.messageToTask(chat, message.id, text, go); }))},
    may && {icon: BookmarkPlus, label: '保存为记忆', on: () => keepMessage(chat, message, said || text)},
    can && botOf(chat) && !chat.guest_until && !closedOf(s, chat) && {icon: GitBranch, label: '从这里分支', on: () => void openTopic(chat, go, message.id)},
    run && !live && !chat.bots[run.bot_id]?.archived && {icon: RefreshCw, label: '重新生成', on: () => void attempt(api('POST', `/runs/${run.id}/again`))},
    live && run && {icon: Square, label: '停止回复', on: () => void attempt(api('POST', `/runs/${run.id}/stop`))},
    ...last,
  ];
}

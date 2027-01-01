import {useCallback, useEffect, useRef, useState, type DragEvent} from 'react';
import {useNavigate, useParams, useSearchParams} from 'react-router-dom';
import {Copy, Forward, PanelRight, Search} from 'lucide-react';
import {touch} from '@/device';
import {copy} from '@/lib/clipboard';
import {openSearch} from '@/pages/Search';
import {useHasSide, useIsDesktop} from '@/lib/media';
import {Divider} from '@/ui/Divider';
import {botOf, chatName, closedOf, directWith, inside, isTopic, lostPlace, nameOf, otherOf, partsText, recordLines, stateOf, useHome} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {ChatFace} from '@/ui/Face';
import {BackButton, Btn, Empty, Ic, Page} from '@/ui/parts';
import {attach} from './attachments';
import {Composer, type ComposerHandle} from './Composer';
import {forwardMessages} from './forward';
import {useSwipeLeft} from '@/lib/swipe';
import {Desk} from '@/panel/Desk';
import {keepSeat, seatOf} from '@/panel/layout';
import {OpenPlacement} from '@/panel/Panel';
import {GaugeButton} from '@/panel/gauge';
import {openInfo} from './Info';
import {Talk} from './Talk';

export function ChatPage() {
  const {id = ''} = useParams(), chat = useStore(s => s.chats[id]);
  // The key: nothing of one chat (a selection, a place, a half-open list) is left in the next.
  return chat ? <Open key={id} chat={chat} /> : <Page up="/"><Empty>该聊天已不存在</Empty></Page>;
}

const SIDE = 'fan-side';
function Open({chat}: {chat: Chat}) {
  const go = useNavigate(), desktop = useIsDesktop(), beside = useHasSide(), [query, setQuery] = useSearchParams(), box = useRef<ComposerHandle>(null);
  const [side, setSide] = useState(() => localStorage.getItem(SIDE) !== 'off'), [open, setOpen] = useState(() => seatOf(chat.id).open), [selected, setSelected] = useState<string[] | null>(null), [over, setOver] = useState(false);
  const closed = useStore(s => closedOf(s, chat)), focus = useCallback(() => requestAnimationFrame(() => box.current?.focus()), []);
  const at = Number(query.get('at')) || undefined;
  const placed = useHome(chat).placements[open ?? ''], wanted = query.get('c');
  const show = (id: string | null) => { setOpen(id); keepSeat(chat.id, {open: id}); };
  const beSide = (on: boolean) => { setSide(on); localStorage.setItem(SIDE, on ? 'on' : 'off'); };
  // A link to a plugin opens it beside the chat, or as a page where there is no room.
  useEffect(() => {
    if (!wanted) return;
    if (!beside) { go(`/chat/${chat.id}/c/${wanted}`, {replace: true}); return; }
    show(wanted); beSide(true);
    setQuery(old => { old.delete('c'); return old; }, {replace: true});
  }, [wanted, beside]);
  useEffect(() => { if (!touch()) box.current?.focus(); }, []);

  const info = useCallback(() => { if (desktop) openInfo(chat.id); else go(`/chat/${chat.id}/info`); }, [desktop, chat.id, go]);
  const desk = () => { if (beside) beSide(!side); else go(`/chat/${chat.id}/desk`, {state: {resume: true}}); };
  const guest = Boolean(chat.guest_until), swipe = useSwipeLeft(desk);   // the plugins of a friend's Bot are not mine
  const carries = (e: DragEvent) => !closed && !guest && e.dataTransfer.types.includes('Files');
  return (
    <div className="flex h-full min-h-0">
      <section className="body talks-in" {...(beside || guest ? {} : swipe)} onDragOver={e => { if (carries(e)) { e.preventDefault(); setOver(true); } }} onDragLeave={e => { if (!e.currentTarget.contains(e.relatedTarget as Node)) setOver(false); }}
        onDrop={e => { if (carries(e)) { e.preventDefault(); setOver(false); attach(chat.id, [...e.dataTransfer.files]); } }}>
        <Head chat={chat} side={guest ? undefined : beside && side} onInfo={info} onDesk={desk} desktop={desktop} />
        <Talk chat={chat} at={at} selected={selected} onSelect={setSelected} focus={focus} info={info} />
        <div className="foot">
          {selected ? <Selected chat={chat} ids={selected} done={() => setSelected(null)} /> : closed ? <Closed chat={chat} why={closed} /> : <Composer ref={box} chat={chat} />}
        </div>
        {over ? <div className="drop">松开以添加</div> : null}
      </section>
      {beside && side && !guest ? <><Divider label="调整插件宽度" /><aside className="insp fixed-size">{placed && !placed.removed_at ? <OpenPlacement key={placed.id} chat={chat} placement={placed} side={{back: () => show(null)}} /> : <Desk chat={chat} onOpen={p => show(p.id)} />}</aside></> : null}
    </div>
  );
}

function Head({chat, side, onInfo, onDesk, desktop}: {chat: Chat; side?: boolean; onInfo: () => void; onDesk: () => void; desktop: boolean}) {
  const s = useStore(), group = chat.kind === 'group', bot = botOf(chat), name = chatName(s, chat);
  const state = bot && stateOf(s, bot, chat), busy = group ? Object.values(chat.bots).map(b => [b, stateOf(s, b, chat)] as const).find(([, x]) => x.mood === 'work' || x.mood === 'wait') : undefined;
  const all = inside(chat), people = all.filter(m => m.kind === 'user').length, bots = all.length - people;
  const now = state?.text ? <span className={state.tone}>{state.text}</span> : null;
  const sub = bot ? (chat.guest_until ? now ?? `对话内容将转达给${nameOf(s, bot.owner_id, chat)}` : isTopic(s, chat) ? <>{nameOf(s, bot.id, chat)}{now ? '，' : ''}{now}</> : now)
    : group ? <>{busy ? <span className={busy[1].tone}>{nameOf(s, busy[0].id, chat)}{busy[1].text}，</span> : null}{people} 人{bots ? `，${bots} 个 Bot` : ''}</> : null;
  return (
    <header className="hd">
      {desktop ? null : <BackButton up={(chat.guest_until && bot && directWith(s, bot.owner_id)) ? `/chat/${directWith(s, bot.owner_id)!.id}` : '/'} />}
      <button type="button" className="tap mr-auto flex min-w-0 items-center gap-3 text-left" onClick={onInfo} aria-label={`${name}的资料`}>
        <ChatFace chat={chat} size={desktop ? 40 : 36} /><span className="rm"><span className="t">{name}</span>{sub ? <span className="sub">{sub}</span> : null}</span>
      </button>
      {desktop ? <Ic icon={Search} label="搜索聊天内容" onClick={() => openSearch(chat.id)} /> : null}
      {side === undefined ? null : <>{bot ? <GaugeButton chat={chat} id={bot.id} /> : null}<Ic icon={PanelRight} label="插件" aria-pressed={side} onClick={onDesk} /></>}
    </header>
  );
}

function Selected({chat, ids, done}: {chat: Chat; ids: string[]; done: () => void}) {
  const picked = chat.messages.filter(m => ids.includes(m.id));
  const text = () => { const s = useStore.getState(); return picked.map(m => `${m.sender_id === s.me?.id ? s.me?.name : nameOf(s, m.sender_id, chat)}：${m.parts.map(p => (p.kind === 'text' ? p.text : p.kind === 'record' ? [p.title, ...recordLines(s, p)].join('\n') : partsText(s, [p], chat))).join('\n')}`).join('\n\n'); };
  return (
    <div className="comp flex-row! items-center">
      <Btn kind="text" onClick={done}>取消</Btn><span className="dim small flex-1 text-center">已选 {picked.length} 条</span>
      <Ic icon={Copy} label="复制" disabled={!picked.length} onClick={() => void copy(text()).then(ok => { if (ok) done(); })} />
      <Btn kind="main" icon={Forward} disabled={!picked.length || picked.length > 50} onClick={() => forwardMessages(chat, picked, done)}>转发</Btn>
    </div>
  );
}
function Closed({chat, why}: {chat: Chat; why: string}) {
  const go = useNavigate(), s = useStore(), bot = botOf(chat), mine = bot && s.bots[bot.id] && !s.bots[bot.id].deleted, person = chat.kind === 'direct' && !bot;
  return (
    <div className="comp flex-row! items-center pl-4!"><span className="dim flex-1">{why}</span>
      {mine && lostPlace(s, s.bots[bot.id]) ? <Btn kind="main" onClick={() => go(`/bot/${bot.id}/advanced`)}>更换</Btn> : mine ? <Btn kind="soft" onClick={() => go(`/bot/${bot.id}`)}>查看</Btn> : person ? <Btn kind="soft" onClick={() => go(`/person/${otherOf(chat, s.me?.id)}`)}>查看</Btn> : null}</div>
  );
}

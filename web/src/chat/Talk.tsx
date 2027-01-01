import {useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState} from 'react';
import {ArrowUpLeft, ChevronDown} from 'lucide-react';
import {api} from '@/api';
import {moment} from '@/lib/time';
import type {Older} from '@/protocol';
import {botOf, lostPlace, nameOf} from '@/sync/select';
import {addOlder, setDraft, setPref, useStore, type Chat} from '@/sync/store';
import {useGuide} from '@/pages/start/Checklist';
import {BotFace} from '@/ui/Face';
import {Guard} from '@/ui/Guard';
import {Badge, Btn, Tick} from '@/ui/parts';
import {attempt, useBusy} from '@/ui/popups';
import {cn} from '@/lib/utils';
import {MessageRow, OutRow, type Hands} from './MessageRow';
import {rowsOf, type TalkRow} from './rows';

/** Where each chat was left: the row at the top and how far it was scrolled; nothing means the end. */
const places = new Map<string, {key: string; top: number}>();
const loading = new Map<string, Promise<boolean>>();
/** Earlier messages, up to `until` when one of them is wanted. One request at a time for each chat. */
function loadOlder(id: string, until?: number): Promise<boolean> {
  const under = loading.get(id);
  if (under) return until === undefined ? under : under.then(() => loadOlder(id, until));
  const chat = useStore.getState().chats[id], before = chat?.messages[0]?.seq;
  if (!chat || chat.begins || before === undefined || (until !== undefined && before <= until)) return Promise.resolve(true);
  const work = api<Older>('GET', `/chats/${id}/messages?before=${before}${until === undefined ? '' : `&until=${until}`}`)
    .then(older => { addOlder(id, before, older); return useStore.getState().chats[id]?.messages[0]?.seq !== before || !older.more; }, () => false).finally(() => loading.delete(id));
  loading.set(id, work);
  return until === undefined ? work : work.then(ok => ok && loadOlder(id, until));
}

/** So many rows are drawn at most, however long the chat is; towards an edge the next ones are drawn and the farthest ones go. */
const MOST = 240, STEP = 80;

/**
 * The messages. One rule keeps the place, whatever changes (a longer answer, a picture, earlier messages, the keyboard): at the end
 * it stays at the end, anywhere else the row at the top stays where it is.
 */
export function Talk({chat, at, selected, onSelect, focus, info}: {chat: Chat; at?: number; selected: string[] | null; onSelect: (ids: string[] | null) => void; focus: () => void; info: () => void}) {
  const box = useRef<HTMLDivElement>(null), inner = useRef<HTMLDivElement>(null), place = useRef(places.get(chat.id) ?? null), lost = useRef(false);
  const me = useStore(s => s.me?.id ?? ''), outbox = useStore(s => s.outbox), all = useMemo(() => rowsOf(chat, outbox, me), [chat, outbox, me]);
  // `from`: the first row that is drawn; nothing means the newest ones.
  const [from, setFrom] = useState<string | null>(null), start = useMemo(() => {
    const at = (key?: string | null) => (key ? all.findIndex(r => r.key === key) : -1), first = at(from), newest = Math.max(0, all.length - MOST), stays = at(place.current?.key);
    return first >= 0 ? first : stays >= 0 && stays < newest ? Math.max(0, stays - STEP) : newest;
  }, [all, from]);
  const rows = useMemo(() => all.slice(start, start + MOST), [all, start]), shown = useRef({all, start}), last = start + MOST >= all.length;
  shown.current = {all, start};
  const [atEnd, setAtEnd] = useState(!place.current), [far, setFar] = useState(false), [seen, setSeen] = useState(chat.last_seq);

  const note = useCallback(() => {
    const el = box.current!, end = el.scrollHeight - el.scrollTop - el.clientHeight;
    if (end < 48 && shown.current.start + MOST >= shown.current.all.length) place.current = null;
    else {
      // A message holds the place: a time or a dividing line can be gone once earlier messages are there.
      const top = el.getBoundingClientRect().top;
      let line: typeof place.current = null;
      place.current = null;
      for (const row of inner.current!.children) {
        const r = row.getBoundingClientRect(), {key, message} = (row as HTMLElement).dataset;
        if (r.bottom <= top + 1 || !key) continue;
        if (message !== undefined) { place.current = {key, top: r.top - top}; break; }
        line ??= {key, top: r.top - top};
      }
      place.current ??= line;
    }
    if (place.current) places.set(chat.id, place.current); else places.delete(chat.id);
    setAtEnd(!place.current); setFar(end > el.clientHeight * 2);
  }, [chat.id]);
  const keep = useCallback(() => {
    const el = box.current, spot = place.current;
    if (!el) return;
    if (!spot) { if (el.scrollHeight - el.scrollTop - el.clientHeight > 1) el.scrollTop = el.scrollHeight; return; }
    const row = inner.current!.querySelector(`[data-key="${CSS.escape(spot.key)}"]`);
    if (!row) return;
    const moved = row.getBoundingClientRect().top - el.getBoundingClientRect().top - spot.top;
    if (Math.abs(moved) > 1) el.scrollTop += moved;
  }, []);
  const more = useCallback(() => {
    const el = box.current, {all, start} = shown.current, below = el ? el.scrollHeight - el.scrollTop - el.clientHeight : 0;
    if (!el) return;
    if (el.scrollTop < 800 && start > 0) { setFrom(all[Math.max(0, start - STEP)].key); return; }
    if (below < 800 && start + MOST < all.length) { const next = start + STEP; setFrom(next + MOST >= all.length ? null : all[next].key); return; }
    if (lost.current || el.scrollTop > 800 || useStore.getState().chats[chat.id]?.begins !== false) return;
    void loadOlder(chat.id).then(ok => { lost.current = !ok; if (ok) requestAnimationFrame(more); else setTimeout(() => { lost.current = false; more(); }, 4000); });
  }, [chat.id]);

  useLayoutEffect(keep, [rows, keep]);
  useEffect(more, [start, more]);
  useEffect(() => {
    const watch = new ResizeObserver(keep);
    watch.observe(inner.current!); watch.observe(box.current!);
    more();
    return () => watch.disconnect();
  }, [keep, more]);

  const toEnd = useCallback(() => { place.current = null; places.delete(chat.id); setFrom(null); setAtEnd(true); setFar(false); keep(); }, [chat.id, keep]);
  const jump = useCallback(async (seq: number) => {
    if (!await loadOlder(chat.id, seq)) return;
    const target = useStore.getState().chats[chat.id]?.messages.find(m => m.seq >= seq);
    if (!target) return;
    place.current = {key: target.id, top: 60};
    // Drawn in the middle of the rows, unless it already is among them.
    requestAnimationFrame(() => { const {all, start} = shown.current, at = all.findIndex(r => r.key === target.id); if (at < start || at >= start + MOST) setFrom(all[Math.max(0, at - MOST / 2)]?.key ?? null); requestAnimationFrame(() => {
      const now = target, row = now && inner.current?.querySelector<HTMLElement>(`[data-key="${CSS.escape(now.id)}"]`);
      if (!now || !row || !box.current || !inner.current) return;
      place.current = {key: now.id, top: 60};
      keep(); note();
      row.classList.remove('flash'); void row.offsetWidth; row.classList.add('flash');
    }); });
  }, [chat.id, keep, note]);
  useEffect(() => { if (at) void jump(at); }, [at, jump]);
  // What I say myself brings me to the end.
  const mine = outbox.filter(o => o.chat === chat.id).length, before = useRef(mine);
  useEffect(() => { if (mine > before.current) toEnd(); before.current = mine; }, [mine, toEnd]);

  // Read is what was on screen at the end while the page was in sight.
  const read = useStore(s => s.prefs[chat.id]?.read_seq ?? 0);
  useEffect(() => {
    const mark = () => {
      if (!atEnd || document.visibilityState !== 'visible') return;
      setSeen(chat.last_seq);
      if (chat.last_seq <= read) return;
      setPref(chat.id, {read_seq: chat.last_seq});
      void api('PATCH', `/chats/${chat.id}`, {read_seq: chat.last_seq}).catch(() => setPref(chat.id, {read_seq: read}));
    };
    mark();
    document.addEventListener('visibilitychange', mark);
    return () => document.removeEventListener('visibilitychange', mark);
  }, [atEnd, chat.last_seq, chat.id, read]);
  const news = atEnd ? [] : chat.messages.filter(m => m.seq > seen && m.sender_id !== me);

  const bot = botOf(chat), gone = useStore(s => lostPlace(s, s.bots[bot?.id ?? ''])), lender = useStore(s => nameOf(s, gone?.owner_id));
  const hands = useMemo<Hands>(() => ({jump: seq => void jump(seq), select: id => onSelect([id]), focus, info}), [jump, onSelect, focus, info]);
  return (
    <>
      {news.length || ((far || !last) && !atEnd) ? (
        <div className="pointer-events-none absolute inset-x-0 top-[calc(env(safe-area-inset-top)+66px)] z-10 flex justify-center">
          <button type="button" className="tolast tap" aria-label={news.length ? `${news.length} 条新消息` : '回到最新'} title={news.length ? `${news.length} 条新消息` : '回到最新'}
            onClick={() => (news.length ? (setSeen(chat.last_seq), void jump(news[0].seq)) : toEnd())}><ChevronDown className="i" /><Badge n={news.length} /></button>
        </div>
      ) : null}
      <div className="talk scrolls" ref={box} onScroll={() => { note(); more(); }}>
        <div className="msgs" ref={inner}>
          {chat.begins || start ? null : <div className="ev">正在加载更早的消息</div>}
          {!all.length && chat.begins && bot ? <Hello chat={chat} bot={bot.id} focus={focus} /> : null}
          {rows.map(row => {
            const pickable = selected && row.kind === 'message' && row.message.sender_kind !== 'system' && !row.message.recalled, on = pickable && selected.includes(row.key);
            return (
              <div key={row.key} data-key={row.key} data-message={row.kind === 'message' ? '' : undefined} className={cn(pickable && 'relative pl-9')}>
                <Guard instead={<div className="ev">这条消息无法显示</div>}><TalkItem chat={chat} row={row} hands={hands} /></Guard>
                {pickable ? <button type="button" aria-pressed={Boolean(on)} aria-label="选中这条" className="absolute inset-0 z-1 flex items-center" onClick={() => onSelect(on ? selected.filter(id => id !== row.key) : [...selected, row.key])}><Tick on={Boolean(on)} /></button> : null}
              </div>
            );
          })}
          {gone && last ? <div className="ev">{lender}已停止分享 {gone.name}</div> : null}
        </div>
      </div>
    </>
  );
}

const TRY = ['介绍一下你能做什么', '帮我做一个记账插件', '以后回答简短一些'];
/** The first chat with a first Bot: something to say to it. */
function Hello({chat, bot, focus}: {chat: Chat; bot: string; focus: () => void}) {
  const mine = useStore(s => (chat.guest_until ? undefined : s.bots[bot])), name = useStore(s => nameOf(s, bot, chat)), guided = useGuide();
  if (!mine || !guided) return null;
  return (
    <div className="hello">
      <BotFace shape={mine.shape} color={mine.color} mood="done" size={80} /><b>你好，我是{name}</b>
      {TRY.map(text => <button type="button" key={text} onClick={() => { setDraft(chat.id, {text}); focus(); }}><span>{text}</span><ArrowUpLeft className="i" /></button>)}
    </div>
  );
}
function TalkItem({chat, row, hands}: {chat: Chat; row: TalkRow; hands: Hands}) {
  const s = useStore.getState(), name = (id: string) => nameOf(s, id, chat);
  switch (row.kind) {
    case 'message': return <MessageRow chat={chat} row={row} hands={hands} />;
    case 'out': return <OutRow chat={chat} out={row.out} />;
    case 'time': return <div className="ev">{moment(row.at)}</div>;
    case 'cut': return <div className="ev cutline">{row.text}</div>;
    case 'pass': return <div className="ev">{row.summary ? `全部完成，由${row.to.map(name).join('、')}总结` : `${name(row.from)}转交给${row.to.map(name).join('、')}`}</div>;
    case 'held': return <Held chat={chat} root={row.root} next={row.next.map(name).join('、')} />;
    case 'late': return <Late chat={chat} by={row.by} n={row.n} since={row.since} />;
    case 'paused': return <Paused chat={chat} bot={row.bot} n={row.n} name={name(row.bot)} />;
  }
}
/** The Bots handed on to each other as often as allowed. */
function Held({chat, root, next}: {chat: Chat; root: string; next: string}) {
  const [busy, run] = useBusy(), call = (what: string) => void run(() => attempt(api('POST', `/rounds/${root}/${what}`)));
  return (
    <div className="ask mx-auto mt-5 w-full"><b>已接力 {chat.rounds[root]?.allowed ?? ''} 次</b><p className="mt-1 mb-4">已达本群上限，已暂停。下一位：{next}。</p>
      <div className="pairbtn"><Btn disabled={busy} onClick={() => call('end')}>结束</Btn><Btn kind="main" disabled={busy} onClick={() => call('continue')}>继续</Btn></div></div>
  );
}
/** Asked while the computer was away for long: only who asked says whether it is still wanted. */
function Late({chat, by, n, since}: {chat: Chat; by: string; n: number; since: number}) {
  const [busy, run] = useBusy(), mine = useStore(s => s.me?.id === by), name = useStore(s => nameOf(s, by, chat)), hours = Math.floor((Date.now() - since) / 3_600_000);
  const decide = (go_on: boolean) => void run(() => attempt(api('POST', `/chats/${chat.id}/late`, {go_on})));
  return (
    <div className="ev">{mine ? '' : name + '的 '}{mine && n === 1 ? '这条' : `${n} 条`}消息已等待 {hours < 48 ? `${Math.max(1, hours)} 小时` : `${Math.floor(hours / 24)} 天`}
      {mine ? <><button type="button" className="tint tap ml-3 font-medium" disabled={busy} onClick={() => decide(false)}>不处理</button><button type="button" className="tint tap ml-3 font-medium" disabled={busy} onClick={() => decide(true)}>继续处理</button></> : null}</div>
  );
}
function Paused({chat, bot, n, name}: {chat: Chat; bot: string; n: number; name: string}) {
  const [busy, run] = useBusy();
  return <div className="ev">{name}已停止，还有 {n} 条未处理<button type="button" className="tint tap ml-2 font-medium" disabled={busy} onClick={() => void run(() => attempt(api('POST', `/chats/${chat.id}/bots/${bot}/continue`)))}>继续处理</button></div>;
}

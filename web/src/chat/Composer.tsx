import {forwardRef, Fragment, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent} from 'react';
import {flushSync} from 'react-dom';
import {useNavigate} from 'react-router-dom';
import {ArrowUp, Bot as BotIcon, Camera, File as FileIcon, Image, MessageSquarePlus, Mic, Plus, Smile, Square, Users, X} from 'lucide-react';
import {api} from '@/api';
import {pickFiles, touch} from '@/device';
import {canRecord} from '@/device/record';
import {fileSize} from '@/lib/time';
import {cn} from '@/lib/utils';
import {active, botOf, inside, nameOf, publicName, shutTo} from '@/sync/select';
import {send} from '@/sync/outbox';
import {setDraft, useStore, type Attached, type Chat} from '@/sync/store';
import {Face} from '@/ui/Face';
import {StarRing} from '@/ui/Mark';
import {Ic, Removable, Row, Sq} from '@/ui/parts';
import {attempt, Menu, notify, useBusy} from '@/ui/popups';
import {attach, detach, takeAttached, usePreview} from './attachments';
import {matching, oursIn, useCommands, type Offer} from './commands';
import {useBotCommands} from './chips';
import {openPicked} from './files';
import {aloud, byBoth, calledIn, cutWhole, EVERYONE, offered, piecesOf} from './mentions';
import {quoteText} from './MessageRow';
import {openTopic} from './topics';
import {openStickers} from './Stickers';
import {HoldBar, useHold} from './hold';
import {RecordBar, type Kept} from './Voice';

export interface ComposerHandle { focus: () => void }
/** A press here leaves the cursor, and with it the keyboard of a phone, where it is. Safari goes by the mouse event, also for a finger. */
const stay = (e: MouseEvent) => e.preventDefault();
const HIGHEST = 380, LOWEST = 96;

function Picked({file, all}: {file: Attached; all: Attached[]}) {
  const picture = usePreview(file);
  if (picture) {
    return (
      <button type="button" aria-label={`查看图片 ${file.name}`} className="relative block size-16 overflow-hidden rounded-xl" onClick={() => openPicked(file, all)}>
        <img src={picture} alt={file.name} className={cn('size-16 object-cover', !file.done && 'opacity-50')} />
        {!file.done ? <span className="absolute inset-0 grid place-items-center bg-paper/45"><StarRing size={22} label="正在上传" /></span> : null}
      </button>
    );
  }
  return <span className="card block w-52"><Row s className={file.done ? '' : 'opacity-75'} lead={<Sq icon={FileIcon} />} t={file.name} sub={file.done ? fileSize(file.size) : '正在上传'} right={!file.done ? <StarRing size={16} label="正在上传" /> : undefined} label={`打开 ${file.name}`} onClick={() => openPicked(file, all)} /></span>;
}

export const Composer = forwardRef<ComposerHandle, {chat: Chat}>(function Composer({chat}, handle) {
  const goTo = useNavigate(), s = useStore(), me = s.me?.id, draft = s.drafts[chat.id], text = draft?.text ?? '', files = draft?.files ?? [];
  const box = useRef<HTMLTextAreaElement>(null), [call, setCall] = useState<{from: number; find: string; at: number; bot?: string} | null>(null), [busy, run] = useBusy(), [recording, setRecording] = useState<true | Kept | null>(null), [writing, setWriting] = useState(false);
  const words = Boolean(chat.guest_until);   // an assistant hands on words, nothing else
  const group = chat.kind === 'group', bot = botOf(chat), working = bot && Object.values(chat.runs).find(r => r.bot_id === bot.id && active(r));
  const members = useMemo(() => {
    if (!group) return [];
    const others = inside(chat).filter(m => m.id !== me).map(m => ({id: m.id, name: nameOf(s, m.id, chat), said: publicName(s, m.id, chat), bot: m.kind === 'bot', shut: shutTo(chat, m.id, me)})), bots = others.filter(m => m.bot && !m.shut), people = others.filter(m => !m.bot);
    return [...bots.map(m => ({...m, of: 0})), ...others.filter(m => m.shut).map(m => ({...m, of: 0})), ...people.map(m => ({...m, of: 0})), ...(people.length ? [{id: 'all', name: EVERYONE.all.name, said: EVERYONE.all.name, bot: false, shut: false, of: people.length}] : []), ...(bots.length ? [{id: 'bots', name: EVERYONE.bots.name, said: EVERYONE.bots.name, bot: true, shut: false, of: bots.length}] : [])];
  }, [group, chat, me, s]), callable = useMemo(() => byBoth(members), [members]);
  const commands = useCommands(chat, call?.bot ?? bot?.id, Boolean(call?.bot) || text.startsWith('/'), goTo), slashes = call?.bot ? matching(commands, call.find) : [];
  // Names and commands lie on a ground of their own as soon as they are complete.
  const pieces = useMemo(() => piecesOf(text, callable, false), [text, callable]), slashed = pieces.find(p => p.command), known = useBotCommands(chat, slashed && (slashed.of ?? bot?.id), Boolean(slashed));
  const isChip = (p: (typeof pieces)[number]) => Boolean(p.who || (p.command && known?.some(c => c.name.toLowerCase() === p.command?.toLowerCase()))), ghost = useRef<HTMLDivElement>(null);
  const called = calledIn(text, callable), shown = call && !call.bot ? offered(members, call.find) : [], open = shown.filter(m => !m.shut), offering = shown.length + slashes.length > 0, list = useRef<HTMLDivElement>(null);
  // It ends below the header, however little a keyboard leaves of the page.
  useLayoutEffect(() => {
    const el = list.current, comp = el?.parentElement, head = el?.closest('section')?.querySelector('.hd');
    if (!el || !comp || !head) return;
    const fit = () => { el.style.maxHeight = `${Math.max(LOWEST, Math.min(HIGHEST, comp.getBoundingClientRect().top - head.getBoundingClientRect().bottom - 16))}px`; };
    const seen = new ResizeObserver(fit);
    fit(); seen.observe(comp); seen.observe(document.body);
    return () => seen.disconnect();
  }, [offering]);
  // Only when another one is chosen: whoever scrolls the list keeps their place while the chat goes on.
  useLayoutEffect(() => { list.current?.querySelector('[data-highlighted]')?.scrollIntoView({block: 'nearest'}); }, [call?.at, call?.find]);
  // A press elsewhere closes it. Losing the cursor does not: a phone takes that away between the touch and the click on a name.
  useEffect(() => {
    if (!offering) return;
    const away = (e: PointerEvent) => { if (!list.current?.parentElement?.contains(e.target as Node)) setCall(null); };
    document.addEventListener('pointerdown', away, true);
    return () => document.removeEventListener('pointerdown', away, true);
  }, [offering]);

  useImperativeHandle(handle, () => ({focus: () => {
    const el = box.current;
    if (!el) return;
    el.focus();
    const end = el.value.length;
    el.setSelectionRange(end, end);
  }}));
  // One line high while empty, then as high as its text.
  useLayoutEffect(() => { const el = box.current; if (!el) return; el.style.height = '34px'; const tall = text ? el.scrollHeight : 34; el.style.height = `${Math.min(tall, 200)}px`; el.style.overflowY = tall > 200 ? 'auto' : 'hidden'; }, [text]);

  const write = (value: string, caret?: number) => {
    const put = () => setDraft(chat.id, {text: value, quote: draft?.quote});
    if (caret === undefined) { put(); return; }
    flushSync(put);   // at once: a key pressed right after belongs behind what was put in
    box.current?.focus();
    box.current?.setSelectionRange(caret, caret);
  };
  const look = (value: string, caret: number) => {
    const before = value.slice(0, caret), found = group ? /(?:^|[^\w])@([^\s@]*)$/.exec(before) : null;
    // A command comes first in a message; in a group behind the Bot of mine that is to do it.
    const slash = /^\s*(?:@(.+?)\s+)?\/(\S*)$/.exec(before), whom = group ? members.find(m => m.bot && !m.of && m.name === slash?.[1])?.id : slash?.[1] ? undefined : bot?.id;
    if (slash && whom && s.bots[whom]) { setCall({from: caret - slash[2].length - 1, find: slash[2], at: 0, bot: whom}); return; }
    setCall(found ? {from: caret - found[1].length - 1, find: found[1], at: 0} : null);
  };
  const pick = (name: string) => {
    const from = call?.from ?? text.length, to = call ? from + 1 + call.find.length : text.length, put = `${from && !/\s$/.test(text.slice(0, from)) ? ' ' : ''}@${name} `;
    write(text.slice(0, from) + put + text.slice(to), from + put.length);
    setCall(null);
  };
  const choose = (o: Offer) => {
    setCall(null);
    if (!call) return;
    const rest = text.slice(call.from + 1 + call.find.length);
    if (o.on) { write(text.slice(0, call.from) + rest.trimStart()); o.on(); return; }
    const put = `/${o.name} `;
    write(text.slice(0, call.from) + put + rest.trimStart(), call.from + put.length);
  };
  const ready = Boolean(text.trim() || files.length) && files.every(f => f.done) && !busy;
  const go = () => {
    if (!ready) { if (files.some(f => !f.done)) notify('附件上传中，请稍后发送'); return; }
    const ours = files.length ? undefined : oursIn(commands, text);
    if (ours) { setDraft(chat.id, null); setCall(null); ours.on?.(); return; }
    void run(async () => {
      send({chat: chat.id, text: aloud(text, members).trim(), mentions: called, quote: draft?.quote, files: takeAttached(chat.id)});
      setDraft(chat.id, null);
      setCall(null);
    });
  };
  const key = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing || event.keyCode === 229) return;   // Enter still belongs to the input method
    if (call && offering) {
      const count = open.length + slashes.length;
      const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
      if (step && count) { event.preventDefault(); setCall({...call, at: (call.at + step + count) % count}); return; }
      if (count && (event.key === 'Enter' || event.key === 'Tab')) { event.preventDefault(); if (call.bot) choose(slashes[call.at] ?? slashes[0]); else pick((open[call.at] ?? open[0]).said); return; }
      if (event.key === 'Escape') { event.preventDefault(); setCall(null); return; }
    }
    if (event.key === 'Enter' && !event.shiftKey && !touch()) { event.preventDefault(); go(); }
  };

  const offer = (m: (typeof members)[number], k = open.indexOf(m)) => (
    <button type="button" key={m.id} role="option" aria-disabled={m.shut || undefined} aria-selected={k === call?.at} data-highlighted={k === call?.at ? '' : undefined} className={`mi w-full flex-none ${m.shut ? 'text-ink3' : ''}`} onMouseDown={stay} onClick={() => { if (!m.shut) pick(m.said); }}>
      <span className={`grid w-7 flex-none place-items-center ${m.shut ? 'opacity-40' : ''}`}>{m.of ? m.bot ? <BotIcon className="i" /> : <Users className="i" /> : <Face id={m.id} chat={chat} size={28} still />}</span><span className="cut flex-1">{m.name}</span>{m.of ? <span className="dim small flex-none">{m.of} {m.bot ? '个' : '人'}</span> : m.shut ? <span className="small flex-none">暂不支持</span> : null}
    </button>
  );
  const slash = (o: Offer, k: number) => (
    <Fragment key={`${o.group}/${o.name}`}>
      {slashes[k - 1]?.group === o.group ? null : <div className="dim small px-2.5 pt-2 pb-1">{o.group}</div>}
      <button type="button" role="option" aria-selected={k === call?.at} data-highlighted={k === call?.at ? '' : undefined} className="mi w-full flex-none" onMouseDown={stay} onClick={() => choose(o)}>
        <o.icon className="i" /><span className="cut max-w-[60%] flex-none">/{o.name}</span><span className="dim cut small flex-1 text-right">{o.about}</span>
      </button>
    </Fragment>
  );
  const idle = !text.trim() && !files.length, speaks = canRecord(), mic = idle && !words && speaks;
  const {now: holding, hold, wasHeld} = useHold(chat.id, {
    begun: () => { const quote = useStore.getState().drafts[chat.id]?.quote; if (quote) setDraft(chat.id, {text}); return quote; },
    kept: (recording, why) => { if (!words) setRecording({recording, why}); },
  });
  // Once the keyboard is there, holding means pasting, as everywhere on a phone.
  const sayable = touch() && s.speech && speaks && idle && !writing, says = group ? '发消息、@ 成员，或按住说话' : '发消息，或按住说话';
  return (
    <div className="comp">
      {holding ? <HoldBar now={holding} /> : null}
      {offering ? (
        <div ref={list} className={`menu absolute bottom-full left-0 z-10 mb-2 flex! ${call?.bot ? 'w-full max-w-[460px]' : ''} flex-col overflow-hidden!`} role="listbox">
          <div className="min-h-0 overflow-y-auto">{shown.map(m => (m.of ? null : offer(m)))}{slashes.map(slash)}</div>
          {shown.map(m => (m.of ? offer(m) : null))}
        </div>
      ) : null}
      {draft?.quote ? <div className="flex items-center gap-1 pl-2"><div className="quote mb-0! min-w-0 flex-1"><span>{quoteText(s, draft.quote, chat)}</span></div><Ic icon={X} label="取消引用" onClick={() => setDraft(chat.id, {text})} /></div> : null}
      {files.length ? (
        <div className="flex flex-wrap gap-2 p-1.5">
          {files.map(f => (
            <Removable key={f.key} label={`移除 ${f.name}`} onRemove={() => detach(chat.id, f.key)}><Picked file={f} all={files} /></Removable>
          ))}
        </div>
      ) : null}
      {recording ? <RecordBar chat={chat.id} given={recording === true ? undefined : recording} done={file => { setRecording(null); if (file) send({chat: chat.id, text: '', mentions: [], quote: draft?.quote, files: [file]}); if (file && draft?.quote) setDraft(chat.id, {text}); }} /> : <div className="l1">
        {words ? <span className="w-2.5" /> : <Menu align="start" side="top" trigger={<Ic icon={Plus} label="添加" />} items={() => [
          touch() && {icon: Image, label: '相册', on: () => void pickFiles({accept: 'image/*'}).then(list => attach(chat.id, list))}, touch() && {icon: Camera, label: '拍照', on: () => void pickFiles({accept: 'image/*', camera: true, many: false}).then(list => attach(chat.id, list))},
          {icon: FileIcon, label: touch() ? '文件' : '图片或文件', on: () => void pickFiles().then(list => attach(chat.id, list))},
          {icon: Smile, label: '表情', on: () => openStickers(chat.id)},
          bot && {icon: MessageSquarePlus, label: '新话题', on: () => void openTopic(chat, goTo)},
        ]} />}
        <div className="write"><div ref={ghost} className="ghost" aria-hidden="true">{pieces.map(p => (isChip(p) ? <mark key={p.from}>{p.text}</mark> : p.text))}{'\u200b'}</div><textarea ref={box} id={`say-${chat.id}`} rows={1} value={text} placeholder={sayable ? says : group ? '发消息，可 @ 成员' : '发消息'} aria-label="发消息" enterKeyHint={touch() ? 'enter' : 'send'}
          onScroll={e => { if (ghost.current) ghost.current.scrollTop = e.currentTarget.scrollTop; }}
          onChange={e => { const {value, selectionStart: caret} = e.target, cut = cutWhole(text, value, caret, pieces.filter(isChip)); if (cut) { write(cut.text, cut.caret); setCall(null); } else { write(value); look(value, caret); } }} onSelect={e => { if (call) look(text, e.currentTarget.selectionStart); }} onFocus={() => setWriting(true)} onBlur={e => { setWriting(false); if (e.relatedTarget && !list.current?.contains(e.relatedTarget)) setCall(null); }} onKeyDown={key}
          onPaste={e => { const list = [...e.clipboardData.files]; if (list.length && !words) { e.preventDefault(); attach(chat.id, list); } }} />
          {sayable ? <label htmlFor={`say-${chat.id}`} className="hold absolute inset-0" {...hold('words')} onClick={e => { if (wasHeld()) e.preventDefault(); }} /> : null}</div>
        {mic ? <Ic icon={Mic} label="语音" className="hold" {...hold('voice')} onClick={() => { if (!wasHeld()) setRecording(true); }} /> : null}
        {working && idle
          ? <Ic icon={Square} label="停止" kind="plain" className="stop [&_.i]:size-[13px]! [&_.i]:fill-current" disabled={working.stop_requested} onClick={() => void attempt(api('POST', `/runs/${working.id}/stop`))} />
          : mic ? null
          : <Ic icon={ArrowUp} label="发送" kind="plain" className={ready ? 'send' : 'text-ink3!'} onMouseDown={stay} onClick={go} />}
      </div>}
    </div>
  );
});

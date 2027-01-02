import {lazy, memo, Suspense, useMemo} from 'react';
import {useNavigate} from 'react-router-dom';
import {api} from '@/api';
import type {Message, Plan} from '@/protocol';
import {acts} from '@/sync/deeds';
import {active, FAILED, lastRunOf, nameOf, openOffers, stateOf, whyOf} from '@/sync/select';
import {MadeByRun} from '@/panel/Made';
import {useStore, type Chat} from '@/sync/store';
import {BotFace} from '@/ui/Face';
import {attempt, openPopup, Popup, useBusy} from '@/ui/popups';
import {cn} from '@/lib/utils';
import {told} from './answer';
import {answered, AskCard} from './AskCard';
import {Avatar, openProfile} from './avatar';
import {Behind} from './Behind';
import {useCallable} from './chips';
import {Files, openMachineFile} from './files';
import type {Calls} from './Markdown';
import {Saved} from '@/memory/Used';
import {OfferCard} from './Offers';
import {LetterCard} from './Letter';
import {chatty, partsOf, sayings, type Reply} from './rows';
import {backgroundOf} from './steps';
import {TaskCard} from './TaskCard';
import {useMotion, WaitingLine} from './waiting';

// Loaded with the first page anyway, but it does not hold up the list of chats.
const loadMarkdown = () => import('./Markdown'), Markdown = lazy(loadMarkdown);
void loadMarkdown();

/** A reply: a card about the work and the files when it did more than talk, what it says, and under that what it needs from someone. */
export const BotMessage = memo(function BotMessage({chat, message, reply, next, lead, onFace}: {chat: Chat; message: Message; reply?: Reply; next: boolean; lead: boolean; onFace: () => void}) {
  const id = message.sender_id ?? '', bot = chat.bots[id], name = useStore(s => nameOf(s, id, chat));
  const run = reply?.run, live = Boolean(run && reply?.last && active(run)), mood = useStore(s => (bot && live ? stateOf(s, bot, chat).mood : 'idle'));
  const parts = useMemo(() => (reply ? partsOf(reply) : []), [reply]), did = acts(parts);
  const plan = reply?.last ? (reply.parts?.findLast(p => p.body.kind === 'plan')?.body as Plan | undefined) : undefined;
  // On the way it said things about the work: they stand in the card, with the steps.
  const {answer, remarks} = useMemo(() => told(parts, live), [parts, live]);
  const text = answer || (remarks.length ? '' : message.parts.flatMap(p => (p.kind === 'text' ? [p.text] : [])).join('\n\n'));
  const onFile = useMemo(() => (path: string, line?: number) => openMachineFile(chat.id, id, path, {line}), [chat.id, id]);
  const me = useStore(s => s.me?.id), go = useNavigate(), others = useMemo(() => (chat.kind === 'group' ? Object.keys(chat.members).filter(m => m !== id) : []), [chat.kind, chat.members, id]), people = useCallable(chat, others);
  const calls = useMemo(() => ({people, me, open: (who: string) => openProfile(chat.id, who, undefined, go)}), [people, me, chat.id, go]);
  const asks = parts.flatMap(({pos, body}) => (body.kind === 'ask' ? [{pos, ask: body}] : [])), open = live ? asks.filter(a => !a.ask.closed && !a.ask.answer) : [];
  const proposals = useStore(s => s.chats[chat.id]?.proposals ?? chat.proposals), offers = useStore(s => s.chats[chat.id]?.offers ?? chat.offers), proposed = run && reply?.last ? openOffers({proposals, offers}, run.id) : [];
  const letter = message.parts.find(p => p.kind === 'letter'), whole = did || asks.length > 0;
  // Until something of it can be read.
  const motion = useMotion(run?.created_at ?? 0), waits = live && mood === 'work' && !run?.stop_requested && (!text || (chatty(text) && !whole));
  // Work that is under way has its own card, and of a computer that is off nobody knows.
  const behind = useStore(s => (run && reply?.last && !live && bot && lastRunOf(chat, id)?.id === run.id && stateOf(s, bot, chat).mood !== 'off' ? chat.slots[id]?.behind : undefined));
  const notices = parts.filter(p => p.body.kind === 'notice' && p.body.code !== 'compacted');
  return (
    <div className={cn('m talks', next && 'next')}>
      {next ? <span className="w-8 flex-none" /> : <Avatar name={name} onClick={onFace}><BotFace shape={bot?.shape ?? 0} color={bot?.color ?? 9} mood={mood} move={waits ? motion : undefined} still={!live} size={32} /></Avatar>}
      <div className="mb">
        {chat.kind === 'group' && !next ? <span className="who" data-hold="who">{name}{lead ? <span className="tagged">负责人</span> : null}</span> : null}
        {run && did ? <TaskCard chat={chat} run={run} parts={parts} remarks={remarks} say={said => <Written text={said} live={live} onFile={onFile} calls={calls} />} plan={plan} last={Boolean(reply?.last)} offline={live && mood === 'off'} asking={open.length > 0} /> : null}
        {letter ? <LetterCard letter={letter} message={message.id} text={text} live={live} /> : <Said text={text} live={live} quiet={did || open.length > 0} whole={whole} began={run?.created_at ?? 0} away={mood === 'off'} stopping={Boolean(run?.stop_requested)} onFile={onFile} calls={calls} />}
        <Files parts={message.parts} />
        {parts.map(({pos, body}) => (body.kind === 'notice' && body.code !== 'compacted' ? <div key={pos} className="small warn">{body.text}</div>
          : body.kind === 'ask' && body.about === 'question' && (body.closed || body.answer) ? <div key={pos} className="small dim">{answered(body)}</div> : null))}
        {open.map(({pos, ask}, k) => <AskCard key={pos} run={run!.id} pos={pos} ask={ask} decider={run!.decider_id} n={open.length > 1 ? `第 ${k + 1} 个，共 ${open.length} 个` : undefined} />)}
        {run && reply?.last ? <MadeByRun chat={chat} run={run.id} /> : null}
        {proposed.map(p => <OfferCard key={p.id} chat={chat} offer={p} />)}
        {run && !live && reply?.last && !run.yields ? <Ended chat={chat.id} bot={id} run={run.id} state={run.state} reason={run.reason} detail={run.detail} mine={bot && !bot.archived && !backgroundOf(parts)} said={Boolean(text) || notices.length > 0 || message.parts.some(p => p.kind === 'file')} did={did} /> : null}
        {run && !did && !live && reply?.last ? <Saved chat={chat} run={run.id} /> : null}
        {behind?.length ? <Behind tasks={behind} /> : null}
      </div>
    </div>
  );
});

/** What it says. While it writes something short nobody knows yet whether that is small talk or the beginning of an answer:
 *  it is shown when that is clear, so that nothing shown is ever put together or taken apart. What a question or a step comes after
 *  is finished, however short, and stays one message (`whole`). */
function Said({text, live, quiet, whole, began, away, stopping, onFile, calls}: {text: string; live: boolean; quiet: boolean; whole: boolean; began: number; away: boolean; stopping: boolean; onFile: (path: string, line?: number) => void; calls: Calls}) {
  const talk = useMemo(() => chatty(text), [text]), all = useMemo(() => (whole ? [text.trim()].filter(Boolean) : sayings(text)), [text, whole]), shown = live && talk && !whole ? [] : all, more = live && !quiet && !shown.length;
  return (
    <>
      {shown.map((said, k) => <div key={k} className={cn('bub', !talk && 'doc', k === shown.length - 1 && 'l')}><Written text={said} live={live} onFile={onFile} calls={calls} /></div>)}
      {more ? <div className="bub l text-ink2!">{away ? (stopping ? '已请求停止，恢复连接后生效' : '暂时离线，恢复后继续回复') : stopping ? '正在停止…' : text.trim() ? '正在输入…' : <WaitingLine began={began} />}</div> : null}
    </>
  );
}

export const Written = (p: {text: string; live?: boolean; onFile?: (path: string, line?: number) => void; calls?: Calls}) => <Suspense fallback={<div className="say whitespace-pre-wrap">{p.text}</div>}><Markdown {...p} /></Suspense>;

function Ended({chat, bot, run, state, reason, detail, mine, said, did}: {chat: string; bot: string; run: string; state: string; reason?: string; detail?: string; mine: boolean; said: boolean; did: boolean}) {
  const [busy, start] = useBusy(), last = useStore(s => lastRunOf(s.chats[chat], bot)?.id === run);
  if (state === 'done') return said ? null : <div className="dim">已完成，无回复内容</div>;
  // Once the talk went on there is nothing to repeat.
  const again = mine && last ? <button type="button" className="tap" disabled={busy} onClick={() => void start(() => attempt(api('POST', `/runs/${run}/again`)))}>{state === 'stopped' ? '重新生成' : '重试'}</button> : null;
  if (reason === 'no_room') return <div className="dim">{whyOf(reason)}</div>;
  if (state === 'stopped') return <div className="act min-h-8">已停止{again}</div>;
  const why = state === 'unknown' ? '电脑断开时间过长，无法确认结果。已执行的操作不会自动重复。' : whyOf(reason);
  return (
    <div className="act min-h-8">{did ? '任务中断，未完成的内容已保留' : FAILED}{again}
      <button type="button" className="tap" onClick={() => openPopup(<Popup title={did ? '中断的原因' : '无法回复的原因'} width={640}><p className="pb-3">{why}</p>{detail ? <div className="box mb-3"><div className="code">{detail}</div></div> : null}</Popup>)}>查看原因</button></div>
  );
}

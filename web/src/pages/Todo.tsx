import {useNavigate} from 'react-router-dom';
import {api} from '@/api';
import {AskCard, Permission, plainAsk} from '@/chat/AskCard';
import {OfferCard} from '@/chat/Offers';
import {when} from '@/lib/time';
import {placeName, useOverview} from '@/memory/load';
import type {Ability, Memory} from '@/protocol';
import {askTitle, chatName, isTopic, nameOf, topicName, useOffered, useProposed, useWaiting, type S, type Waiting} from '@/sync/select';
import {useStore} from '@/sync/store';
import {BotFace, Face} from '@/ui/Face';
import {Btn, Card, Row} from '@/ui/parts';
import {attempt, useBusy} from '@/ui/popups';

// What waits for me, from all chats: on a page of its own, and beside the list when no chat is open.

/** Which of the chats, when the name of the Bot does not say it. */
const placeIn = (s: S, w: Pick<Waiting, 'chat'>) => (w.chat.kind === 'group' ? chatName(s, w.chat) : isTopic(s, w.chat) || w.chat.title ? topicName(w.chat) : '');

/** `brief`: what fits on one row is answered there. */
export function Todo({brief}: {brief?: boolean}) {
  const s = useStore(), waiting = useWaiting(), offered = useOffered(), proposed = useProposed(), {data} = useOverview();
  const rows = brief ? waiting.filter(w => plainAsk(w.ask)) : [], cards = waiting.filter(w => !rows.includes(w));
  return (
    <div className="todo flex flex-col gap-4">
      {rows.length ? <Card inset={62}>{rows.map(w => <OneRow key={`${w.run.id} ${w.pos}`} w={w} />)}</Card> : null}
      {cards.map(w => { const {chat, run, pos, ask} = w, bot = chat.bots[run.bot_id], question = ask.about === 'question'; return (
        <AskCard key={`${run.id} ${pos}`} run={run.id} pos={pos} ask={ask} decider={run.decider_id} head={
          <Row chev to={`/chat/${chat.id}`} lead={<BotFace shape={bot?.shape ?? 0} color={bot?.color ?? 0} mood="wait" size={40} />} t={nameOf(s, run.bot_id, chat)} sub={[question ? '' : askTitle(ask), placeIn(s, w)].filter(Boolean).join('，')} right={when(run.created_at)} />
        } />
      ); })}
      {offered.map(o => <OfferCard key={o.offer.id} chat={o.chat} offer={o.offer} head={
        <Row chev to={`/chat/${o.chat.id}`} lead={<Face id={o.run.bot_id} chat={o.chat} size={40} still />} t={nameOf(s, o.run.bot_id, o.chat)} sub={placeIn(s, o) || undefined} right={when(o.run.created_at)} />
      } />)}
      {proposed.map(a => <Offered key={a.id} ability={a} />)}
      {data?.pending.map(m => <Noted key={m.id} m={m} />)}
    </div>
  );
}
function OneRow({w}: {w: Waiting}) {
  const s = useStore(), {chat, run, pos, ask} = w, bot = chat.bots[run.bot_id], [busy, start] = useBusy();
  return <Row wrap to={`/chat/${chat.id}`} lead={<BotFace shape={bot?.shape ?? 0} color={bot?.color ?? 0} mood="wait" size={40} />} t={[nameOf(s, run.bot_id, chat), placeIn(s, w)].filter(Boolean).join('，')} sub={<span className="font-mono text-[12.5px]">{ask.detail || ask.title}</span>}
    right={<Permission small ask={ask} busy={busy} answer={value => start(() => attempt(api('POST', `/runs/${run.id}/answers/${pos}`, value)))} />} />;
}
function Offered({ability: a}: {ability: Ability}) {
  const s = useStore(), go = useNavigate(), [busy, run] = useBusy();
  return (
    <section className="ask" aria-label={a.name}>
      <Row lead={<Face id={a.proposed_by ?? ''} size={40} still />} t={nameOf(s, a.proposed_by)} sub="添加到能力包" />
      <p className="asked">{a.name}</p>
      <div className="pairbtn"><Btn disabled={busy} onClick={() => void run(() => attempt(api('DELETE', `/abilities/${a.id}`)))}>拒绝</Btn><Btn kind="main" onClick={() => go(`/me/abilities/${a.id}`)}>查看</Btn></div>
    </section>
  );
}
function Noted({m}: {m: Memory}) {
  const s = useStore(), [busy, run] = useBusy(), chat = m.source.chat_id ? s.chats[m.source.chat_id] : undefined;
  return (
    <section className="ask" aria-label={m.text}>
      <Row lead={<Face id={m.by_id} chat={chat} size={40} still />} t={nameOf(s, m.by_id, chat)} sub={`添加到${placeName(s, m)}`} />
      <p className="asked">{m.text}</p>
      <div className="pairbtn"><Btn disabled={busy} onClick={() => void run(() => attempt(api('DELETE', `/memories/${m.id}`)))}>拒绝</Btn><Btn kind="main" disabled={busy} onClick={() => void run(() => attempt(api('POST', `/memories/${m.id}/confirm`)))}>添加</Btn></div>
    </section>
  );
}

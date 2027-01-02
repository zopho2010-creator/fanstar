import {useMemo, useState, type ReactNode} from 'react';
import {ArrowRight, Users} from 'lucide-react';
import {api} from '@/api';
import {accountName, SetupRows, type Setup} from '@/pages/BotForm';
import {editGroup} from '@/pages/NewGroup';
import type {Bot, BotOffer, GroupOffer, MessageOffer, Offer, Proposal} from '@/protocol';
import {effortName, inside, isTopic, modelsOf, nameOf, partsText, rowName, topicName, unmarked, type S} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {BotFace, ChatFace, Face} from '@/ui/Face';
import {Btn, Sq} from '@/ui/parts';
import {attempt, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {HandoverProposal} from './Handover';
import {Proposed} from './Proposed';

// What a Bot would do outside this chat in my name: nothing of it happens before I agree.

const accept = (offer: Offer, done: string, what: object = {}) => attempt(api('POST', `/proposals/${offer.id}/accept`, {what}), done);

/** `head`: among what waits for me it says where it comes from. */
export const OfferCard = ({chat, offer, head}: {chat: Chat; offer: Offer | Proposal; head?: ReactNode}) => ('what' in offer ? <InMyName chat={chat} offer={offer} head={head} /> : <HandoverProposal chat={chat} proposal={offer} head={head} />);
function InMyName({chat, offer, head}: {chat: Chat; offer: Offer; head?: ReactNode}) {
  const [busy, start] = useBusy();
  const ignore = () => void start(() => attempt(api('POST', `/proposals/${offer.id}/ignore`)));
  const shared = {head, busy, ignore, agree: (done: string) => () => void start(() => accept(offer, done))};
  if (offer.kind === 'message') return <MessageCard {...shared} chat={chat} offer={offer} />;
  if (offer.kind === 'group') return <GroupCard {...shared} offer={offer} />;
  return offer.kind === 'bot' ? <BotCard {...shared} offer={offer} /> : null;   // of a kind this page does not know yet
}
interface Shared<T> { offer: T; head?: ReactNode; busy: boolean; ignore: () => void; agree: (done: string) => () => void }

/** What is passed on, in one line. */
const passedText = (s: S, chat: Chat, ids: string[]) => {
  const one = ids.length === 1 ? chat.messages.find(m => m.id === ids[0]) : undefined;
  return one ? unmarked(partsText(s, one.parts, chat)) : ids.length > 1 ? `${ids.length} 条消息，合并为聊天记录` : '1 条消息';
};
function Goal({what, size}: {what: MessageOffer['what']; size: number}) {
  const to = useStore(s => s.chats[what.chat ?? '']);
  return to ? <ChatFace chat={to} size={size} /> : <Face id={what.user ?? ''} size={size} still />;
}
function MessageCard({chat, offer, head, busy, ignore, agree}: Shared<MessageOffer> & {chat: Chat}) {
  const s = useStore(), {what} = offer, to = s.chats[what.chat ?? ''], members = to?.kind === 'group' ? inside(to) : [], bots = members.filter(m => m.kind === 'bot').length;
  const name = to ? isTopic(s, to) ? topicName(to) : rowName(s, to) : what.name;
  const sub = members.length ? [`${members.length - bots} 人`, bots ? `${bots} 个 Bot` : ''].filter(Boolean).join('，') : undefined;
  return (
    <Proposed head={head} lead={<Goal what={what} size={36} />} title={`发送到“${name}”`} sub={sub} yes="发送" busy={busy} accept={agree('已发送')} ignore={ignore} edit={() => openPopup(<EditMessage chat={chat} offer={offer} name={name} />)}>
      {what.messages.length ? <div className="box mt-2.5 line-clamp-3 px-3 py-2 text-[14px] text-ink2">{passedText(s, chat, what.messages)}</div> : null}
      {what.text ? <p className="mt-2.5 max-h-[240px] overflow-y-auto whitespace-pre-wrap">{what.text}</p> : null}
    </Proposed>
  );
}
function EditMessage({chat, offer, name}: {chat: Chat; offer: MessageOffer; name: string}) {
  const s = useStore(), close = useClose(), [busy, start] = useBusy(), [text, setText] = useState(offer.what.text), passed = offer.what.messages;
  const send = () => void start(async () => { if (await accept(offer, '已发送', {text: text.trim()})) close(); });
  return (
    <Popup title={`发送到“${name}”`} action={<Btn kind="main" disabled={busy || (!text.trim() && !passed.length)} onClick={send}>发送</Btn>}>
      <div className="flex flex-col gap-2.5 pb-2">
        {passed.length ? <div className="box line-clamp-3 px-3 py-2 text-[14px] text-ink2">{passedText(s, chat, passed)}</div> : null}
        <textarea className="field" rows={6} maxLength={8000} value={text} onChange={e => setText(e.target.value)} aria-label="消息内容" />
      </div>
    </Popup>
  );
}

function GroupCard({offer, head, busy, ignore, agree}: Shared<GroupOffer>) {
  const s = useStore(), {title, users, bots} = offer.what, count = [users.length ? `${users.length} 位好友` : '', bots.length ? `${bots.length} 个 Bot` : ''].filter(Boolean).join('、');
  const edit = () => editGroup({title, picked: [...users, ...bots], send: what => accept(offer, '已创建', what)});
  return (
    <Proposed head={head} lead={<Sq icon={Users} />} title={`创建群聊“${title}”`} sub={`邀请 ${count}`} yes="创建" busy={busy} accept={agree('已创建')} ignore={ignore} edit={edit}>
      <div className="mt-3 flex flex-wrap gap-3.5 px-1">{[...users, ...bots].map(id => <span key={id} className="flex w-13 flex-none flex-col items-center gap-1 text-[12px]"><Face id={id} size={36} still /><span className="cut max-w-full">{nameOf(s, id)}</span></span>)}</div>
    </Proposed>
  );
}

/** What the Bot has now and what it would have, in the words its settings use. */
function differences(s: S, bot: Bot, what: BotOffer['what']) {
  const own = [...Object.values(s.machines), ...Object.values(s.shared)].find(m => m.id === bot.machine_id)?.harnesses.find(h => h.id === bot.harness), from = s.apis[bot.api_id ?? ''];
  const models = bot.api_id ? from ? modelsOf(from) : [] : own?.models ?? [], model = (id: string | null | undefined) => models.find(m => m.id === id)?.name ?? id ?? '默认';
  const account = (id: string | null | undefined) => { const a = own?.accounts?.find(x => x.id === (id ?? '')); return a ? accountName(a) : '电脑默认登录'; };
  const effort = (id: string | null | undefined) => (id ? effortName(own?.efforts.find(e => e.id === id) ?? {id, name: id}) : '默认');
  return [
    what.name === undefined ? null : {t: '名称', from: bot.name, to: what.name},
    what.persona === undefined ? null : {t: '人设', from: bot.persona || '未填写', to: what.persona || '未填写', long: true},
    what.account === undefined ? null : {t: '账户', from: account(bot.account), to: account(what.account)},
    what.model === undefined ? null : {t: '模型', from: model(bot.model ?? own?.model), to: model(what.model)},
    what.effort === undefined ? null : {t: '推理强度', from: effort(bot.effort ?? own?.effort), to: effort(what.effort)},
  ].filter(x => x !== null);
}
function BotCard({offer, head, busy, ignore, agree}: Shared<BotOffer>) {
  const s = useStore(), {what} = offer, bot = s.bots[what.id], list = useMemo(() => (bot ? differences(s, bot, what) : []), [s, bot, what]), there = Boolean(bot && !bot.deleted && !bot.archived);
  return (
    <Proposed head={head} lead={<BotFace shape={bot?.shape ?? 0} color={bot?.color ?? 9} size={36} still />} title={`修改“${nameOf(s, what.id)}”`} sub={there ? '下一次回复起生效' : '该 Bot 已归档或删除'} yes="修改" ready={there} busy={busy} accept={agree('已修改')} ignore={ignore} edit={() => { if (there) openPopup(<EditBot offer={offer} bot={bot} />); }}>
      {list.map(d => (
        <div key={d.t} className="mt-2.5 px-1">
          <div className="dim small">{d.t}</div>
          {d.long ? <><p className="dim! line-clamp-2 whitespace-pre-wrap">{d.from}</p><p className="mt-1 max-h-[200px] overflow-y-auto whitespace-pre-wrap text-ink!">{d.to}</p></>
            : <div className="mt-0.5 flex flex-wrap items-center gap-x-2 text-[15px]"><span className="dim">{d.from}</span><ArrowRight className="size-3.5 flex-none text-ink3" aria-label="改为" /><span>{d.to}</span></div>}
        </div>
      ))}
    </Proposed>
  );
}
function EditBot({offer, bot}: {offer: BotOffer; bot: Bot}) {
  const {what} = offer, close = useClose(), [busy, start] = useBusy();
  const [name, setName] = useState(what.name ?? bot.name), [persona, setPersona] = useState(what.persona ?? bot.persona);
  const [setup, setSetup] = useState<Setup>({...bot, model: what.model ?? bot.model, effort: what.effort ?? bot.effort, account: what.account ?? bot.account});
  // What was proposed and put back again is said too, else the proposal would stand.
  const now = {name: name.trim(), persona: persona.trim(), model: setup.model, effort: setup.effort, account: setup.account ?? ''}, before = {name: bot.name, persona: bot.persona, model: bot.model, effort: bot.effort, account: bot.account ?? ''};
  const keys = (Object.keys(now) as Array<keyof typeof now>).filter(key => now[key] !== before[key]);
  const dropped = Object.fromEntries((Object.keys(now) as Array<keyof typeof now>).filter(key => !keys.includes(key) && what[key] !== undefined).map(key => [key, null]));
  const save = () => void start(async () => { if (await accept(offer, '已修改', {...dropped, ...Object.fromEntries(keys.map(key => [key, now[key]]))})) close(); });
  return (
    <Popup title={`修改“${bot.name}”`} action={<Btn kind="main" disabled={busy || !now.name || !keys.length} onClick={save}>修改</Btn>}>
      <div className="flex flex-col gap-3 pb-2">
        <div><div className="dim small px-2 pb-1.5">名称</div><input className="field" value={name} maxLength={40} onChange={e => setName(e.target.value)} aria-label="名称" /></div>
        <div><div className="dim small px-2 pb-1.5">人设</div><textarea className="field" rows={5} maxLength={4000} value={persona} onChange={e => setPersona(e.target.value)} aria-label="人设" /></div>
        <SetupRows tuning setup={setup} change={what => setSetup(old => ({...old, ...what}))} />
      </div>
    </Popup>
  );
}

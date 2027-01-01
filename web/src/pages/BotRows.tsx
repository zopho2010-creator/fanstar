import type {ReactNode} from 'react';
import {useNavigate} from 'react-router-dom';
import {api} from '@/api';
import {Quiet} from '@/chat/Quiet';
import type {Bot} from '@/protocol';
import {chatName, directWith, findBot, inside, nameOf, topicsOf, useBotState} from '@/sync/select';
import {useStore} from '@/sync/store';
import {BotFace, ChatFace} from '@/ui/Face';
import {Card, Editable, FaceEdit, Gap, Hero, Row, Toggle} from '@/ui/parts';
import {attempt, openPopup, Popup, useClose} from '@/ui/popups';
import {editPersona, pickFace, useRunText} from './BotForm';
import {renameBot} from './names';

const groupsOf = (s: Pick<ReturnType<typeof useStore.getState>, 'chats'>, id: string) => Object.values(s.chats).filter(c => c.kind === 'group' && inside(c).some(m => m.id === id));
export function GroupsRow({id, name = '所在群聊'}: {id: string; name?: string}) {
  const n = useStore(s => groupsOf(s, id).length);
  return n ? <Row s chev t={name} right={`${n} 个`} onClick={() => openPopup(<Groups id={id} name={name} />)} /> : null;
}
function Groups({id, name}: {id: string; name: string}) {
  const s = useStore(), go = useNavigate(), close = useClose();
  return <Popup title={name}><div className="pb-2"><Card inset={54}>{groupsOf(s, id).map(c => <Row s chev key={c.id} lead={<ChatFace chat={c} size={32} />} t={chatName(s, c)} onClick={() => { close(); go(`/chat/${c.id}`); }} />)}</Card></div></Popup>;
}

/** The face of a Bot of mine, changed where it stands. */
export function OwnFace({bot, size}: {bot: Bot; size: number}) {
  const {mood} = useBotState(bot);
  return <FaceEdit onClick={() => pickFace(bot, face => void attempt(api('PATCH', `/bots/${bot.id}`, {shape: face.shape, color: face.color})))}><BotFace shape={bot.shape} color={bot.color} mood={mood} size={size} /></FaceEdit>;
}
/** A Bot of mine at the top of its page and of the card beside its chat: face, name and persona can be changed in both. */
export function BotHead({bot, size = 88, note, children}: {bot: Bot; size?: number; note?: ReactNode; children?: ReactNode}) {
  return (
    <Hero face={<OwnFace bot={bot} size={size} />} title={bot.name} onTitle={() => renameBot(bot)} sub={<>
      <span className="block max-w-[420px] px-4 whitespace-pre-wrap"><Editable label="修改人设" onClick={() => editPersona(bot)}>{bot.persona || '填写人设'}</Editable></span>{note}
    </>}>{children}</Hero>
  );
}

/** What there is to know about a Bot of somebody else: the same beside its chat and on its page. */
export function OtherRows({id, guest}: {id: string; guest: boolean}) {
  const s = useStore(), bot = findBot(s, id);
  return bot ? (
    <Card>
      <Row s chev t="主人" right={nameOf(s, bot.owner_id)} to={`/person/${bot.owner_id}`} />
      {guest ? <Row s t="权限" right="仅对话" /> : null}
      {'pack' in bot && bot.pack ? <Row s t="能力包" right={bot.pack.name} /> : null}
      <GroupsRow id={id} name="共同群聊" />
    </Card>
  ) : null;
}

/** What there is to decide about a Bot of mine: the same beside its chat and on its page. */
export function BotRows({bot}: {bot: Bot}) {
  const s = useStore(), chat = directWith(s, bot.id), n = s.memory?.bots[bot.id] ?? 0, runs = useRunText(bot), topics = chat ? topicsOf(s, chat.id).length : 0;
  return (
    <>
      <Card>
        {topics ? <Row s chev t="话题" right={`${topics + 1} 个`} to={`/bot/${bot.id}/topics`} /> : null}
        <Row s chev t="记忆" right={n ? `${n} 条` : '暂无'} to={`/bot/${bot.id}/memory`} />
        <GroupsRow id={bot.id} />
      </Card>
      <Gap />
      <Card>
        <Row s chev t="能力包" right={s.packs[bot.pack_id ?? '']?.name ?? '未设置'} to={`/bot/${bot.id}/abilities`} />
        <Row s chev t="运行" right={runs} to={`/bot/${bot.id}/advanced`} />
      </Card>
      {bot.archived ? null : <><Gap /><Card>
        {chat ? <Quiet chat={chat} /> : null}
        <Row s t="加入他人群聊" right={<Toggle on={bot.joinable} label="加入他人群聊" onChange={joinable => attempt(api('PATCH', `/bots/${bot.id}`, {joinable}))} />} />
      </Card></>}
    </>
  );
}

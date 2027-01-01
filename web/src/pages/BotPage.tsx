import {useNavigate, useParams} from 'react-router-dom';
import {Archive, ArchiveRestore, Ellipsis, Trash2} from 'lucide-react';
import {api} from '@/api';
import {openDirect} from '@/chat/topics';
import type {Bot} from '@/protocol';
import {botOf, findBot, nameOf, stateOf, useBotState} from '@/sync/select';
import {useStore} from '@/sync/store';
import {BotFace} from '@/ui/Face';
import {Btn, Empty, Hero, Ic, Page} from '@/ui/parts';
import {ask, attempt, Menu, useBusy} from '@/ui/popups';
import {archiveBot} from './archiveBot';
import {BotHead, BotRows, OtherRows} from './BotRows';

export default function BotPage() {
  const {id = ''} = useParams(), own = useStore(s => s.bots[id]);
  return own && !own.deleted ? <Own key={id} bot={own} /> : <Other key={id} id={id} />;
}
/** To the chat with it, wherever one is. */
function useTalk(id: string) {
  const go = useNavigate(), [busy, run] = useBusy();
  const talk = () => run(() => openDirect(id, true, go));
  return [talk, busy] as const;
}
function Own({bot}: {bot: Bot}) {
  const s = useStore(), go = useNavigate(), state = useBotState(bot), [talk, busy] = useTalk(bot.id), path = `/bots/${bot.id}`, change = (what: object) => attempt(api('PATCH', path, what));
  const wrong = state.mood === 'off' && !bot.archived, past = Object.values(s.chats).find(c => c.kind === 'direct' && botOf(c)?.id === bot.id && c.messages.length);
  const remove = async () => {
    if (await ask({title: `删除 ${bot.name}？`, body: '进行中的任务将停止。历史聊天仅可查看，电脑上的文件不受影响。', yes: '删除'}) && await attempt(api('DELETE', path), '已删除')) go('/contacts', {replace: true});
  };
  return (
    <Page up="/contacts" right={<Menu trigger={<Ic icon={Ellipsis} label="更多" />} items={() => [
      bot.archived ? {icon: ArchiveRestore, label: '恢复', on: () => void change({archived: false})} : {icon: Archive, label: '归档', on: () => void archiveBot(bot)},
      {icon: Trash2, label: '删除', danger: true, on: () => void remove()},
    ]} />}>
      <BotHead bot={bot} note={wrong || bot.archived ? <span className="warn">{state.text}</span> : null}>
        {bot.archived ? <><Btn kind="main" onClick={() => void change({archived: false})}>恢复</Btn>{past ? <Btn onClick={() => go(`/chat/${past.id}`)}>聊天记录</Btn> : null}</> : <><Btn kind="main" disabled={busy} onClick={() => void talk()}>发消息</Btn></>}
      </BotHead>
      <BotRows bot={bot} />
    </Page>
  );
}

/** A Bot of someone else, met in a group or as the assistant of a friend. */
function Other({id}: {id: string}) {
  const s = useStore(), bot = findBot(s, id), guest = Object.values(s.chats).some(c => c.guest_until && c.bots[id]);
  if (!bot) return <Page up="/contacts"><Empty>未找到该 Bot</Empty></Page>;
  const state = stateOf(s, bot);
  return (
    <Page up="/contacts">
      <Hero face={<BotFace shape={bot.shape} color={bot.color} mood={state.mood} size={88} />} title={nameOf(s, id)} sub={state.mood === 'off' ? <span className="warn">{state.text}</span> : bot.duty} />
      <OtherRows id={id} guest={guest} />
    </Page>
  );
}

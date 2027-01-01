import {useState} from 'react';
import {ScrollText} from 'lucide-react';
import {api} from '@/api';
import type {Memory, Message} from '@/protocol';
import {botOf, botsIn} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {pickOne} from '@/ui/edit';
import {Face} from '@/ui/Face';
import {Btn, Card, Row, Sq, Toggle} from '@/ui/parts';
import {attempt, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {placeName} from './load';

interface Where { scope: Memory['scope']; place: string }
interface Start { where: Where; text?: string; message?: Message; chat?: Chat }
export const writeMemory = (start: Start) => { openPopup(<Write {...start} />); };
/** Where something of this chat can be kept: with my own Bots in it, or in what the group is for. */
function here(chat: Chat): Where[] {
  const s = useStore.getState(), own = botsIn(chat).filter(b => s.bots[b.id] && !b.archived);
  return chat.kind === 'group' ? [...own.map((b): Where => ({scope: 'member', place: `${chat.id}/${b.id}`})), ...(chat.owner_id === s.me?.id ? [{scope: 'intro', place: chat.id} as Where] : [])] : own.map(b => ({scope: 'bot', place: b.id}));
}
/** What somebody said, kept: usually where it was said. */
export function keepMessage(chat: Chat, message: Message, text: string) {
  const s = useStore.getState(), bot = botOf(chat), first = Object.values(s.bots).find(b => !b.deleted && !b.archived);
  writeMemory({where: bot && s.bots[bot.id] ? {scope: 'bot', place: bot.id} : here(chat)[0] ?? (first ? {scope: 'bot', place: first.id} : {scope: 'user', place: ''}), text: text.slice(0, 8000), message, chat});
}

function Write({where: first, text: said = '', message, chat: from}: Start) {
  const s = useStore(), close = useClose(), [busy, run] = useBusy(), [text, setText] = useState(said), [where, setWhere] = useState(first), [always, setAlways] = useState(false), kept = where.scope === 'bot' || where.scope === 'member';
  const save = () => void run(async () => {
    await attempt(api<{known: boolean; masked: boolean}>('POST', '/memories', {...where, text: text.trim(), message_id: message?.id, always: kept && always}).then(({known, masked}) => {
      notify(known ? '已有相同内容' : masked ? '已保存，密钥已隐藏' : '已保存', {tone: 'good'});
      close();
    }));
  });
  const chat = from ?? (first.scope === 'member' ? s.chats[first.place.split('/')[0]] : undefined);
  const list = [...(chat?.kind === 'group' ? here(chat) : []), ...Object.values(s.bots).filter(b => !b.deleted && !b.archived).map((b): Where => ({scope: 'bot', place: b.id})), {scope: 'user', place: ''} as Where];
  const lead = ({scope, place}: Where) => (scope === 'intro' ? <Sq icon={ScrollText} /> : <Face id={scope === 'user' ? s.me!.id : place.split('/').pop()!} size={32} still />);
  const places = () => pickOne({title: '保存位置', inset: 54, value: `${where.scope} ${where.place}`,
    list: list.map(w => ({value: `${w.scope} ${w.place}`, name: placeName(s, {scope: w.scope, place_id: w.place}), lead: lead(w)})),
    done: value => { const [scope, place] = value.split(' '); setWhere({scope: scope as Memory['scope'], place}); }});
  return (
    <Popup title={said ? '保存为记忆' : '添加记忆'} action={<Btn kind="main" disabled={!text.trim() || busy} onClick={save}>保存</Btn>}>
      <div className="flex flex-col gap-2.5 pb-2">
        <textarea className="field" rows={5} maxLength={8000} value={text} onChange={e => setText(e.target.value)} placeholder="例如：发布脚本在 tools/release 里" aria-label="内容" autoFocus={!said} />
        <Card>
          <Row s chev t="保存位置" right={placeName(s, {scope: where.scope, place_id: where.place})} onClick={places} />
          {kept ? <Row s t="始终生效" right={<Toggle on={always} label="始终生效" onChange={setAlways} />} /> : null}
        </Card>
      </div>
    </Popup>
  );
}

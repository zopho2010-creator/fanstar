import {useState, type ReactNode} from 'react';
import {Link} from 'react-router-dom';
import {Ellipsis, Minus, Plus, X} from 'lucide-react';
import {api} from '@/api';
import {addMembers} from '@/pages/NewGroup';
import {closedOf, crewOf, nameOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {Face} from '@/ui/Face';
import {Card, Empty, Ic, Row} from '@/ui/parts';
import {ask, attempt, openPopup, Popup} from '@/ui/popups';

const COLUMNS = 5, MOST = 2 * COLUMNS;

/** Who is in a group, oneself too. Two lines at first; what can be done comes last. */
export function Crew({chat}: {chat: Chat}) {
  const s = useStore(), [all, setAll] = useState(false), crew = crewOf(chat), closed = closedOf(s, chat), boss = !closed && chat.owner_id === s.me?.id;
  const room = MOST - Number(!closed) - Number(boss), shown = all || crew.length <= room ? crew : crew.slice(0, room - 1);
  const act = (icon: ReactNode, name: string, on: () => void) => <button type="button" className="tap" onClick={on}><span className="do">{icon}</span><span className="n">{name}</span></button>;
  return (
    <Card>
      <div className="crew">
        {shown.map(m => {
          const mark = m.id === chat.owner_id ? '群主' : m.id === chat.group?.coordinator_id ? '负责人' : '', me = m.id === s.me?.id, name = me ? '我' : nameOf(s, m.id, chat);
          return <Link key={m.id} to={me ? '/me/profile' : m.kind === 'bot' ? `/chat/${chat.id}/bot/${m.id}` : `/person/${m.id}`} aria-label={mark ? `${name}，${mark}` : name}><Face id={m.id} chat={chat} size={48} />{mark ? <span className="mark">{mark}</span> : null}<span className="n">{name}</span></Link>;
        })}
        {closed ? null : act(<Plus className="i" />, '添加', () => addMembers(chat.id))}
        {boss && crew.length > 1 ? act(<Minus className="i" />, '移出', () => { openPopup(<Remove id={chat.id} />); }) : null}
        {shown.length < crew.length ? act(<Ellipsis className="i" />, '全部成员', () => setAll(true)) : null}
      </div>
    </Card>
  );
}
function Remove({id}: {id: string}) {
  const s = useStore(), chat = s.chats[id], others = chat ? crewOf(chat).filter(m => m.id !== s.me?.id) : [];
  return (
    <Popup title="移出成员" cancel="完成">
      {others.length ? others.map(m => { const name = nameOf(s, m.id, chat); return <Row key={m.id} lead={<Face id={m.id} chat={chat} size={40} />} t={name} right={<Ic icon={X} label={`移出${name}`} onClick={() => void putOut(chat, m)} />} />; }) : <Empty>暂无其他成员</Empty>}
    </Popup>
  );
}
/** Whether they are out now. */
export async function putOut(chat: Chat, {id, kind}: {id: string; kind: 'user' | 'bot'}) {
  const body = kind === 'bot' ? '进行中的任务将停止，未合并的改动会保留。' : '对方添加的 Bot 将一同移出。';
  return await ask({title: `将${nameOf(useStore.getState(), id, chat)}移出群聊？`, body, yes: '移出'}) && await attempt(api('DELETE', `/groups/${chat.id}/members/${kind}/${id}`));
}

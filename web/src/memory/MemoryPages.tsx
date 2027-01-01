import {useState} from 'react';
import {Navigate, useParams} from 'react-router-dom';
import {Plus} from 'lucide-react';
import type {Memory} from '@/protocol';
import {chatName, nameOf, useMyBots} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Face} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Card, Empty, Ic, Label, Page, Row, Search} from '@/ui/parts';
import {useOverview, type Place} from './load';
import {Memories} from './Memory';
import {writeMemory} from './write';

const nothing = '无搜索结果';

/** What each of my Bots knows, alone with me and in its groups. */
export function MyMemory() {
  const s = useStore(), {data, error, reload} = useOverview(), bots = useMyBots(), [find, setFind] = useState('');
  const of = (scope: Memory['scope']) => (data?.places ?? []).filter(p => p.count && p.scope === scope), own = of('bot'), there = of('member'), all = [...own, ...there].reduce((n, p) => n + p.count, 0);
  const row = (p: Place) => { const [chat, bot] = p.scope === 'member' ? p.place_id.split('/') : ['', p.place_id], group = s.chats[chat]; return <Row s chev key={p.place_id} lead={<Face id={bot} size={32} still />} t={nameOf(s, bot)} sub={chat ? group ? chatName(s, group) : '群聊' : undefined} right={`${p.count} 条`} to={chat ? `/chat/${chat}/bot/${bot}/memory` : `/bot/${bot}/memory`} />; };
  return (
    <Page title="记忆" up="/me" right={bots.length ? <Ic icon={Plus} label="添加记忆" onClick={() => writeMemory({where: {scope: 'bot', place: bots[0].id}})} /> : null}>
      {all ? <Search value={find} onChange={setFind} placeholder={`搜索 ${all} 条记忆`} /> : null}
      {find.trim() ? <div className="pt-3"><Memories of={{find}} where none={nothing} /></div> : data ? (
        <>
          {own.length ? <><Label>Bot 记忆</Label><Card inset={54}>{own.map(row)}</Card></> : null}
          {there.length ? <><Label>群内记忆</Label><Card inset={54}>{there.map(row)}</Card></> : null}
          {all ? null : <Empty>暂无记忆</Empty>}
        </>
      ) : <Pending of={{error, reload}} />}
    </Page>
  );
}
function Kept({title, up, scope, place, note}: {title: string; up: string; scope: 'bot' | 'member'; place: string; note?: string}) {
  const n = useStore(s => s.memory?.bots[place] ?? 0), [find, setFind] = useState('');
  return (
    <Page title={title} up={up} right={<Ic icon={Plus} label="添加记忆" onClick={() => writeMemory({where: {scope, place}})} />}>
      {n > 5 || find ? <div className="pb-3"><Search value={find} onChange={setFind} placeholder="搜索记忆" /></div> : null}
      <Memories of={{scope, place, find}} none={find.trim() ? nothing : '暂无记忆'} />
      {note ? <p className="words pt-2">{note}</p> : null}
    </Page>
  );
}
/** What one of my Bots knows from talking with me. */
export function BotMemory() {
  const {id = ''} = useParams(), own = useStore(s => Boolean(s.bots[id]));
  return own ? <Kept key={id} title="记忆" up={`/bot/${id}`} scope="bot" place={id} /> : <Navigate to={`/bot/${id}`} replace />;
}
/** What it knows of one group. */
export function PartMemory() {
  const {id = '', bot = ''} = useParams(), own = useStore(s => Boolean(s.bots[bot])), up = `/chat/${id}/bot/${bot}`;
  return own ? <Kept key={up} title="群内记忆" up={up} scope="member" place={`${id}/${bot}`} note="仅用于本群。" /> : <Navigate to={up} replace />;
}

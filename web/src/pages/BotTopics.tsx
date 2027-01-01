import {useEffect, useState} from 'react';
import {Navigate, useNavigate, useParams} from 'react-router-dom';
import {Topic} from '@/chat/topics';
import {when} from '@/lib/time';
import {directWith, lastAt, mainOf, nameOf, topicName, topicsOf, unmarked} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Pending} from '@/ui/Pending';
import {Card, Empty, Label, Page, Row, Search} from '@/ui/parts';
import {Marked, useHits} from './Search';

const WEEK = 6 * 86_400_000;
/** Every topic with a Bot of mine, also with one I archived. */
export default function BotTopics() {
  const {id = ''} = useParams(), s = useStore(), go = useNavigate(), [find, setFind] = useState(''), [asked, setAsked] = useState('');
  useEffect(() => { const timer = setTimeout(() => setAsked(find.trim()), 200); return () => clearTimeout(timer); }, [find]);
  const home = directWith(s, id), main = home && mainOf(s, home), all = home && main && lastAt(main) ? [main, ...topicsOf(s, home.id)] : [];
  const said = useHits('messages', home ? asked : '', home?.id, true);
  if (!s.bots[id]) return <Navigate to={`/bot/${id}`} replace />;
  const today = new Date().setHours(0, 0, 0, 0), words = asked.toLocaleLowerCase().split(/\s+/).filter(Boolean);
  const group = (name: string, list: typeof all) => (list.length ? <div key={name}><Label>{name}</Label><Card>{list.map(t => <Topic key={t.id} chat={t} dated />)}</Card></div> : null);
  const named = all.filter(t => words.every(word => topicName(t).toLocaleLowerCase().includes(word)));
  return (
    <Page title="话题" up={`/bot/${id}`}>
      {all.length ? <Search value={find} onChange={setFind} placeholder="搜索话题" /> : <Empty>暂无话题</Empty>}
      {asked ? <>
        {group('话题', named)}
        {said.items.length ? <><Label>聊天内容</Label><Card>{said.items.map(hit => { const chat = s.chats[hit.chat_id]; return (
          <Row s key={hit.id} t={chat ? topicName(chat) : ''} sub={<>{hit.sender_id === s.me?.id ? '你' : nameOf(s, hit.sender_id, chat)}：<Marked text={unmarked(hit.text ?? '')} words={words} /></>} right={when(hit.created_at)} onClick={() => go(`/chat/${hit.chat_id}?at=${hit.seq}`)} />
        ); })}</Card>{said.more}</> : null}
        {asked && home ? <Pending of={said.first} /> : null}
        {said.done && !said.items.length && !named.length ? <Empty>无搜索结果</Empty> : null}
      </> : <>
        {group('今天', all.filter(t => !lastAt(t) || lastAt(t) >= today))}
        {group('最近 7 天', all.filter(t => lastAt(t) && lastAt(t) < today && lastAt(t) >= today - WEEK))}
        {group('更早', all.filter(t => lastAt(t) && lastAt(t) < today - WEEK))}
      </>}
    </Page>
  );
}
